//! Synchronous statistics and optional telemetry processing.
//!
//! With default features disabled, the statistics path needs only Rust's
//! standard library. The default `telemetry` feature keeps the historical
//! pipeline, event, formula and typed telemetry APIs available.

#[cfg(feature = "telemetry")]
pub mod builder;
#[cfg(feature = "telemetry")]
pub mod converter;
#[cfg(feature = "telemetry")]
pub mod formula;
#[cfg(feature = "telemetry")]
pub mod io;
#[cfg(feature = "telemetry")]
pub mod pipeline;
#[cfg(feature = "telemetry")]
pub mod segment;
mod selection;
pub mod statistics;
#[cfg(feature = "telemetry")]
pub mod telemetry_aggregate;
#[cfg(feature = "telemetry")]
pub mod types;
mod window_stats;

#[cfg(feature = "telemetry")]
pub use builder::*;
#[cfg(feature = "telemetry")]
pub use converter::*;
#[cfg(feature = "telemetry")]
pub use formula::*;
#[cfg(feature = "telemetry")]
pub use io::*;
#[cfg(feature = "telemetry")]
pub use pipeline::*;
#[cfg(feature = "telemetry")]
pub use segment::*;
pub use selection::{AdjacentSelector, Selection, SelectionError, Support, select_adjacent};
pub use statistics::OnlineStats;
#[cfg(feature = "telemetry")]
pub use telemetry_aggregate::*;
#[cfg(feature = "telemetry")]
pub use types::*;
pub use window_stats::{LocatedValue, Reading, WindowDelta, WindowError, WindowStats};
