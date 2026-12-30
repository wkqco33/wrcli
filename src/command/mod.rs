pub mod args;
pub mod completion;
pub mod context;
pub mod help;

#[allow(clippy::module_inception)]
mod command;
mod dispatch;
mod scan;

pub use command::{Command, RunEFn, RunFn};
pub use context::OutputFormat;
