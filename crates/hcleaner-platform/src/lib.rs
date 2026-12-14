//! Platform adapters. Everything OS-specific is kept in this crate so the rest of the
//! engine stays portable and testable with synthetic fixtures.

pub mod dirs;
pub mod fsmeta;
pub mod resolver;
pub mod startup;
pub mod system;
pub mod tools;
pub mod uninstall;

pub use resolver::PathResolver;
pub mod shell;
