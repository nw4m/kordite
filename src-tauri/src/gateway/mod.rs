// gateway = the websocket connection to discord
// this is how we get real-time events (new messages, etc)

pub mod client;
pub mod events;
pub mod heartbeat;

pub use client::GatewayClient;
pub use events::GatewayEvent;
