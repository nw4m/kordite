// data models - basically just mirrors of what discord sends us
// kept flat and simple, no nested hell

pub mod message;
pub mod channel;
pub mod guild;
pub mod user;

pub use message::*;
pub use channel::*;
pub use guild::*;
pub use user::*;
