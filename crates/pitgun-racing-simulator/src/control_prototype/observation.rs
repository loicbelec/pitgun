//! Racing projection into the experimental shared observation envelope. This
//! view adds no physics, controller permission, event or automatic model call.
use super::*;
use pitgun_contract::{
    ArtifactIdentity, ExecutionId, Identifier, LogicalClockV1, ObservationCoverageV1,
    ObservationMetadataV1, SimulationObservationV1,
};
use std::sync::OnceLock;

pub fn racing_context_schema_identity() -> ArtifactIdentity {
    static IDENTITY: OnceLock<ArtifactIdentity> = OnceLock::new();
    IDENTITY
        .get_or_init(|| {
            let schema: serde_json::Value = serde_json::from_str(include_str!(
                "../../../../schemas/racing-controller-context/v1.json"
            ))
            .expect("checked-in Racing context schema");
            ArtifactIdentity {
                id: Identifier::new("racing-controller-context").unwrap(),
                version: "1.0.0".parse().unwrap(),
                digest: canonical_json_digest(&schema).expect("canonical schema"),
            }
        })
        .clone()
}

impl ControllerContext {
    /// Semantic checks complement the published structural schema. This is a
    /// past-measurement view, not a forecast or a calibrated life estimate.
    pub fn validate(&self) -> Result<(), String> {
        const MAX_SAFE: u64 = 9_007_199_254_740_991;
        if self.recent_laps.is_empty()
            || self.recent_laps.len() > 5
            || self.recent_laps.last() != Some(&self.measurement)
            || self.observed_at_us != self.measurement.end_at_us
            || self.review_reasons.len() > 4
            || self
                .review_reasons
                .iter()
                .enumerate()
                .any(|(i, r)| self.review_reasons[..i].contains(r))
            || (self
                .review_reasons
                .contains(&ConsultationReason::ScheduledCadence)
                && self.consultation_policy_digest.is_none())
        {
            return Err("invalid Racing context measurement/history/policy".into());
        }
        let tire = |id: &str| {
            !id.is_empty()
                && id.len() <= 32
                && id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        };
        for row in &self.recent_laps {
            if row.lap == 0
                || row.lap > 256
                || row.end_at_us > MAX_SAFE
                || row.end_at_us > self.observed_at_us
                || row.lap_time_ms > MAX_SAFE
                || !tire(&row.completed_lap_tire_id)
                || !tire(&row.state_tire_id)
                || !row.fuel_mass_kg.is_finite()
                || row.fuel_mass_kg < 0.0
                || !row.tire_wear_fraction.is_finite()
                || !(0.0..=1.0).contains(&row.tire_wear_fraction)
                || !row.tire_surface_temperature_c.is_finite()
                || !row.engine_temperature_c.is_finite()
                || row
                    .tire_carcass_temperature_c
                    .is_some_and(|t| !t.is_finite())
                || (row.state_phase == ControllerStatePhase::AfterLap
                    && row.state_tire_id != row.completed_lap_tire_id)
            {
                return Err("invalid Racing completed-lap fact".into());
            }
        }
        if self
            .recent_laps
            .windows(2)
            .any(|p| p[1].lap != p[0].lap + 1 || p[1].end_at_us <= p[0].end_at_us)
        {
            return Err("Racing history is not consecutive increasing completed facts".into());
        }
        Ok(())
    }

    fn envelope(
        &self,
        execution_id: ExecutionId,
        run_digest: Digest,
        consultation: Option<(u64, Digest)>,
    ) -> Result<SimulationObservationV1<Self>, String> {
        self.validate()?;
        let (stream, sequence, source_records) = match consultation {
            Some((sequence, parent)) => ("racing.player.consultations", sequence, vec![parent]),
            None => {
                if !self.review_reasons.is_empty() {
                    return Err(
                        "consultation context cannot be relabelled as a read observation".into(),
                    );
                }
                (
                    "racing.player.completed-laps",
                    u64::from(self.measurement.lap - 1),
                    vec![],
                )
            }
        };
        SimulationObservationV1::new(
            ObservationMetadataV1 {
                execution_id,
                run_digest,
                stream_id: Identifier::new(stream).map_err(|e| e.to_string())?,
                sequence,
                clock: LogicalClockV1::new(0, 1, 1).map_err(|e| e.to_string())?,
                observed_through_tick: self.observed_at_us,
                coverage: ObservationCoverageV1 {
                    start_tick: self.recent_laps[0].end_at_us,
                    end_tick: self.observed_at_us,
                },
                payload_schema: racing_context_schema_identity(),
                source_records,
            },
            self.clone(),
        )
        .map_err(|e| e.to_string())
    }
}

impl LocalControlledRacingSession {
    /// Pending consultation view from native state, without JSON round-tripping
    /// floating-point facts or advancing the session to discover a decision.
    pub fn pending_simulation_observation(
        &self,
        execution_id: ExecutionId,
    ) -> Result<Option<SimulationObservationV1<ControllerContext>>, String> {
        self.pending
            .as_ref()
            .map(|o| o.simulation_observation(execution_id))
            .transpose()
    }
    /// Read-only local view; execution_id is supplied by the host and must be
    /// bound to this run before disclosure. Never advances the solver.
    pub fn latest_simulation_observation(
        &self,
        execution_id: ExecutionId,
    ) -> Result<Option<SimulationObservationV1<ControllerContext>>, String> {
        self.latest_controller_context()?
            .map(|c| c.envelope(execution_id, self.run_digest, None))
            .transpose()
    }
}

impl PlayerObservation {
    /// Separate ordered consultation view, retaining its exact native parent
    /// digest. It still does not grant an action; proposals bind the native
    /// observation/window. The host controls playback-horizon release.
    pub fn simulation_observation(
        &self,
        execution_id: ExecutionId,
    ) -> Result<SimulationObservationV1<ControllerContext>, String> {
        let c = self
            .context
            .as_ref()
            .ok_or("Racing observation has no opted-in context")?;
        self.observation_with_context(execution_id, c)
    }

    // The first source record is always the unmodified native observation.
    pub(super) fn observation_with_context(
        &self,
        execution_id: ExecutionId,
        c: &ControllerContext,
    ) -> Result<SimulationObservationV1<ControllerContext>, String> {
        let m = &c.measurement;
        if self.domain != "racing"
            || m.lap != self.completed_laps
            || self.completed_laps >= self.total_laps
            || m.lap_time_ms != self.last_lap_time_ms
            || m.fuel_mass_kg != self.fuel_mass_kg
            || m.tire_wear_fraction != self.tire_wear_fraction
            || m.tire_surface_temperature_c != self.tire_temperature_c
            || m.engine_temperature_c != self.engine_temperature_c
            || c.observed_at_us
                .abs_diff(self.cumulative_time_ms.saturating_mul(1000))
                > 500
            || self
                .window
                .as_ref()
                .is_some_and(|w| w.opened_at_us != c.observed_at_us)
            || self
                .strategy
                .as_ref()
                .is_some_and(|s| s.completed_lap_tire_id != m.completed_lap_tire_id)
        {
            return Err("Racing context does not match its native parent observation".into());
        }
        c.envelope(
            execution_id,
            self.run_digest,
            Some((self.decision_sequence, self.digest()?)),
        )
    }
}
