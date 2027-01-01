//! Local experimental decision boundary. Not a published workload, Authority
//! permission, benchmark identity or stable cross-domain wire contract.
//!
//! The host supplies pinned inputs and persists the journal. This module has
//! no clock, provider, network, renderer or access to a competitor's future.

mod context;
mod decision;
pub(crate) mod energy;
pub use decision::{
    StrategyBrief, StrategyOption, provider::StrategyProjection, strategy_brief_identity,
};
mod observation;
mod relevance;
pub mod report;
use context::ContextHistory;
pub use context::{
    ConsultationCadence, ConsultationPolicy, ConsultationPolicyVersion, ConsultationReason,
    ControllerContext, ControllerContextPolicy, ControllerContextPolicyVersion,
    ControllerContextVersion, ControllerLapFact, ControllerStatePhase,
};
pub use observation::racing_context_schema_identity;
use relevance::RivalPitFilter;
pub use relevance::{RivalPitEpisode, RivalPitEvidence, RivalPitPolicy, RivalPitPolicyVersion};

#[cfg(test)]
use crate::start_incremental_race_with_catalog_and_v3_fuel_contract_candidate;
use std::collections::BTreeMap;

use pitgun_contract::{Digest, canonical_json_digest};
use serde::{Deserialize, Serialize};

