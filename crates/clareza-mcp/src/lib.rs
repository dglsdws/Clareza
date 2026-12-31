//! Connection with AI programs over MCP (Model Context Protocol).
//!
//! The AI program starts `clareza mcp` and talks to it over standard input and
//! output ([`serve`]). That process only forwards each request to the open
//! window ([`link`]), which is the one that decides and acts. Nothing in this
//! crate opens models or bypasses the window.
//!
//! - [`link`]: the channel between `clareza mcp` and the window
//! - `protocol`: the MCP messages

pub mod link;
mod protocol;

pub use link::{Answer, Call, Host};
pub use protocol::serve;
