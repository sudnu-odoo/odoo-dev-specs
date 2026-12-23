//! Claude Code adapter: runs `claude -p` headless and reads its stream-json output.

pub mod catalog;
mod command;
pub mod one_shot;
mod parse;

pub use command::{args, ALLOWED_TOOLS};
pub use parse::parse_line;
