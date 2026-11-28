// discord REST api wrapper
// only the endpoints we actually use, nothing more

pub mod client;
pub mod endpoints;

pub use client::ApiClient;
