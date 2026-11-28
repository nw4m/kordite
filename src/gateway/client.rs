use std::sync::Arc;
use anyhow::{anyhow, Result};
use futures_util::{SinkExt, StreamExt};
use log::{debug, error, info, warn};
use serde_json::Value;
use tokio::sync::{mpsc, Mutex};
use tokio_tungstenite::{connect_async, tungstenite::Message as WsMessage};
use flate2::read::ZlibDecoder;
use std::io::Read;

use crate::api::endpoints::GATEWAY_URL;
use super::events::{GatewayEvent, GatewayPayload, opcodes};
use super::heartbeat::HeartbeatManager;

// how many events we buffer before the receiver slows us down
const EVENT_BUFFER: usize = 100;

pub struct GatewayClient {
    token: String,
    // last sequence number, needed for resuming sessions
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

    // connect and start receiving events
    // returns a channel receiver, caller reads events from it
    pub async fn connect(&self) -> Result<mpsc::Receiver<GatewayEvent>> {
        let (event_tx, event_rx) = mpsc::channel(EVENT_BUFFER);
        let token = self.token.clone();
        let sequence = self.sequence.clone();
        let session_id = self.session_id.clone();

        tokio::spawn(async move {
            // retry loop, reconnect on disconnect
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

                // if nobody is listening anymore, stop trying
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

        // channel for the heartbeat task to send through the websocket
        let (send_tx, mut send_rx) = mpsc::channel::<Value>(32);

        // forward outgoing messages to the websocket
        let send_task = tokio::spawn(async move {
            while let Some(payload) = send_rx.recv().await {
                let text = serde_json::to_string(&payload).unwrap_or_default();
                if ws_sink.send(WsMessage::Text(text.into())).await.is_err() {
                    break;
                }
            }
        });

        // zlib decompression buffer, discord sends compressed data
        let mut decompress_buf: Vec<u8> = Vec::new();

        while let Some(msg) = ws_stream.next().await {
            let msg = msg?;

            let text = match msg {
                WsMessage::Text(t) => t.to_string(),
                WsMessage::Binary(b) => {
                    // decompress zlib stream
                    decompress_buf.extend_from_slice(&b);

                    // zlib stream ends with 0x00 0x00 0xff 0xff
                    if b.ends_with(&[0x00, 0x00, 0xff, 0xff]) {
                        let mut decoder = ZlibDecoder::new(&decompress_buf[..]);
                        let mut out = String::new();
                        decoder.read_to_string(&mut out)?;
                        decompress_buf.clear();
                        out
                    } else {
                        continue; // not a full frame yet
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

            // update sequence number
            if let Some(s) = payload.s {
                *sequence.lock().await = Some(s);
            }

            match payload.op {
                opcodes::HELLO => {
                    // first packet, start heartbeat and identify
                    let interval = payload.d
                        .as_ref()
                        .and_then(|d| d["heartbeat_interval"].as_u64())
                        .unwrap_or(45000);

                    info!("gateway hello, heartbeat interval: {}ms", interval);

                    // kick off the heartbeat task
                    let hb = HeartbeatManager::new(interval, sequence.clone());
                    let hb_tx = send_tx.clone();
                    tokio::spawn(async move {
                        hb.run(hb_tx).await;
                    });

                    // check if we can resume an old session
                    let sess = session_id.lock().await.clone();
                    let seq = *sequence.lock().await;

                    if let (Some(sid), Some(s)) = (sess, seq) {
                        // try to resume
                        let resume = serde_json::json!({
                            "op": opcodes::RESUME,
                            "d": {
                                "token": token,
                                "session_id": sid,
                                "seq": s
                            }
                        });
                        send_tx.send(resume).await.ok();
                    } else {
                        // fresh identify
                        Self::send_identify(token, &send_tx).await?;
                    }
                }

                opcodes::HEARTBEAT => {
                    // discord wants a heartbeat right now
                    let seq = *sequence.lock().await;
                    send_tx.send(serde_json::json!({"op": 1, "d": seq})).await.ok();
                }

                opcodes::HEARTBEAT_ACK => {
                    debug!("heartbeat acknowledged");
                }

                opcodes::RECONNECT => {
                    info!("discord requested reconnect");
                    let _ = event_tx.send(GatewayEvent::Reconnect).await;
                    break;
                }

                opcodes::INVALID_SESSION => {
                    warn!("invalid session, re-identifying...");
                    // clear saved session so we do a fresh identify
                    *session_id.lock().await = None;
                    *sequence.lock().await = None;
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    Self::send_identify(token, &send_tx).await?;
                }

                opcodes::DISPATCH => {
                    // actual event, parse and forward
                    let event_name = payload.t.as_deref().unwrap_or("UNKNOWN");
                    let data = payload.d.unwrap_or(Value::Null);

                    let event = Self::parse_event(event_name, data, &session_id).await;
                    if let Some(ev) = event {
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
                "intents": 33281,  // guilds + guild messages + direct messages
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
                let msg = serde_json::from_value(data).ok()?;
                Some(GatewayEvent::MessageCreate(msg))
            }

            "MESSAGE_UPDATE" => {
                // partial update, might be missing fields - we do a best effort parse
                let msg = serde_json::from_value(data).ok()?;
                Some(GatewayEvent::MessageUpdate(msg))
            }

            "MESSAGE_DELETE" => {
                let id = data["id"].as_str()?.to_string();
                let channel_id = data["channel_id"].as_str()?.to_string();
                Some(GatewayEvent::MessageDelete { id, channel_id })
            }

            other => {
                debug!("unhandled dispatch event: {}", other);
                Some(GatewayEvent::Unknown(other.to_string()))
            }
        }
    }
}