use crate::{
    EmbeddedCatalog, IncrementalExecutionStreamEventV1, IncrementalRacingSession, PitStop,
    RaceOutput, RacingCatalogSnapshot, RacingDriverInstructionTimelineV1,
    RacingSessionStreamBatchV1, RunRaceRequest, TireParams,
    racing_model_v3_fuel_contract_candidate_identity, start_fuel_contract_control_mode,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrototypeVersion {
    #[serde(rename = "pitgun.racing-control-prototype/v1")]
    V1,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalControlConfig {
    pub execution_id: String,
    /// Hash of the exact runtime artifact; supplied by the local runner, not
    /// remotely attested. Replay requires this same runtime, not just a label.
    pub runtime_digest: Digest,
    /// Opt-in local career bridge; omitted journals keep the fuel-contract workload.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physics: Option<CareerControlPhysics>,
    /// One-based count of completed laps. Strictly increasing, before finish.
    pub decision_laps: Vec<u16>,
    pub allowed_tire_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_windows: Option<ServiceWindowPolicy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_policy: Option<RivalPitPolicy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planned_stop_reviews: Option<PlannedStopReviewPolicy>,
    /// Opt-in own-plan detail only. Omission preserves historical observations/digests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strategy_observation: Option<StrategyObservationPolicy>,
    /// Candidate only. Omission preserves historical config/observation bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controller_context: Option<ControllerContextPolicy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consultation: Option<ConsultationPolicy>,
    /// Native experiment only. Omission preserves existing run identities.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advance_next_stop: Option<AdvanceNextStopVersion>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdvanceNextStopVersion {
    #[serde(rename = "pitgun.racing-advance-next-stop/v1")]
    V1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StrategyObservationVersion {
    #[serde(rename = "pitgun.racing-strategy-observation/v1")]
    V1,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrategyObservationPolicy {
    pub schema_version: StrategyObservationVersion,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclaredRemainingStint {
    pub from_lap: u16,
    pub through_lap: u16,
    pub tire_id: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrategyObservation {
    pub schema_version: StrategyObservationVersion,
    /// Compound used for the completed lap, not the next-lap assignment or
    /// a claim about state after a possible end-of-lap service.
    pub completed_lap_tire_id: String,
    /// Declared own plan as currently modified by accepted actions. No solved
    /// future performance, opponent plans, or host scheduling clocks.
    pub remaining_stints: Vec<DeclaredRemainingStint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlannedStopReviewVersion {
    #[serde(rename = "pitgun.racing-planned-stop-review/v1")]
    V1,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannedStopReviewPolicy {
    pub schema_version: PlannedStopReviewVersion,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannedStopReview {
    pub schema_version: PlannedStopReviewVersion,
    pub policy_digest: Digest,
    pub episode_id: Digest,
    pub observed_at_us: u64,
    pub planned_pit_lap: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CareerControlPhysics {
    #[serde(rename = "pitgun.local-qualified-career/v1")]
    QualifiedCareerV1,
    #[serde(rename = "pitgun.local-career-power-unit-thermal/v1")]
    PowerUnitThermalV1,
    #[serde(rename = "pitgun.local-career-power-unit-thermal/v2")]
    PowerUnitThermalPowerV2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceWindowVersion {
    #[serde(rename = "pitgun.racing-service-window/v1")]
    V1,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceWindowPolicy {
    pub schema_version: ServiceWindowVersion,
    pub closing_margin_us: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceWindow {
    pub schema_version: ServiceWindowVersion,
    pub opened_at_us: u64,
    pub deadline_at_us: u64,
    pub service_at_us: u64,
    pub service_lap: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerObservation {
    pub version: PrototypeVersion,
    pub domain: String,
    pub run_digest: Digest,
    pub decision_sequence: u64,
    pub completed_laps: u16,
    pub total_laps: u16,
    pub player_id: String,
    pub last_lap_time_ms: u64,
    pub cumulative_time_ms: u64,
    pub fuel_mass_kg: f64,
    pub tire_wear_fraction: f64,
    pub tire_temperature_c: f64,
    pub engine_temperature_c: f64,
    pub next_lap_tire_id: String,
    pub remaining_planned_pit_laps: Vec<u16>,
    pub allowed_tire_ids: Vec<String>,
    pub can_pit_next_lap: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<Box<ServiceWindow>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<Box<RivalPitEpisode>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planned_review: Option<Box<PlannedStopReview>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strategy: Option<Box<StrategyObservation>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<Box<ControllerContext>>,
}

impl PlayerObservation {
    pub fn digest(&self) -> Result<Digest, String> {
        canonical_json_digest(self).map_err(|error| error.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    KeepPlan,
    /// Service at the end of completed_laps + 1; this tire replaces the
    /// remaining stint plan from the following lap through to the finish.
    PitNextLap {
        tire_id: String,
    },
    /// Move the named next stop to the open service lap, keeping all tires
    /// and subsequent stops. The target is the original one-based pit lap.
    AdvanceNextStop {
        planned_pit_lap: u16,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProposalSource {
    ReferenceController,
    Manual,
    /// The host selected the fallback; it must not impersonate a controller.
    Fallback {
        reason: FallbackReason,
    },
}

pub use pitgun_contract::mission::FallbackReason;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub version: PrototypeVersion,
    pub run_digest: Digest,
    pub decision_sequence: u64,
    pub completed_laps: u16,
    pub observation_digest: Digest,
    pub idempotency_key: String,
    pub source: ProposalSource,
    pub action: Action,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_at_us: Option<u64>,
}

impl Proposal {
    pub fn for_observation(
        observation: &PlayerObservation,
        idempotency_key: String,
        source: ProposalSource,
        action: Action,
    ) -> Result<Self, String> {
        Ok(Self {
            version: PrototypeVersion::V1,
            run_digest: observation.run_digest,
            decision_sequence: observation.decision_sequence,
            completed_laps: observation.completed_laps,
            observation_digest: observation.digest()?,
            idempotency_key,
            source,
            action,
            decision_at_us: observation.window.as_ref().map(|w| w.opened_at_us),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppliedDecision {
    pub proposal: Proposal,
    /// None for keep; otherwise one-based end-of-lap service boundary.
    pub pit_after_lap: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "payload", rename_all = "snake_case")]
pub enum JournalEntry {
    Observation(PlayerObservation),
    Proposal(Proposal),
    Rejected { reason: String },
    Applied(AppliedDecision),
    Duplicate { idempotency_key: String },
}

pub enum ControlStep {
    Batch(RacingSessionStreamBatchV1),
    /// Repeated pulls return the same frozen observation without computing.
    AwaitingDecision(Box<PlayerObservation>),
}

pub struct LocalControlledRacingSession {
    session: IncrementalRacingSession,
    run_digest: Digest,
    config: LocalControlConfig,
    tires: BTreeMap<String, TireParams>,
    next_decision: usize,
    event_filter: RivalPitFilter,
    reviewed_stops: std::collections::BTreeSet<u16>,
    pending: Option<PlayerObservation>,
    opening: Option<(PlayerObservation, u64)>,
    service_resolved: bool,
    accepted: BTreeMap<String, AppliedDecision>,
    journal: Vec<JournalEntry>,
    context_history: ContextHistory,
    report: Option<Box<report::Collector>>,
    // A read-only view for the host, never part of a signed PlayerObservation.
    advisory_history: Option<ControllerContextPolicy>,
}

impl LocalControlledRacingSession {
    /// Pins a local workload, catalogue, initial timeline, runtime
    /// digest and delegated capabilities before computing anything.
    pub fn start(
        request: RunRaceRequest,
        snapshot: &RacingCatalogSnapshot,
        timeline: RacingDriverInstructionTimelineV1,
        config: LocalControlConfig,
    ) -> Result<Self, String> {
        Self::start_with_runtime(
            request,
            snapshot,
            timeline,
            config,
            crate::qualified_career::CareerRuntime::for_catalog(snapshot),
        )
    }

    pub(crate) fn start_with_runtime(
        request: RunRaceRequest,
        snapshot: &RacingCatalogSnapshot,
        timeline: RacingDriverInstructionTimelineV1,
        config: LocalControlConfig,
        runtime: crate::qualified_career::CareerRuntime,
    ) -> Result<Self, String> {
        if config.execution_id.trim().is_empty() || config.execution_id.len() > 128 {
            return Err("execution_id must contain 1..128 bytes".to_string());
        }
        if let Some(policy) = &config.event_policy {
            policy.validate()?;
            if policy.schema_version == RivalPitPolicyVersion::V2
                && config.planned_stop_reviews.is_none()
            {
                return Err("early rival alerts require planned reviews".into());
            }
            if config.service_windows.is_none() || !config.decision_laps.is_empty() {
                return Err(
                    "event policy requires service windows and no scheduled decision laps".into(),
                );
            }
        }
        if config.planned_stop_reviews.is_some()
            && (config.service_windows.is_none() || !config.decision_laps.is_empty())
        {
            return Err(
                "planned reviews require service windows and no fixed decision laps".into(),
            );
        }
        if config.advance_next_stop.is_some()
            && (config.strategy_observation.is_none()
                || config.event_policy.as_ref().map(|p| p.schema_version)
                    != Some(RivalPitPolicyVersion::V2))
        {
            return Err("advancing a stop requires plan detail and v2 service reviews".into());
        }
        if let Some(policy) = &config.controller_context {
            policy.validate()?;
        }
        if let Some(policy) = &config.consultation {
            policy.validate()?;
            if config.service_windows.is_none()
                || config.controller_context.is_none()
                || !config.decision_laps.is_empty()
            {
                return Err("consultation cadence requires context, service windows and no fixed decision laps".into());
            }
        }
        let laps = request.input.race.laps;
        if config
            .decision_laps
            .iter()
            .any(|lap| *lap == 0 || *lap >= laps)
            || config
                .decision_laps
                .windows(2)
                .any(|pair| pair[0] >= pair[1])
        {
            return Err(
                "decision laps must increase strictly between start and finish".to_string(),
            );
        }
        if request
            .input
            .race
            .competitors
            .iter()
            .filter(|c| c.is_player)
            .count()
            != 1
        {
            return Err("local control requires exactly one explicit player".to_string());
        }
        let catalog = EmbeddedCatalog::from_snapshot(snapshot)?;
        let mut tires = BTreeMap::new();
        for id in &config.allowed_tire_ids {
            let tire = catalog
                .tires
                .get(id)
                .ok_or_else(|| format!("unknown delegated tire {id}"))?;
            if tires.insert(id.clone(), tire.clone()).is_some() {
                return Err("delegated tires must be unique".to_string());
            }
        }
        if config.physics == Some(CareerControlPhysics::QualifiedCareerV1) {
            let mut profile = crate::qualified_career::profile(snapshot)?;
            // The new candidate's live replacements must use the same era-specific
            // compounds and arithmetic as its initially resolved thermal model.
            // Keep historical service identities on their original compiler path.
            let model = crate::qualified_career::model_identity_for(snapshot)?;
            let portable = model == crate::qualified_career::five_era_model_identity()
                || crate::qualified_career::is_power_units_model(&model);
            if portable
                && let Some(operating) = profile
                    .tire_operating_by_era
                    .get(&request.era.unwrap_or(request.input.era).to_string())
            {
                profile.tire_operating = Some(operating.clone());
            }
            let compiled = crate::qualified_career::compile_tires(snapshot, &profile)?;
            for (id, tire) in &mut tires {
                *tire = compiled.tire(id)?.clone();
                if portable {
                    tire.math_semantics = Some(pitgun_racing_solver::PortableMathV1::SoftwareLibm);
                }
            }
        }
        let run_digest = canonical_json_digest(&(
            PrototypeVersion::V1,
            if config.physics == Some(CareerControlPhysics::QualifiedCareerV1) {
                runtime.model(snapshot, request.input.era)?
            } else if config.physics.is_some() {
                crate::workload::racing_model_v3_component_candidate_identity()
            } else {
                racing_model_v3_fuel_contract_candidate_identity()
            },
            snapshot.release_identity(),
            &request,
            &timeline,
            &config,
        ))
        .map_err(|error| error.to_string())?;
        if config
            .service_windows
            .as_ref()
            .is_some_and(|p| p.closing_margin_us > 30_000_000)
        {
            return Err("service closing margin exceeds 30 seconds".into());
        }
        let mut session = if config.physics == Some(CareerControlPhysics::QualifiedCareerV1) {
            if !timeline.events.is_empty() {
                return Err("qualified career currently uses fixed Balanced driving mode".into());
            }
            crate::qualified_career::start_with_runtime(
                request,
                snapshot,
                config.service_windows.is_some(),
                runtime,
            )?
        } else if config.physics.is_some() {
            if !timeline.events.is_empty() {
                return Err("career thermal control does not accept driver instructions".into());
            }
            let thermal = snapshot
                .power_unit_thermal_profile()
                .ok_or("career control requires the exact power-unit thermal profile")?;
            thermal.validate()?;
            let profile = crate::V3CandidateExperimentProfile {
                schema_version: crate::V3CandidateExperimentProfileVersion::V9,
                engine_thermal_resolution: None,
                ..crate::V3CandidateExperimentProfile::default()
            };
            crate::start_incremental_race_with_catalog_and_v3_component_profile(
                request,
                snapshot,
                &profile,
                thermal,
                None,
                config.service_windows.is_some(),
            )?
        } else {
            start_fuel_contract_control_mode(
                request,
                snapshot,
                timeline,
                config.service_windows.is_some(),
            )?
        };
        if config.physics == Some(CareerControlPhysics::PowerUnitThermalPowerV2) {
            session.enable_power_telemetry_v1()?;
        }
        if (config.planned_stop_reviews.is_some() || config.strategy_observation.is_some())
            && session
                .competitors
                .iter()
                .find(|c| c.is_player)
                .unwrap()
                .stint_plan
                .pit_laps
                .len()
                > 32
        {
            return Err(
                "strategy observations and planned reviews support at most 32 declared stops"
                    .into(),
            );
        }
        session.align_player_horizon = true;
        Ok(Self {
            session,
            run_digest,
            config,
            tires,
            next_decision: 0,
            event_filter: RivalPitFilter::default(),
            reviewed_stops: Default::default(),
            pending: None,
            opening: None,
            service_resolved: false,
            accepted: BTreeMap::new(),
            journal: Vec::new(),
            context_history: ContextHistory::default(),
            report: None,
            advisory_history: None,
        })
    }

    pub fn journal(&self) -> &[JournalEntry] {
        &self.journal
    }

    /// Read-only offline power contract; not part of historical evidence/streams.
    pub fn latest_player_power_telemetry_v1(
        &self,
    ) -> Result<Option<(u16, pitgun_racing_solver::power_telemetry::PowerTelemetryV1)>, String>
    {
        self.session.latest_player_power_telemetry_v1()
    }

    pub fn advance(&mut self) -> Result<ControlStep, String> {
        // A decision may only open when all facts at the boundary were delivered.
        if !self.session.pending_progress.is_empty() {
            return self.advance_window_batch();
        }
        if let Some(observation) = &self.pending {
            return Ok(ControlStep::AwaitingDecision(Box::new(observation.clone())));
        }
        if self.config.service_windows.is_some() {
            return self.advance_window();
        }
        let player = self
            .session
            .competitors
            .iter()
            .find(|c| c.is_player)
            .ok_or_else(|| "missing player".to_string())?;
        if let Some(lap) = &player.latest_lap
            && self.config.decision_laps.get(self.next_decision) == Some(&lap.lap_index)
        {
            let mut observation = self.completed_observation()?;
            if let Some(context) = observation.context.as_mut() {
                context
                    .review_reasons
                    .push(ConsultationReason::FixedDecisionLap);
            }
            self.journal
                .push(JournalEntry::Observation(observation.clone()));
            self.pending = Some(observation.clone());
            return Ok(ControlStep::AwaitingDecision(Box::new(observation)));
        }
        let batch = self.advance_batch()?;
        Ok(ControlStep::Batch(batch))
    }

    fn advance_batch(&mut self) -> Result<RacingSessionStreamBatchV1, String> {
        if !self.session.pending_progress.is_empty() {
            // Same solver step. The first page already updated lap statistics.
            return self.session.advance();
        }
        let batch = self.session.advance()?;
        self.refresh_controller_context()?;
        if let Some(report) = &mut self.report {
            report.observe(&self.session, &batch);
        }
        Ok(batch)
    }

    fn completed_observation(&self) -> Result<PlayerObservation, String> {
        let player = self
            .session
            .competitors
            .iter()
            .find(|c| c.is_player)
            .ok_or("missing player")?;
        let lap = player
            .latest_lap
            .as_ref()
            .ok_or("missing completed player lap")?;
        let completed = lap.lap_index;
        Ok(PlayerObservation {
            version: PrototypeVersion::V1,
            domain: "racing".to_string(),
            run_digest: self.run_digest,
            decision_sequence: self.next_decision as u64,
            completed_laps: completed,
            total_laps: self.session.laps,
            player_id: player.competitor_id.clone(),
            last_lap_time_ms: (lap.lap_time_s * 1000.0).round() as u64,
            cumulative_time_ms: (lap.cumulative_time_s * 1000.0).round() as u64,
            fuel_mass_kg: lap.state_after_lap.fuel_mass,
            tire_wear_fraction: lap.state_after_lap.tire_wear,
            tire_temperature_c: lap.state_after_lap.tire_temp,
            engine_temperature_c: lap.state_after_lap.engine_temp,
            next_lap_tire_id: player.stint_plan.tire_by_lap[completed as usize].clone(),
            remaining_planned_pit_laps: player
                .stint_plan
                .pit_laps
                .iter()
                .copied()
                .filter(|lap| *lap > completed)
                .collect(),
            allowed_tire_ids: self.tires.keys().cloned().collect(),
            can_pit_next_lap: completed + 1 < self.session.laps && !self.tires.is_empty(),
            window: None,
            trigger: None,
            planned_review: None,
            context: self.latest_controller_context()?.map(Box::new),
            strategy: self.config.strategy_observation.as_ref().map(|policy| {
                let mut from = completed + 1;
                let mut remaining_stints = Vec::new();
                for through in player
                    .stint_plan
                    .pit_laps
                    .iter()
                    .copied()
                    .filter(|lap| *lap > completed)
                    .chain(std::iter::once(self.session.laps))
                {
                    remaining_stints.push(DeclaredRemainingStint {
                        from_lap: from,
                        through_lap: through,
                        tire_id: player.stint_plan.tire_by_lap[usize::from(from - 1)].clone(),
                    });
                    if through < self.session.laps {
                        from = through + 1;
                    }
                }
                Box::new(StrategyObservation {
                    schema_version: policy.schema_version,
                    completed_lap_tire_id: player.stint_plan.tire_by_lap
                        [usize::from(completed - 1)]
                    .clone(),
                    remaining_stints,
                })
            }),
        })
    }
    pub fn has_window_prefix(&self) -> bool {
        self.opening.is_some() && self.session.service_pending
    }

    fn advance_window(&mut self) -> Result<ControlStep, String> {
        if self.session.service_pending {
            if let Some((mut observation, opened_at_us)) = self.opening.clone() {
                let player = self
                    .session
                    .competitors
                    .iter()
                    .find(|c| c.is_player)
                    .unwrap();
                let lap = player.latest_lap.as_ref().unwrap();
                let service_at_us = crate::physical_time_us(lap.cumulative_time_s);
                let deadline_at_us = service_at_us.saturating_sub(
                    self.config
                        .service_windows
                        .as_ref()
                        .unwrap()
                        .closing_margin_us,
                );
                if deadline_at_us <= opened_at_us {
                    return Err("service window has no reaction interval".into());
                }
                self.opening = None;
                observation.window = Some(Box::new(ServiceWindow {
                    schema_version: ServiceWindowVersion::V1,
                    opened_at_us,
                    deadline_at_us,
                    service_at_us,
                    service_lap: lap.lap_index,
                }));
                self.journal
                    .push(JournalEntry::Observation(observation.clone()));
                self.pending = Some(observation.clone());
                return Ok(ControlStep::AwaitingDecision(Box::new(observation)));
            }
            if !self.service_resolved {
                self.session
                    .competitors
                    .iter_mut()
                    .find(|c| c.is_player)
                    .unwrap()
                    .solver
                    .resolve_service_boundary(None)?;
            }
            self.service_resolved = false;
            return self.advance_window_batch();
        }
        let player = self
            .session
            .competitors
            .iter()
            .find(|c| c.is_player)
            .unwrap();
        if let Some(lap) = &player.latest_lap
            && lap.lap_index < self.session.laps
        {
            let horizon = crate::physical_time_us(lap.cumulative_time_s);
            let mut observation = self.completed_observation()?;
            let next_stop = observation.remaining_planned_pit_laps.first().copied();
            let already_reviewed = self.config.planned_stop_reviews.is_some()
                && next_stop.is_some_and(|stop| self.reviewed_stops.contains(&stop));
            let selected = if already_reviewed {
                self.event_filter.discard_pending_stops();
                false
            } else {
                if let Some(policy) = &self.config.event_policy {
                    observation.trigger = self
                        .event_filter
                        .review(policy, &observation, horizon)?
                        .map(Box::new);
                }
                if let Some(policy) = &self.config.planned_stop_reviews
                    && let Some(stop) = next_stop
                    && observation.can_pit_next_lap
                    && stop == observation.completed_laps + relevance::PLANNED_LEAD
                {
                    let policy_digest =
                        canonical_json_digest(policy).map_err(|error| error.to_string())?;
                    observation.planned_review = Some(Box::new(PlannedStopReview {
                        schema_version: policy.schema_version,
                        policy_digest,
                        episode_id: canonical_json_digest(&(
                            observation.run_digest,
                            policy_digest,
                            horizon,
                            stop,
                        ))
                        .map_err(|error| error.to_string())?,
                        observed_at_us: horizon,
                        planned_pit_lap: stop,
                    }));
                }
                if self.config.event_policy.is_some() || self.config.planned_stop_reviews.is_some()
                {
                    observation.trigger.is_some() || observation.planned_review.is_some()
                } else {
                    self.config.decision_laps.get(self.next_decision) == Some(&lap.lap_index)
                }
            };
            let scheduled = self
                .config
                .consultation
                .as_ref()
                .is_some_and(|p| p.scheduled(lap.lap_index));
            // A prior stop review only suppresses that event episode. It cannot
            // suppress an independent every-lap controller consultation.
            if selected || scheduled {
                if let Some(context) = observation.context.as_mut() {
                    if scheduled {
                        context
                            .review_reasons
                            .push(ConsultationReason::ScheduledCadence);
                    }
                    if observation.planned_review.is_some() {
                        context
                            .review_reasons
                            .push(ConsultationReason::PlannedStopReview);
                    }
                    if observation.trigger.is_some() {
                        context
                            .review_reasons
                            .push(ConsultationReason::RivalStopEpisode);
                    }
                    if self.config.consultation.is_none()
                        && self.config.event_policy.is_none()
                        && self.config.planned_stop_reviews.is_none()
                    {
                        context
                            .review_reasons
                            .push(ConsultationReason::FixedDecisionLap);
                    }
                }
                // v1 closed an entire stop episode on either signal. In v2
                // only the planned review closes it. Service updates the plan.
                let closes = observation.planned_review.is_some()
                    || observation
                        .trigger
                        .as_ref()
                        .is_some_and(|t| t.schema_version == RivalPitPolicyVersion::V1);
                if closes
                    && self.config.planned_stop_reviews.is_some()
                    && let Some(stop) = next_stop
                {
                    self.reviewed_stops.insert(stop);
                }
                self.opening = Some((observation, horizon));
            }
        }
        self.advance_window_batch()
    }

    fn advance_window_batch(&mut self) -> Result<ControlStep, String> {
        let batch = self.advance_batch()?;
        if self.config.event_policy.is_some() {
            for record in batch.records() {
                if let IncrementalExecutionStreamEventV1::Progress(
                    crate::RacingSessionProgressV1::Event(event),
                ) = record.event()
                {
                    self.event_filter.ingest(event);
                }
            }
        }
        Ok(ControlStep::Batch(batch))
    }

    /// Validation failure leaves the boundary open. An identical retry returns
    /// its original receipt, even after advancing; it never applies twice.
    pub fn propose(&mut self, proposal: Proposal) -> Result<AppliedDecision, String> {
        self.journal.push(JournalEntry::Proposal(proposal.clone()));
        let result = self.validate_and_apply(&proposal);
        if let Err(reason) = &result {
            self.journal.push(JournalEntry::Rejected {
                reason: reason.clone(),
            });
        }
        result
    }

    // Racing has already simulated driving up to the service line. The
    // authorized response still belongs to the earlier observation. Release
    // only at the actual solver frontier, then perform the domain transition.
    fn service_action<'a>(
        &self,
        observation: &PlayerObservation,
        window: &ServiceWindow,
        proposal: &'a Proposal,
        at: u64,
    ) -> Result<&'a Action, String> {
        use pitgun_runtime::decision::{Binding, DecisionError, DecisionWindow, Resolution};

        let mut gate = DecisionWindow::host(
            observation.digest()?,
            window.opened_at_us,
            window.deadline_at_us,
            window.service_at_us,
        )
        .map_err(|e| e.to_string())?;
        let binding = Binding::Host(proposal.observation_digest);
        match &proposal.source {
            ProposalSource::Fallback { reason } => gate.fallback(binding, at, reason.clone()),
            _ => gate.propose(binding, at, &proposal.action, |action| match action {
                Action::KeepPlan => true,
                Action::PitNextLap { tire_id } => {
                    observation.can_pit_next_lap && observation.allowed_tire_ids.contains(tire_id)
                }
                Action::AdvanceNextStop { .. } => {
                    observation.can_pit_next_lap && self.config.advance_next_stop.is_some()
                }
            }),
        }
        .map_err(|e| match e {
            DecisionError::WrongBinding => "proposal does not bind the open observation".into(),
            DecisionError::OutsideWindow => "proposal is outside its logical service window".into(),
            DecisionError::InvalidAction => "action is not delegated at this boundary".into(),
            _ => e.to_string(),
        })?;

        let lap = self
            .session
            .competitors
            .iter()
            .find(|p| p.is_player)
            .and_then(|p| p.latest_lap.as_ref())
            .filter(|lap| lap.lap_index == window.service_lap)
            .ok_or("service frontier mismatch")?;
        match gate
            .take_effect(crate::physical_time_us(lap.cumulative_time_s))
            .map_err(|e| e.to_string())?
        {
            Resolution::Proposed { action, .. } => Ok(action),
            Resolution::Fallback { .. } => Ok(&Action::KeepPlan),
        }
    }

    fn validate_and_apply(&mut self, proposal: &Proposal) -> Result<AppliedDecision, String> {
        if proposal.idempotency_key.trim().is_empty() || proposal.idempotency_key.len() > 128 {
            return Err("idempotency key must contain 1..128 bytes".to_string());
        }
        if let Some(accepted) = self.accepted.get(&proposal.idempotency_key) {
            if accepted.proposal != *proposal {
                return Err("idempotency key conflict".to_string());
            }
            self.journal.push(JournalEntry::Duplicate {
                idempotency_key: proposal.idempotency_key.clone(),
            });
            return Ok(accepted.clone());
        }
        let observation = self
            .pending
            .as_ref()
            .ok_or_else(|| "no open decision boundary".to_string())?;
        if proposal.run_digest != self.run_digest
            || proposal.decision_sequence != observation.decision_sequence
            || proposal.completed_laps != observation.completed_laps
        {
            return Err("proposal does not bind the open observation".to_string());
        }
        if matches!(proposal.source, ProposalSource::Fallback { .. })
            && proposal.action != Action::KeepPlan
        {
            return Err("the prototype fallback may only keep the plan".to_string());
        }
        let action = match (&observation.window, proposal.decision_at_us) {
            (Some(window), Some(at)) => self.service_action(observation, window, proposal, at)?,
            // Historical fixed-lap journals carry no decision clock.
            (None, None) if proposal.observation_digest == observation.digest()? => {
                &proposal.action
            }
            (None, None) => return Err("proposal does not bind the open observation".into()),
            _ => return Err("proposal decision clock does not match the window mode".into()),
        };
        let pit_after_lap = match action {
            Action::KeepPlan => {
                if observation.window.is_some() {
                    self.session
                        .competitors
                        .iter_mut()
                        .find(|c| c.is_player)
                        .unwrap()
                        .solver
                        .resolve_service_boundary(None)?;
                }
                None
            }
            Action::AdvanceNextStop { planned_pit_lap } => {
                let lap = observation
                    .window
                    .as_ref()
                    .ok_or("expected service window")?
                    .service_lap;
                let target = *planned_pit_lap;
                if observation.remaining_planned_pit_laps.first() != Some(&target)
                    || target <= lap
                    || target >= self.session.laps
                {
                    return Err("expected the next planned stop after the service lap".into());
                }
                let player = self
                    .session
                    .competitors
                    .iter_mut()
                    .find(|c| c.is_player)
                    .ok_or("missing player")?;
                let plan = &mut player.stint_plan;
                let index = plan
                    .pit_laps
                    .iter()
                    .position(|n| *n == target)
                    .ok_or("missing planned stop")?;
                let stop = player
                    .request
                    .pit_plan
                    .stops
                    .get_mut(index)
                    .filter(|s| s.lap == target)
                    .ok_or("inconsistent planned stop")?;
                let tire_id = plan.tire_by_lap[usize::from(target)].clone();
                if !self.tires.contains_key(&tire_id) {
                    return Err("planned tire is not delegated".into());
                }
                // All checks precede the commit. The service lap itself still
                // uses the old tire. The next set starts on lap + 1.
                let applied = player.solver.advance_planned_service(target)?;
                stop.lap = applied;
                plan.pit_laps[index] = applied;
                plan.tire_by_lap[usize::from(applied)..usize::from(target)].fill(tire_id);
                self.session.player_pit_laps = plan.pit_laps.clone();
                Some(applied)
            }
            Action::PitNextLap { tire_id } => {
                if !observation.can_pit_next_lap {
                    return Err("pit is unavailable at this boundary".to_string());
                }
                let tire = self
                    .tires
                    .get(tire_id)
                    .ok_or_else(|| "tire is not delegated".to_string())?
                    .clone();
                let player = self
                    .session
                    .competitors
                    .iter_mut()
                    .find(|c| c.is_player)
                    .ok_or_else(|| "missing player".to_string())?;
                let pit_lap = if observation.window.is_some() {
                    player.solver.resolve_service_boundary(Some(tire.clone()))?
                } else {
                    player.solver.request_next_lap_pit(tire.clone())?
                };
                // Keep metadata and final lap-time service accounting aligned
                // with the actual Solver transition, including replaced stints.
                player
                    .stint_plan
                    .pit_laps
                    .retain(|lap| *lap <= observation.completed_laps);
                player.stint_plan.pit_laps.push(pit_lap);
                for assignment in &mut player.stint_plan.tire_by_lap[pit_lap as usize..] {
                    *assignment = tire_id.clone();
                }
                player
                    .request
                    .pit_plan
                    .stops
                    .retain(|stop| stop.lap <= observation.completed_laps);
                player
                    .request
                    .pit_plan
                    .stops
                    .push(PitStop { lap: pit_lap, tire });
                self.session.player_pit_laps = player.stint_plan.pit_laps.clone();
                Some(pit_lap)
            }
        };
        let applied = AppliedDecision {
            proposal: proposal.clone(),
            pit_after_lap,
        };
        self.accepted
            .insert(proposal.idempotency_key.clone(), applied.clone());
        self.journal.push(JournalEntry::Applied(applied.clone()));
        self.service_resolved = observation.window.is_some();
        self.pending = None;
        self.next_decision += 1;
        Ok(applied)
    }
}

/// Small deterministic reference controller exercising the same proposal path.
/// It is not an optimal racing strategy. All other windows keep the current plan.
pub fn reference_proposal(
    observation: &PlayerObservation,
    pit_after_completed_laps: u16,
    tire_id: &str,
) -> Result<Proposal, String> {
    let action = if observation.completed_laps == pit_after_completed_laps {
        Action::PitNextLap {
            tire_id: tire_id.to_string(),
        }
    } else {
        Action::KeepPlan
    };
    Proposal::for_observation(
        observation,
        format!("reference-{}", observation.decision_sequence),
        ProposalSource::ReferenceController,
        action,
    )
}

/// Offline reconstruction from applied decisions only. It regenerates each
/// observation and validates the recorded binding; no controller is called.
pub fn replay(
    request: RunRaceRequest,
    snapshot: &RacingCatalogSnapshot,
    timeline: RacingDriverInstructionTimelineV1,
    config: LocalControlConfig,
    applied: &[AppliedDecision],
) -> Result<RaceOutput, String> {
    let session = LocalControlledRacingSession::start(request, snapshot, timeline, config)?;
    replay_history(
        session,
        applied.iter().map(|d| (d.proposal.observation_digest, d)),
    )
}

/// Signed and local histories must cover exactly the regenerated windows.
/// A valid live retry is never a second entry in an applied history.
pub(crate) fn replay_history<'a>(
    session: LocalControlledRacingSession,
    history: impl IntoIterator<Item = (Digest, &'a AppliedDecision)>,
) -> Result<RaceOutput, String> {
    replay_history_with_energy(session, history, &[])
}

pub(crate) fn replay_history_with_energy<'a>(
    mut session: LocalControlledRacingSession,
    history: impl IntoIterator<Item = (Digest, &'a AppliedDecision)>,
    energy_orders: &[energy::EnergyOrder],
) -> Result<RaceOutput, String> {
    let mut orders = energy_orders.iter().peekable();
    let mut decisions = history.into_iter();
    loop {
        match session.advance()? {
            ControlStep::AwaitingDecision(observation) => {
                let (digest, recorded) = decisions.next().ok_or("missing replay decision")?;
                let proposal = &recorded.proposal;
                // The live path checks the full regenerated digest. Bind the
                // signed outer record to the same value without hashing twice.
                if digest != proposal.observation_digest
                    || proposal.decision_sequence != observation.decision_sequence
                {
                    return Err("replay decision does not match the open window".into());
                }
                if session.propose(proposal.clone())? != *recorded {
                    return Err("replay application differs from recorded receipt".into());
                }
            }
            ControlStep::Batch(batch) => {
                if let Some(order) = orders.peek()
                    && session.energy_gate() == Some(order.gate)
                {
                    session.apply_energy(**order)?;
                    orders.next();
                }
                for record in batch.into_records() {
                    if let IncrementalExecutionStreamEventV1::Complete(output) = record.into_event()
                    {
                        if orders.next().is_some() {
                            return Err("energy order outside replay".into());
                        }
                        if decisions.next().is_some() {
                            return Err("extra replay decision".into());
                        }
                        return Ok(output);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod context_tests;
