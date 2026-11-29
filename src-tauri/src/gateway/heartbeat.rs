use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time;
use log::debug;

// keeps the connection alive by sending a heartbeat every N milliseconds
// discord will close the connection if we stop sending these
pub struct HeartbeatManager {
    interval_ms: u64,
    sequence: Arc<Mutex<Option<u64>>>,
}

impl HeartbeatManager {
    pub fn new(interval_ms: u64, sequence: Arc<Mutex<Option<u64>>>) -> Self {
        Self { interval_ms, sequence }
    }

    // runs forever, sending heartbeats on a ticker
    // the sender is an mpsc so we can share it with the main ws loop
    pub async fn run(
        &self,
        tx: tokio::sync::mpsc::Sender<serde_json::Value>,
    ) {
        let mut ticker = time::interval(Duration::from_millis(self.interval_ms));

        loop {
            ticker.tick().await;

            let seq = *self.sequence.lock().await;
            let payload = serde_json::json!({
                "op": 1,
                "d": seq
            });

            debug!("sending heartbeat, seq={:?}", seq);

            // if the channel is closed the main loop is dead, just stop
            if tx.send(payload).await.is_err() {
                break;
            }
        }
    }
}
