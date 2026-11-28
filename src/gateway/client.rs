use std::sync::Arc;
use anyhow::{anyhow, Result};
use futures_util::{SinkExt, StreamExt};
use log::{debug, error, info, warn};
use serde_json::Value;
use tokio::sync::{mpsc, Mutex};
use tokio_tungstenite::{connect_async, tungstenite::Message as WsMessage};
use flate2::{Decompress, FlushDecompress, Status};

use crate::api::endpoints::GATEWAY_URL;
use super::events::{GatewayEvent, GatewayPayload, opcodes};
use super::heartbeat::HeartbeatManager;

const EVENT_BUFFER: usize = 100;

// discord gateway uses a persistent zlib stream across all messages
// you CANNOT create a new ZlibDecoder per message - the context carries over
struct ZlibStream {
    decompress: Decompress,
    // raw bytes accumulating until we see the zlib flush marker
    buf: Vec<u8>,
    // output buffer reused across calls
    out: Vec<u8>,
}

impl ZlibStream {
    fn new() -> Self {
        Self {
            // zlib_header=true because discord sends a zlib header at start
            decompress: Decompress::new(true),
            buf: Vec::with_capacity(32 * 1024),
            out: Vec::with_capacity(32 * 1024),
        }
    }

    // feed bytes in, get a message out if the frame is complete
    // returns None if we don't have a full message yet
    fn feed(&mut self, data: &[u8]) -> Result<Option<String>> {
        self.buf.extend_from_slice(data);

        // discord marks end of message with the zlib sync flush suffix
        // 0x00 0x00 0xFF 0xFF
        if !self.buf.ends_with(&[0x00, 0x00, 0xFF, 0xFF]) {
            return Ok(None);
        }

        self.out.clear();
        self.out.resize(64 * 1024, 0);

        let mut total_out = 0usize;
        let mut in_pos = 0usize;

        loop {
            let before_in = self.decompress.total_in() as usize;
            let before_out = self.decompress.total_out() as usize;

            // make sure output buffer is big enough
            if total_out >= self.out.len() {
                self.out.resize(self.out.len() * 2, 0);
            }

            let status = self.decompress.decompress(
                &self.buf[in_pos..],
                &mut self.out[total_out..],
                FlushDecompress::Sync,
            )?;

            let consumed = (self.decompress.total_in() as usize) - before_in;
            let produced = (self.decompress.total_out() as usize) - before_out;

            in_pos += consumed;
            total_out += produced;

            match status {
                Status::Ok => {
                    // need more output space, loop again
                    if consumed == 0 && produced == 0 {
                        break;
                    }
                }
                Status::StreamEnd | Status::BufError => break,
            }

            if in_pos >= self.buf.len() {
                break;
            }
        }

        self.buf.clear();
        self.out.truncate(total_out);

        let text = String::from_utf8(self.out.clone())
            .map_err(|e| anyhow!("gateway sent non-utf8 data: {}", e))?;

        Ok(Some(text))
    }
}

pub struct GatewayClient {
    token: String,
    sequence: Arc<Mutex<Option<u64>>>,
    session_id: Arc<Mutex<Option<String>>>,
}

