//! MCP transports for note: stdio and desktop-hosted Streamable HTTP.

pub mod http;
pub mod protocol;
pub mod server;
pub mod tools;

pub use server::serve_stdio;
