//! Live sources share one input queue. Frames are forwarded in arrival order.
//! This experimental adapter has unbounded ingress and bounded subscriptions.
//! A lagging subscription can close. Use ordered input directly for replay.
//! The legacy merge and validation settings do not activate processing.
//!
//! ```
//! use pitgun_core::{PipelineConfig, TelemetryPipeline};
//! let pipeline = TelemetryPipeline::new(PipelineConfig::default());
//! assert_eq!(pipeline.source_count(), 0);
//! ```

use async_trait::async_trait;
use pitgun_contract::{
    ParameterRegistry, SourceError, SourceResult, SourceState, SourceStats, TelemetryFrame,
    TelemetrySource,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc};
use tokio::task::JoinHandle;

/// Pipeline configuration
#[derive(Clone, Debug)]
pub struct PipelineConfig {
    /// Channel capacity for subscribers
    pub channel_capacity: usize,
    /// Maximum sources allowed
    pub max_sources: usize,
    /// Reserved for timestamp merging. Currently has no effect.
    pub enable_merging: bool,
    /// Reserved timestamp window.
    pub merge_window: Duration,
    /// Reserved validation flag. Sources must supply validated frames.
    pub validate_parameters: bool,
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            channel_capacity: 4096,
            max_sources: 16,
            enable_merging: false,
            merge_window: Duration::from_millis(1),
            validate_parameters: false,
        }
    }
}

impl PipelineConfig {
    /// Creates a new configuration
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the channel capacity
    pub fn with_channel_capacity(mut self, capacity: usize) -> Self {
        self.channel_capacity = capacity;
        self
    }

    /// Records a desired merge window. Forwarding remains arrival-ordered.
    pub fn with_merging(mut self, window: Duration) -> Self {
        self.enable_merging = true;
        self.merge_window = window;
        self
    }

    /// Records a validation preference. The forwarder does not filter frames.
    pub fn with_validation(mut self) -> Self {
        self.validate_parameters = true;
        self
    }
}

/// Pipeline statistics
#[derive(Debug, Default)]
pub struct PipelineStats {
    frames_received: AtomicU64,
    frames_merged: AtomicU64,
    frames_output: AtomicU64,
    samples_processed: AtomicU64,
    source_errors: AtomicU64,
}

impl PipelineStats {
    /// Converts to a HashMap for reporting
    pub fn to_map(&self, start_time: Instant) -> HashMap<String, f64> {
        let elapsed = start_time.elapsed().as_secs_f64();
        let frames = self.frames_output.load(Ordering::Relaxed);
        let rate = if elapsed > 0.0 {
            frames as f64 / elapsed
        } else {
            0.0
        };

        [
            (
                "frames_received".into(),
                self.frames_received.load(Ordering::Relaxed) as f64,
            ),
            (
                "frames_merged".into(),
                self.frames_merged.load(Ordering::Relaxed) as f64,
            ),
            ("frames_output".into(), frames as f64),
            (
                "samples_processed".into(),
                self.samples_processed.load(Ordering::Relaxed) as f64,
            ),
            (
                "source_errors".into(),
                self.source_errors.load(Ordering::Relaxed) as f64,
            ),
            ("output_rate_hz".into(), rate),
            ("uptime_secs".into(), elapsed),
        ]
        .into_iter()
        .collect()
    }
}

/// Source handle for tracking individual sources
struct SourceHandle {
    name: String,
    source: Box<dyn TelemetrySource + Send>,
}

/// Multi-source telemetry pipeline
pub struct TelemetryPipeline {
    config: PipelineConfig,
    sources: Vec<SourceHandle>,
    registry: Option<Arc<ParameterRegistry>>,
    forwarder: Option<JoinHandle<()>>,
    stats: Arc<PipelineStats>,
    start_time: Instant,
    output_tx: broadcast::Sender<TelemetryFrame>,
}

