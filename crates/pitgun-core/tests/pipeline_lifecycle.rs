use async_trait::async_trait;
use pitgun_contract::{
    SourceConfig, SourceError, SourceMetadata, SourceResult, SourceState, SourceStats, SourceType,
    TelemetryFrame, TelemetrySource,
};
use pitgun_core::{PipelineConfig, TelemetryPipeline};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::mpsc;
use tokio::time::{Duration, timeout};

#[derive(Default)]
struct Source {
    config: SourceConfig,
    sender: Option<mpsc::UnboundedSender<TelemetryFrame>>,
    running: Arc<AtomicBool>,
    fail_once: bool,
    finite: bool,
}

#[async_trait]
impl TelemetrySource for Source {
    fn name(&self) -> &str {
        "fixture"
    }
    fn source_id(&self) -> &str {
        "meter"
    }
    fn source_type(&self) -> SourceType {
        SourceType::Custom
    }
    fn state(&self) -> SourceState {
        if self.running.load(Ordering::SeqCst) {
            SourceState::Running
        } else {
            SourceState::Stopped
        }
    }
    fn metadata(&self) -> SourceMetadata {
        SourceMetadata::new(self.source_id(), self.name(), self.source_type())
    }
    fn stats(&self) -> SourceStats {
        SourceStats::new()
    }
    fn config(&self) -> &SourceConfig {
        &self.config
    }

    async fn start(&mut self, tx: mpsc::UnboundedSender<TelemetryFrame>) -> SourceResult<()> {
        if std::mem::take(&mut self.fail_once) {
            return Err(SourceError::NotConnected);
        }
        assert!(!self.running.swap(true, Ordering::SeqCst));
        let tick = if self.finite { 1 } else { 2 };
        tx.send(TelemetryFrame::new(1, tick, self.source_id()))
            .unwrap();
        if !self.finite {
            self.sender = Some(tx);
        }
        Ok(())
    }

    async fn stop(&mut self) -> SourceResult<()> {
        self.sender = None;
        self.running.store(false, Ordering::SeqCst);
        Ok(())
    }
}

#[tokio::test]
async fn restart_uses_a_new_inbox_and_keeps_the_subscription() {
    let mut pipeline = TelemetryPipeline::new(PipelineConfig::default());
    pipeline.add_source("meter", Source::default()).unwrap();
    let mut rx = pipeline.subscribe();
    for _ in 0..2 {
        pipeline.start().await.unwrap();
        assert!(matches!(
            pipeline.start().await,
            Err(SourceError::AlreadyRunning)
        ));
        let frame = timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(frame.timestamp_us, 2);
        pipeline.stop().await.unwrap();
        assert_eq!(pipeline.state().await, SourceState::Stopped);
    }
}

#[tokio::test]
async fn startup_failure_drops_pending_frames_and_stops_previous_sources() {
    let first = Source::default();
    let running = Arc::clone(&first.running);
    let mut pipeline = TelemetryPipeline::new(PipelineConfig::default());
    pipeline.add_source("first", first).unwrap();
    pipeline
        .add_source(
            "second",
            Source {
                fail_once: true,
                ..Default::default()
            },
        )
        .unwrap();
    let mut rx = pipeline.subscribe();
    assert!(matches!(
        pipeline.start().await,
        Err(SourceError::NotConnected)
    ));
    assert!(!running.load(Ordering::SeqCst));
    assert_eq!(pipeline.state().await, SourceState::Stopped);
    assert!(rx.try_recv().is_err());
    pipeline.start().await.unwrap();
    for _ in 0..2 {
        timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap();
    }
    pipeline.stop().await.unwrap();
    assert_eq!(pipeline.pipeline_stats()["frames_output"], 2.);
}

#[tokio::test]
async fn closed_sources_do_not_starve_other_sources_or_spin_after_last_frame() {
    let mut pipeline = TelemetryPipeline::new(PipelineConfig::default());
    pipeline
        .add_source(
            "finite",
            Source {
                finite: true,
                ..Default::default()
            },
        )
        .unwrap();
    pipeline.add_source("open", Source::default()).unwrap();
    let mut rx = pipeline.subscribe();
    pipeline.start().await.unwrap();
    let mut ticks = Vec::new();
    for _ in 0..2 {
        ticks.push(
            timeout(Duration::from_secs(2), rx.recv())
                .await
                .unwrap()
                .unwrap()
                .timestamp_us,
        );
    }
    ticks.sort();
    assert_eq!(ticks, [1, 2]);
    assert_eq!(pipeline.state().await, SourceState::Running);
    pipeline.stop().await.unwrap();

    let mut finite = TelemetryPipeline::new(PipelineConfig::default());
    finite
        .add_source(
            "finite",
            Source {
                finite: true,
                ..Default::default()
            },
        )
        .unwrap();
    finite.start().await.unwrap();
    timeout(Duration::from_secs(2), async {
        while finite.state().await != SourceState::Stopped {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(finite.pipeline_stats()["frames_output"], 1.);
    assert_eq!(finite.pipeline_stats()["source_errors"], 0.);
    finite.stop().await.unwrap();
}
