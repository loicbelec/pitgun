//! Experimental domain-neutral observations. No controller, domain action,
//! provider, transport or presentation policy is implied by an observation.
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, de};

use crate::{
    ArtifactIdentity, Digest, ExecutionId, Identifier, LogicalClockV1, canonical_json_digest,
};

const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;
pub const MAX_OBSERVATION_SOURCE_RECORDS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SimulationObservationVersion {
    #[serde(rename = "pitgun.simulation-observation/v1")]
    V1,
}

/// Closed span of reported measurement times, on the observation's clock. The
/// domain defines aggregation support; this is not necessarily an integration
/// interval or a model step, and overlapping history windows are legal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationCoverageV1 {
    pub start_tick: u64,
    pub end_tick: u64,
}

/// Frozen identity and availability horizon. The execution/run association and
/// release permission must be checked by the host; hashes are not authorization.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationMetadataV1 {
    pub execution_id: ExecutionId,
    pub run_digest: Digest,
    /// One independently ordered view within an execution (not a domain enum).
    pub stream_id: Identifier,
    pub sequence: u64,
    pub clock: LogicalClockV1,
    pub observed_through_tick: u64,
    pub coverage: ObservationCoverageV1,
    /// Digest is the canonical JSON digest of the exact schema document, not
    /// its HTTP location. Resolve from pinned local/catalog artifacts only.
    pub payload_schema: ArtifactIdentity,
    /// Ordered content digests of committed source records, if available. Empty
    /// means no source-record linkage is asserted; never manufacture event IDs.
    pub source_records: Vec<Digest>,
}

impl ObservationMetadataV1 {
    fn validate(&self) -> Result<(), ObservationError> {
        for value in [
            self.sequence,
            self.observed_through_tick,
            self.coverage.start_tick,
            self.coverage.end_tick,
        ] {
            if value > MAX_SAFE_INTEGER {
                return Err(ObservationError(
                    "observation integer exceeds I-JSON range".into(),
                ));
            }
        }
        if self.coverage.start_tick > self.coverage.end_tick
            || self.coverage.end_tick > self.observed_through_tick
        {
            return Err(ObservationError(
                "observation coverage exceeds its horizon".into(),
            ));
        }
        if self.source_records.len() > MAX_OBSERVATION_SOURCE_RECORDS
            || self
                .source_records
                .iter()
                .enumerate()
                .any(|(i, id)| self.source_records[..i].contains(id))
        {
            return Err(ObservationError(
                "observation source references must be bounded and unique".into(),
            ));
        }
        Ok(())
    }
}

/// Typed domain payload in a shared lifecycle envelope. Deserialization checks
/// structural metadata and content digest. Domain semantic validation and the
/// schema identity allowlist remain the caller's responsibility.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SimulationObservationV1<Payload> {
    schema_version: SimulationObservationVersion,
    metadata: ObservationMetadataV1,
    payload_digest: Digest,
    payload: Payload,
}

impl<Payload: Serialize> SimulationObservationV1<Payload> {
    pub fn new(
        metadata: ObservationMetadataV1,
        payload: Payload,
    ) -> Result<Self, ObservationError> {
        metadata.validate()?;
        let payload_digest =
            canonical_json_digest(&payload).map_err(|e| ObservationError(e.to_string()))?;
        Ok(Self {
            schema_version: SimulationObservationVersion::V1,
            metadata,
            payload_digest,
            payload,
        })
    }

    /// Full observation identity includes run, execution, stream, horizon,
    /// schema identity and payload. Never substitute the payload-only digest.
    pub fn digest(&self) -> Result<Digest, ObservationError> {
        canonical_json_digest(self).map_err(|e| ObservationError(e.to_string()))
    }
}

impl<Payload> SimulationObservationV1<Payload> {
    pub fn metadata(&self) -> &ObservationMetadataV1 {
        &self.metadata
    }
    pub fn payload(&self) -> &Payload {
        &self.payload
    }
    pub fn payload_digest(&self) -> Digest {
        self.payload_digest
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ObservationWire<Payload> {
    schema_version: SimulationObservationVersion,
    metadata: ObservationMetadataV1,
    payload_digest: Digest,
    payload: Payload,
}

impl<'de, Payload: Deserialize<'de> + Serialize> Deserialize<'de>
    for SimulationObservationV1<Payload>
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = ObservationWire::<Payload>::deserialize(deserializer)?;
        let observation = Self::new(wire.metadata, wire.payload).map_err(de::Error::custom)?;
        if wire.payload_digest != observation.payload_digest
            || wire.schema_version != observation.schema_version
        {
            return Err(de::Error::custom("observation content digest mismatch"));
        }
        Ok(observation)
    }
}

/// Optional per-view cursor. Skipped observations are legal (a consumer may
/// subscribe only at consultation points); duplicates and regressions are not.
/// Failed acceptance leaves the cursor unchanged. Persist it with host state.
#[derive(Clone, Debug, Default)]
pub struct ObservationCursorV1 {
    latest: Option<CursorState>,
}