impl GatewayClient {
    pub fn new(token: String) -> Self {
        Self {
            token,
            sequence: Arc::new(Mutex::new(None)),
            session_id: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn connect(&self) -> Result<mpsc::Receiver<GatewayEvent>> {
        let (event_tx, event_rx) = mpsc::channel(EVENT_BUFFER);
        let token = self.token.clone();
        let sequence = self.sequence.clone();
        let session_id = self.session_id.clone();

        tokio::spawn(async move {
            loop {
                match Self::run_connection(&token, sequence.clone(), session_id.clone(), event_tx.clone()).await {
                    Ok(_) => {
                        info!("gateway disconnected cleanly, reconnecting...");
                    }
                    Err(e) => {
                        error!("gateway error: {}, reconnecting in 5s...", e);
                        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    }
                }

                if event_tx.is_closed() {
                    break;
                }
            }
        });

        Ok(event_rx)
    }

    async fn run_connection(
        token: &str,
        sequence: Arc<Mutex<Option<u64>>>,
        session_id: Arc<Mutex<Option<String>>>,
        event_tx: mpsc::Sender<GatewayEvent>,
    ) -> Result<()> {
        info!("connecting to discord gateway...");

        let (ws_stream, _) = connect_async(GATEWAY_URL).await?;
        let (mut ws_sink, mut ws_stream) = ws_stream.split();

        let (send_tx, mut send_rx) = mpsc::channel::<Value>(32);

        let send_task = tokio::spawn(async move {
            while let Some(payload) = send_rx.recv().await {
                let text = serde_json::to_string(&payload).unwrap_or_default();
                if ws_sink.send(WsMessage::Text(text.into())).await.is_err() {
                    break;
                }
            }
        });

        // one zlib stream per connection, lives until we disconnect
        let mut zlib = ZlibStream::new();

        while let Some(msg) = ws_stream.next().await {
            let msg = msg?;

            let text = match msg {
                WsMessage::Text(t) => t.to_string(),
                WsMessage::Binary(b) => {
                    match zlib.feed(&b)? {
                        Some(t) => t,
                        None => continue, // partial frame, wait for more
                    }
                }
                WsMessage::Close(frame) => {
                    warn!("gateway closed: {:?}", frame);
                    break;
                }
                _ => continue,
            };

            let payload: GatewayPayload = match serde_json::from_str(&text) {
                Ok(p) => p,
                Err(e) => {
                    warn!("failed to parse gateway payload: {}", e);
                    continue;
                }
            };

            if let Some(s) = payload.s {
                *sequence.lock().await = Some(s);
            }

            match payload.op {
                opcodes::HELLO => {
                    let interval = payload.d
                        .as_ref()
                        .and_then(|d| d["heartbeat_interval"].as_u64())
                        .unwrap_or(45000);

                    info!("gateway hello, heartbeat interval: {}ms", interval);

                    let hb = HeartbeatManager::new(interval, sequence.clone());
                    let hb_tx = send_tx.clone();
                    tokio::spawn(async move { hb.run(hb_tx).await; });

                    let sess = session_id.lock().await.clone();
                    let seq = *sequence.lock().await;

                    if let (Some(sid), Some(s)) = (sess, seq) {
                        let resume = serde_json::json!({
                            "op": opcodes::RESUME,
                            "d": { "token": token, "session_id": sid, "seq": s }
                        });
                        send_tx.send(resume).await.ok();
                    } else {
                        Self::send_identify(token, &send_tx).await?;
                    }
                }

                opcodes::HEARTBEAT => {
                    let seq = *sequence.lock().await;
                    send_tx.send(serde_json::json!({"op": 1, "d": seq})).await.ok();
                }

                opcodes::HEARTBEAT_ACK => {
                    debug!("heartbeat ack");
                }

                opcodes::RECONNECT => {
                    info!("discord requested reconnect");
                    event_tx.send(GatewayEvent::Reconnect).await.ok();
                    break;
                }

                opcodes::INVALID_SESSION => {
                    warn!("invalid session, re-identifying...");
                    *session_id.lock().await = None;
                    *sequence.lock().await = None;
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    Self::send_identify(token, &send_tx).await?;
                }

                opcodes::DISPATCH => {
                    let event_name = payload.t.as_deref().unwrap_or("UNKNOWN");
                    let data = payload.d.unwrap_or(Value::Null);
                    if let Some(ev) = Self::parse_event(event_name, data, &session_id).await {
                        event_tx.send(ev).await.ok();
                    }
                }

                other => {
                    debug!("unhandled opcode: {}", other);
                }
            }
        }

        send_task.abort();
        Ok(())
    }

    async fn send_identify(token: &str, tx: &mpsc::Sender<Value>) -> Result<()> {
        let identify = serde_json::json!({
            "op": opcodes::IDENTIFY,
            "d": {
                "token": token,
                "intents": 33281,
                "properties": {
                    "os": "windows",
                    "browser": "disco",
                    "device": "disco"
                },
                "compress": true
            }
        });
        tx.send(identify).await.map_err(|_| anyhow!("send channel closed"))?;
        Ok(())
    }

    async fn parse_event(
        name: &str,
        data: Value,
        session_id: &Arc<Mutex<Option<String>>>,
    ) -> Option<GatewayEvent> {
        match name {
            "READY" => {
                let user = serde_json::from_value(data["user"].clone()).ok()?;
                let sid = data["session_id"].as_str()?.to_string();
                *session_id.lock().await = Some(sid.clone());
                info!("gateway ready");
                Some(GatewayEvent::Ready { user, session_id: sid })
            }
            "MESSAGE_CREATE" => {
                serde_json::from_value(data).ok().map(GatewayEvent::MessageCreate)
            }
            "MESSAGE_UPDATE" => {
                serde_json::from_value(data).ok().map(GatewayEvent::MessageUpdate)
            }
            "MESSAGE_DELETE" => {
                let id = data["id"].as_str()?.to_string();
                let channel_id = data["channel_id"].as_str()?.to_string();
                Some(GatewayEvent::MessageDelete { id, channel_id })
            }
            other => {
                debug!("unhandled dispatch: {}", other);
                None
            }
        }
    }
}
