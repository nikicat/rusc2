pub mod batch;
pub mod bot;
pub mod cli;
pub mod config;
pub mod metrics;
pub mod sidecar;

pub use batch::run_batch;
pub use bot::Rusc2Bot;
pub use cli::Cli;

pub const LOOPS_PER_SECOND: f64 = 22.4;
