use serde::{Deserialize, Serialize};
use serde_json::Value;
use crate::models::{Message, User};

// every packet discord sends has this shape
#[derive(Debug, Deserialize)]
pub struct GatewayPayload {
    pub op: u8,          // opcode
    pub d: Option<Value>, // data, can be anything
    pub s: Option<u64>,  // sequence number for resuming
    pub t: Option<String>, // event name, only on op 0
}

// outgoing packets we send to discord
#[derive(Debug, Serialize)]
pub struct OutgoingPayload {
    pub op: u8,
    pub d: Value,
}

// events we actually care about, parsed from raw gateway data
#[derive(Debug, Clone)]
pub enum GatewayEvent {
    // we're connected and ready
    Ready { user: User, session_id: String },

    // new message in any channel we can see
    MessageCreate(Message),

    // someone edited a message
    MessageUpdate(Message),

    // someone deleted a message
    MessageDelete { id: String, channel_id: String },

    // discord wants us to reconnect
    Reconnect,

    // something we don't handle yet
    Unknown(String),
}

// gateway opcodes discord uses
pub mod opcodes {
    pub const DISPATCH: u8 = 0;         // actual event
    pub const HEARTBEAT: u8 = 1;        // ping
    pub const IDENTIFY: u8 = 2;         // login
    pub const RESUME: u8 = 6;           // reconnect after drop
    pub const RECONNECT: u8 = 7;        // discord says reconnect
    pub const INVALID_SESSION: u8 = 9;  // session is dead
    pub const HELLO: u8 = 10;           // first packet, has heartbeat interval
    pub const HEARTBEAT_ACK: u8 = 11;   // discord saying "got your ping"
}
