pub mod arguments;
pub mod config;
pub mod engine;
pub mod gguf;
pub mod hardware;
pub mod integration;
pub mod memory;
pub mod platform;
pub mod runtime;
pub mod ui;
pub mod verification;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
