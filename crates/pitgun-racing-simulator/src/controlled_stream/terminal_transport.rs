//! Racing presentation only. The original envelopes stay owned by the native
//! session and are restored before canonical hashing/evidence. No resampling.
use super::*;
use std::io::Write;

pub(super) const MAX_FRAMES: usize = 64;
pub(super) const MAX_JSON_BYTES: usize = 2 * 1024 * 1024;

pub(super) struct TerminalDelivery {
    batches: Option<Vec<TelemetryEnvelope>>,
    parts: Vec<(usize, usize, usize)>,
    next: usize,
}

struct Limited(Vec<u8>);
impl Write for Limited {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > MAX_JSON_BYTES.saturating_sub(self.0.len()) {
            return Err(std::io::Error::other("terminal JSON exceeds 2 MiB"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn encode(value: &impl Serialize) -> Result<String, String> {
    let mut writer = Limited(Vec::new());
    value
        .serialize(&mut serde_json::Serializer::with_formatter(
            &mut writer,
            PresentationJsonFormatter,
        ))
        .map_err(|e| e.to_string())?;
    String::from_utf8(writer.0).map_err(|e| e.to_string())
}

pub(super) fn prepare(
    session: &mut Session,
    handle: u32,
    batch: RacingSessionStreamBatchV1,
) -> Result<String, String> {
    let mut records = Vec::new();
    let mut frame_counts = Vec::new();
    let mut parts = Vec::new();
    for record in batch.into_records() {
        let sequence = record.sequence();
        let logical_tick = record.logical_tick();
        let event = match record.into_event() {
            IncrementalExecutionStreamEventV1::Complete(mut output) => {
                let batches = std::mem::take(&mut output.player_batches);
                for (index, batch) in batches.iter().enumerate() {
                    frame_counts.push(batch.frames.len());
                    for from in (0..batch.frames.len()).step_by(MAX_FRAMES) {
                        parts.push((index, from, (from + MAX_FRAMES).min(batch.frames.len())));
                    }
                }
                session.terminal = Some(TerminalDelivery {
                    batches: Some(batches),
                    parts: parts.clone(),
                    next: 0,
                });
                // Only bounded result metadata is cloned, never telemetry.
                session.output = Some(output.clone());
                IncrementalExecutionStreamEventV1::Complete(output)
            }
            event => event,
        };
        records.push(
            RacingSessionStreamRecordV1::new(sequence, logical_tick, event)
                .map_err(|e| e.to_string())?,
        );
    }
    let terminal_sequence = records.last().ok_or("missing terminal record")?.sequence();
    let batch = RacingSessionStreamBatchV1::new(records).map_err(|e| e.to_string())?;
    #[derive(Serialize)]
    struct Manifest<'a> {
        schema_version: &'static str,
        handle: u32,
        batch: &'a RacingSessionStreamBatchV1,
        frame_counts: &'a [usize],
        part_count: usize,
        max_frames_per_part: usize,
        terminal_sequence: u64,
    }
    encode(&Manifest {
        schema_version: "pitgun.racing-control-terminal-manifest/v1",
        handle,
        batch: &batch,
        frame_counts: &frame_counts,
        part_count: parts.len(),
        max_frames_per_part: MAX_FRAMES,
        terminal_sequence,
    })
}

pub(super) fn read(session: &mut Session, handle: u32, part: usize) -> Result<String, String> {
    if session.transport != Some(OutputTransport::Chunked) {
        return Err("terminal chunks require chunked presentation".into());
    }
    let terminal = session.terminal.as_mut().ok_or("no terminal manifest")?;
    if part != terminal.next && part.checked_add(1) != Some(terminal.next) {
        return Err("terminal chunk cursor mismatch".into());
    }
    let &(batch_index, frame_offset, through) = terminal
        .parts
        .get(part)
        .ok_or("terminal chunk out of range")?;
    let batches = terminal
        .batches
        .as_ref()
        .ok_or("terminal chunks already consumed")?;
    #[derive(Serialize)]
    struct Chunk<'a> {
        schema_version: &'static str,
        handle: u32,
        part: usize,
        batch_index: usize,
        frame_offset: usize,
        frames: &'a [TelemetryFrame],
    }
    let raw = encode(&Chunk {
        schema_version: "pitgun.racing-control-terminal-chunk/v1",
        handle,
        part,
        batch_index,
        frame_offset,
        frames: &batches[batch_index].frames[frame_offset..through],
    })?;
    terminal.next = terminal.next.max(part + 1);
    Ok(raw)
}

pub(super) fn restore(session: &mut Session) -> Result<(), String> {
    let terminal = session.terminal.as_mut().ok_or("no terminal manifest")?;
    if terminal.next != terminal.parts.len() {
        return Err("terminal chunks not drained".into());
    }
    let output = session.output.as_mut().ok_or("missing terminal output")?;
    if let Some(batches) = terminal.batches.take() {
        output.player_batches = batches;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn response_writer_refuses_overflow_before_retaining_more_bytes() {
        let mut writer = Limited(Vec::new());
        writer.write_all(&vec![b'x'; MAX_JSON_BYTES - 1]).unwrap();
        assert!(writer.write_all(b"xx").is_err());
        assert_eq!(writer.0.len(), MAX_JSON_BYTES - 1);
        assert!(
            encode(&"x".repeat(MAX_JSON_BYTES))
                .unwrap_err()
                .contains("2 MiB")
        );
    }
}