impl TelemetryPipeline {
    /// Creates a new pipeline with the given configuration
    pub fn new(config: PipelineConfig) -> Self {
        let (output_tx, _) = broadcast::channel(config.channel_capacity);

        Self {
            config,
            sources: Vec::new(),
            registry: None,
            forwarder: None,
            stats: Arc::new(PipelineStats::default()),
            start_time: Instant::now(),
            output_tx,
        }
    }

    /// Stores a registry for the caller. Forwarding currently performs no validation.
    pub fn with_registry(config: PipelineConfig, registry: Arc<ParameterRegistry>) -> Self {
        let mut pipeline = Self::new(config);
        pipeline.registry = Some(registry);
        pipeline
    }

    /// Adds a telemetry source to the pipeline
    pub fn add_source<S>(&mut self, name: impl Into<String>, source: S) -> SourceResult<()>
    where
        S: TelemetrySource + Send + 'static,
    {
        self.add_source_boxed(name, Box::new(source))
    }

    /// Adds a boxed telemetry source to the pipeline
    pub fn add_source_boxed(
        &mut self,
        name: impl Into<String>,
        source: Box<dyn TelemetrySource + Send>,
    ) -> SourceResult<()> {
        if self.sources.len() >= self.config.max_sources {
            return Err(SourceError::InvalidConfig(format!(
                "maximum sources ({}) exceeded",
                self.config.max_sources
            )));
        }

        self.sources.push(SourceHandle {
            name: name.into(),
            source,
        });

        Ok(())
    }

    /// Returns the number of configured sources
    pub fn source_count(&self) -> usize {
        self.sources.len()
    }

    /// Returns the names of all configured sources
    pub fn source_names(&self) -> Vec<String> {
        self.sources.iter().map(|s| s.name.clone()).collect()
    }

    /// Gets statistics for a specific source
    pub fn source_stats(&self, name: &str) -> Option<SourceStats> {
        for handle in &self.sources {
            if handle.name == name {
                return Some(handle.source.stats());
            }
        }
        None
    }

    /// Gets pipeline statistics
    pub fn pipeline_stats(&self) -> HashMap<String, f64> {
        self.stats.to_map(self.start_time)
    }

    /// Subscribes across restarts. Subscribe before starting finite sources.
    pub fn subscribe(&self) -> mpsc::Receiver<TelemetryFrame> {
        let (tx, rx) = mpsc::channel(self.config.channel_capacity);
        let mut broadcast_rx = self.output_tx.subscribe();

        tokio::spawn(async move {
            loop {
                let Ok(frame) = (tokio::select! {
                    _ = tx.closed() => break,
                    next = broadcast_rx.recv() => next,
                }) else {
                    break;
                };
                if tx.send(frame).await.is_err() {
                    break;
                }
            }
        });

        rx
    }

    /// Start a fresh inbox. Publish only after every source has started.
    pub async fn start(&mut self) -> SourceResult<()> {
        if self.state().await == SourceState::Running {
            return Err(SourceError::AlreadyRunning);
        }
        if self.sources.is_empty() {
            return Err(SourceError::InvalidConfig("no sources configured".into()));
        }
        // A finite stream may already have closed its last sender.
        if self.forwarder.is_some() {
            self.stop().await?;
        }

        let (tx, mut rx) = mpsc::unbounded_channel();
        for index in 0..self.sources.len() {
            if let Err(err) = self.sources[index].source.start(tx.clone()).await {
                drop(rx);
                for handle in self.sources[..index].iter_mut().rev() {
                    let _ = handle.source.stop().await;
                }
                return Err(err);
            }
        }
        drop(tx); // Only sources own senders. The last close ends the loop.
        self.start_time = Instant::now();
        let stats = Arc::clone(&self.stats);
        let output = self.output_tx.clone();
        self.forwarder = Some(tokio::spawn(async move {
            while let Some(frame) = rx.recv().await {
                stats.frames_received.fetch_add(1, Ordering::Relaxed);
                stats
                    .samples_processed
                    .fetch_add(frame.sample_count() as u64, Ordering::Relaxed);
                stats.frames_output.fetch_add(1, Ordering::Relaxed);
                let _ = output.send(frame);
            }
        }));
        Ok(())
    }

