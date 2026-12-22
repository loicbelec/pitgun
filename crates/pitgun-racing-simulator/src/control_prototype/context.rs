//! Local opt-in observations and consultation cadence. No provider quota, UI,
//! inference clock or foreign domain belongs in this Racing policy.
use super::*;
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControllerContextPolicyVersion {
    #[serde(rename = "pitgun.racing-controller-context-policy/v1")]
    V1,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControllerContextPolicy {
    pub schema_version: ControllerContextPolicyVersion,
    pub history_laps: u8,
}
impl ControllerContextPolicy {
    pub(super) fn validate(&self) -> Result<(), String> {
        if !(1..=5).contains(&self.history_laps) {
            return Err("controller context history must contain 1..5 completed laps".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConsultationPolicyVersion {
    #[serde(rename = "pitgun.racing-consultation-policy/v1")]
    V1,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConsultationCadence {
    EventsOnly,
    EveryLaps { interval: u16 },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsultationPolicy {
    pub schema_version: ConsultationPolicyVersion,
    pub cadence: ConsultationCadence,
}
impl ConsultationPolicy {
    pub(super) fn validate(&self) -> Result<(), String> {
        if let ConsultationCadence::EveryLaps { interval } = self.cadence
            && !(1..=128).contains(&interval)
        {
            return Err("consultation interval must be 1..128 laps".into());
        }
        Ok(())
    }
    pub(super) fn scheduled(&self, lap: u16) -> bool {
        match self.cadence {
            ConsultationCadence::EventsOnly => false,
            ConsultationCadence::EveryLaps { interval } => lap.is_multiple_of(interval),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControllerStatePhase {
    AfterLap,
    AfterLapAndService,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControllerLapFact {
    pub lap: u16,
    pub end_at_us: u64,
    /// Same native lap-time semantics as the original observation. The service
    /// marker is separate; this is not a new estimated net/clean pace measure.
    pub lap_time_ms: u64,
    pub completed_lap_tire_id: String,
    pub state_tire_id: String,
    pub state_phase: ControllerStatePhase,
    pub fuel_mass_kg: f64,
    pub tire_wear_fraction: f64,
    pub tire_surface_temperature_c: f64,
    pub tire_carcass_temperature_c: Option<f64>,
    pub engine_temperature_c: f64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsultationReason {
    ScheduledCadence,
    PlannedStopReview,
    RivalStopEpisode,
    FixedDecisionLap,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControllerContextVersion {
    #[serde(rename = "pitgun.racing-controller-context/v1")]
    V1,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControllerContext {
    pub schema_version: ControllerContextVersion,
    pub policy_digest: Digest,
    pub observed_at_us: u64,
    pub measurement: ControllerLapFact,
    /// Ordered, full completed player laps, never an in-flight service prefix.
    pub recent_laps: Vec<ControllerLapFact>,
    pub consultation_policy_digest: Option<Digest>,
    pub review_reasons: Vec<ConsultationReason>,
}
impl ControllerContext {
    pub fn digest(&self) -> Result<Digest, String> {
        canonical_json_digest(self).map_err(|e| e.to_string())
    }
}

#[derive(Default)]
pub(super) struct ContextHistory {
    laps: VecDeque<ControllerLapFact>,
    /// Last committed solver service, including same-compound changes that
    /// have since fallen out of the bounded history.
    pub(super) last_service_lap: u16,
}

impl LocalControlledRacingSession {
    /// The latest disclosed full-lap context, even on laps with no consultation.
    /// Reading this does not pull/compute a batch or grant another action window.
    pub fn latest_controller_context(&self) -> Result<Option<ControllerContext>, String> {
        let Some(policy) = &self.config.controller_context else {
            return Ok(None);
        };
        self.context_for_policy(policy)
    }

    pub(super) fn context_for_policy(
        &self,
        policy: &ControllerContextPolicy,
    ) -> Result<Option<ControllerContext>, String> {
        let Some(measurement) = self.context_history.laps.back().cloned() else {
            return Ok(None);
        };
        Ok(Some(ControllerContext {
            schema_version: ControllerContextVersion::V1,
            policy_digest: canonical_json_digest(policy).map_err(|e| e.to_string())?,
            observed_at_us: measurement.end_at_us,
            measurement,
            recent_laps: self.context_history.laps.iter().cloned().collect(),
            consultation_policy_digest: self
                .config
                .consultation
                .as_ref()
                .map(canonical_json_digest)
                .transpose()
                .map_err(|e| e.to_string())?,
            review_reasons: vec![],
        }))
    }

    /// Capture before computing the next prefix. pending/opening observations
    /// keep their original snapshot; a precomputed service frontier is not past.
    pub(super) fn refresh_controller_context(&mut self) -> Result<(), String> {
        let Some(policy) = self
            .config
            .controller_context
            .as_ref()
            .or(self.advisory_history.as_ref())
        else {
            return Ok(());
        };
        if self.session.service_pending {
            return Ok(());
        }
        let player = self
            .session
            .competitors
            .iter()
            .find(|c| c.is_player)
            .ok_or("missing player")?;
        let Some(lap) = &player.latest_lap else {
            return Ok(());
        };
        if self
            .context_history
            .laps
            .back()
            .is_some_and(|old| old.lap >= lap.lap_index)
        {
            return Ok(());
        }
        let completed = usize::from(lap.lap_index);
        let used = player
            .stint_plan
            .tire_by_lap
            .get(completed - 1)
            .ok_or("missing completed compound")?
            .clone();
        // The boolean comes from the actual solver transition. A future plan or
        // zero wear is never used to infer whether a service happened.
        let (phase, state_tire_id) = if lap.pit_stop_completed {
            (
                ControllerStatePhase::AfterLapAndService,
                player
                    .stint_plan
                    .tire_by_lap
                    .get(completed)
                    .ok_or("service after final lap has no measured compound identity")?
                    .clone(),
            )
        } else {
            (ControllerStatePhase::AfterLap, used.clone())
        };
        if lap.pit_stop_completed {
            self.context_history.last_service_lap = lap.lap_index;
        }
        self.context_history.laps.push_back(ControllerLapFact {
            lap: lap.lap_index,
            end_at_us: crate::physical_time_us(lap.cumulative_time_s),
            lap_time_ms: (lap.lap_time_s * 1000.0).round() as u64,
            completed_lap_tire_id: used,
            state_tire_id,
            state_phase: phase,
            fuel_mass_kg: lap.state_after_lap.fuel_mass,
            tire_wear_fraction: lap.state_after_lap.tire_wear,
            tire_surface_temperature_c: lap.state_after_lap.tire_temp,
            tire_carcass_temperature_c: lap.thermal_v2.as_ref().map(|t| t.carcass_temperature_c),
            engine_temperature_c: lap.state_after_lap.engine_temp,
        });
        while self.context_history.laps.len() > usize::from(policy.history_laps) {
            self.context_history.laps.pop_front();
        }
        Ok(())
    }
}