// Keep only stream identity and ordering. Source records and coverage belong
// to the observation itself. No metadata allocations after the first sample.
#[derive(Clone, Debug)]
struct CursorState {
    execution_id: ExecutionId,
    run_digest: Digest,
    stream_id: Identifier,
    clock: LogicalClockV1,
    payload_schema: ArtifactIdentity,
    sequence: u64,
    observed_through_tick: u64,
}

impl ObservationCursorV1 {
    pub fn accept<Payload>(
        &mut self,
        observation: &SimulationObservationV1<Payload>,
    ) -> Result<(), ObservationError> {
        let current = observation.metadata();
        // The envelope is immutable. Both construction and deserialization
        // have already checked its horizon, coverage and source references.
        if let Some(previous) = &mut self.latest {
            if current.execution_id != previous.execution_id
                || current.run_digest != previous.run_digest
                || current.stream_id != previous.stream_id
                || current.clock != previous.clock
                || current.payload_schema != previous.payload_schema
            {
                return Err(ObservationError(
                    "observation changed execution, view, clock or schema identity".into(),
                ));
            }
            if current.sequence <= previous.sequence
                || current.observed_through_tick < previous.observed_through_tick
            {
                return Err(ObservationError(
                    "observation sequence or horizon regressed".into(),
                ));
            }
            previous.sequence = current.sequence;
            previous.observed_through_tick = current.observed_through_tick;
        } else {
            self.latest = Some(CursorState {
                execution_id: current.execution_id,
                run_digest: current.run_digest,
                stream_id: current.stream_id.clone(),
                clock: current.clock.clone(),
                payload_schema: current.payload_schema.clone(),
                sequence: current.sequence,
                observed_through_tick: current.observed_through_tick,
            });
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationError(pub String);
impl fmt::Display for ObservationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ObservationError {}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn metadata(sequence: u64, end: u64) -> ObservationMetadataV1 {
        ObservationMetadataV1 {
            execution_id: "019b0000-0000-7000-8000-000000000001".parse().unwrap(),
            run_digest: Digest::from_bytes(b"run"),
            stream_id: Identifier::new("sample.readings").unwrap(),
            sequence,
            clock: LogicalClockV1::new(0, 1, 1).unwrap(),
            observed_through_tick: end,
            coverage: ObservationCoverageV1 {
                start_tick: 0,
                end_tick: end,
            },
            payload_schema: ArtifactIdentity {
                id: Identifier::new("sample-readings").unwrap(),
                version: "0.1.0".parse().unwrap(),
                digest: Digest::from_bytes(b"schema"),
            },
            source_records: vec![],
        }
    }

    #[test]
    fn roundtrip_checks_payload_and_full_identity_binds_metadata() {
        let first =
            SimulationObservationV1::new(metadata(0, 10), json!({"reading": 12.5})).unwrap();
        let wire = serde_json::to_value(&first).unwrap();
        let decoded: SimulationObservationV1<Value> = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(decoded, first);
        let second =
            SimulationObservationV1::new(metadata(1, 20), first.payload().clone()).unwrap();
        assert_eq!(first.payload_digest(), second.payload_digest());
        assert_ne!(first.digest().unwrap(), second.digest().unwrap());
        let mut altered = wire.clone();
        altered["payload"]["reading"] = json!(13);
        assert!(serde_json::from_value::<SimulationObservationV1<Value>>(altered).is_err());
        let mut extra = wire;
        extra["provider"] = json!("remote");
        assert!(serde_json::from_value::<SimulationObservationV1<Value>>(extra).is_err());
    }

    #[test]
    fn rejects_future_coverage_duplicate_sources_unsafe_and_nonfinite_payloads() {
        let mut m = metadata(0, 10);
        m.coverage.end_tick = 11;
        assert!(SimulationObservationV1::new(m, json!({})).is_err());
        let mut m = metadata(0, 10);
        m.source_records = vec![Digest::from_bytes(b"x"); 2];
        assert!(SimulationObservationV1::new(m, json!({})).is_err());
        assert!(
            SimulationObservationV1::new(metadata(MAX_SAFE_INTEGER + 1, 10), json!({})).is_err()
        );
        assert!(SimulationObservationV1::new(metadata(0, 10), f64::NAN).is_err());
    }

    #[test]
    fn cursor_rejects_cross_run_duplicate_and_regression_transactionally() {
        let observation = |m| SimulationObservationV1::new(m, json!({})).unwrap();
        let mut cursor = ObservationCursorV1::default();
        let first = observation(metadata(0, 10));
        cursor.accept(&first).unwrap();
        assert!(cursor.accept(&first).is_err());
        let mut crossed = metadata(1, 20);
        crossed.run_digest = Digest::from_bytes(b"other");
        assert!(cursor.accept(&observation(crossed)).is_err());
        assert!(cursor.accept(&observation(metadata(1, 9))).is_err());
        cursor.accept(&observation(metadata(4, 20))).unwrap();
    }
}