    /// Cancel forwarding, discard pending input and attempt to stop every source.
    pub async fn stop(&mut self) -> SourceResult<()> {
        let Some(task) = self.forwarder.take() else {
            return Ok(());
        };
        task.abort();
        let _ = task.await;
        let mut result = Ok(());
        for handle in &mut self.sources {
            match handle.source.stop().await {
                Ok(()) | Err(SourceError::NotRunning) => {}
                Err(err) => {
                    self.stats.source_errors.fetch_add(1, Ordering::Relaxed);
                    result = result.and(Err(err));
                }
            }
        }
        result
    }

    /// A finite stream is stopped once every sender has closed and the inbox drains.
    pub async fn state(&self) -> SourceState {
        match &self.forwarder {
            Some(task) if !task.is_finished() => SourceState::Running,
            _ => SourceState::Stopped,
        }
    }
}

impl Drop for TelemetryPipeline {
    fn drop(&mut self) {
        if let Some(task) = &self.forwarder {
            task.abort();
        }
    }
}

/// Frame processor trait for the pipeline
// async_trait generates a redundant must-use attribute on boxed futures.
#[allow(clippy::double_must_use)]
#[async_trait]
pub trait FrameProcessor: Send + Sync {
    /// Process a frame and optionally transform it
    async fn process(&self, frame: TelemetryFrame) -> Option<TelemetryFrame>;

    /// Returns the processor name
    fn name(&self) -> &str;
}

/// Compatibility lookup. It forwards unknown parameters unchanged.
/// Enforce input admission at the source or in the consuming application.
pub struct ValidationProcessor {
    registry: Arc<ParameterRegistry>,
}

impl ValidationProcessor {
    pub fn new(registry: Arc<ParameterRegistry>) -> Self {
        Self { registry }
    }
}

#[async_trait]
impl FrameProcessor for ValidationProcessor {
    async fn process(&self, frame: TelemetryFrame) -> Option<TelemetryFrame> {
        // Validate each sample's parameter_id exists in registry
        for sample in &frame.samples {
            if self.registry.get(sample.parameter_id).is_none() {
                // Unknown parameter - could log or filter
            }
        }
        Some(frame)
    }

    fn name(&self) -> &str {
        "validation"
    }
}

/// Logging processor for debugging
pub struct LoggingProcessor {
    prefix: String,
}

impl LoggingProcessor {
    pub fn new(prefix: impl Into<String>) -> Self {
        Self {
            prefix: prefix.into(),
        }
    }
}

#[async_trait]
impl FrameProcessor for LoggingProcessor {
    async fn process(&self, frame: TelemetryFrame) -> Option<TelemetryFrame> {
        eprintln!(
            "{}: seq={} samples={} source={}",
            self.prefix,
            frame.sequence,
            frame.sample_count(),
            frame.source_id
        );
        Some(frame)
    }

    fn name(&self) -> &str {
        "logging"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_config_builder() {
        let config = PipelineConfig::new()
            .with_channel_capacity(2048)
            .with_merging(Duration::from_millis(5))
            .with_validation();

        assert_eq!(config.channel_capacity, 2048);
        assert!(config.enable_merging);
        assert_eq!(config.merge_window, Duration::from_millis(5));
        assert!(config.validate_parameters);
    }

    #[test]
    fn pipeline_stats() {
        let stats = PipelineStats::default();
        stats.frames_received.fetch_add(100, Ordering::Relaxed);
        stats.frames_output.fetch_add(95, Ordering::Relaxed);

        let map = stats.to_map(Instant::now());
        assert_eq!(map.get("frames_received"), Some(&100.0));
        assert_eq!(map.get("frames_output"), Some(&95.0));
    }
}
