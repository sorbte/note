//! MCP stdio adapter for note.

pub mod protocol;
pub mod server;
pub mod tools;

pub use server::serve_stdio;
