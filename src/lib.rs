//! MouseHelper core: profiles, button logic and (on Windows) the system calls.

pub mod config;
pub mod device;
pub mod engine;
pub mod input;

#[cfg(windows)]
pub mod win;
