//! Read-only strategy projection. Only the pending, frozen observation, the
//! player's own committed stops and the configured loss are visible here.
//! The proposed action still goes through the original receipt/window checks.
use super::*;
use pitgun_contract::{ArtifactIdentity, ExecutionId, SimulationObservationV1};
use std::sync::OnceLock;

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrategyBrief {
    completed_laps: u16,
    total_laps: u16,
    reasons: Vec<ConsultationReason>,
    current_set: CurrentSet,
    comparable_laps: Vec<Sample>,
    trend: Option<Trend>,
    rival_stops: Vec<HistoricalStop>,
    configured_loss_per_stop_ms: u64,
    remaining_plan: Vec<DeclaredRemainingStint>,
    pub options: Vec<StrategyOption>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CurrentSet {
    tire_id: String,
    laps_completed: u16,
    wear_bp: u16,
    surface_c: i32,
    carcass_c: Option<i32>,
    engine_c: i32,
    fuel_g: u64,
    last_lap_ms: u64,
    last_lap_tire_id: String,
    last_lap_phase: ControllerStatePhase,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    lap: u16,
    time_ms: u64,
    wear_bp: u16,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Trend {
    from_lap: u16,
    through_lap: u16,
    last_minus_first_ms: i64,
    mean_wear_increase_bp_per_lap: u16,
    every_lap_slower: bool,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HistoricalStop {
    lap: u16,
    abs_pre_stop_crossing_gap_ms: u64,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrategyOption {
    pub action: Action,
    remaining_stops: Vec<u16>,
    more_laps_on_current_set: u16,
    next_set: Option<NextSet>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct NextSet {
    tire_id: String,
    laps: u16,
}

pub mod provider;

fn samples(rows: &[ControllerLapFact], last_stop: u16) -> Vec<Sample> {
    // Skip start, service and first lap on a fresh set. Also stop on an
    // inconsistent transition rather than splicing two histories together.
    let mut samples = Vec::new();
    for row in rows {
        let wear_bp = (row.tire_wear_fraction * 10_000.).round() as u16;
        if row.lap <= last_stop.saturating_add(1)
            || row.state_phase != ControllerStatePhase::AfterLap
        {
            samples.clear();
            continue;
        }
        if samples
            .last()
            .is_some_and(|s: &Sample| s.wear_bp > wear_bp || s.lap + 1 != row.lap)
        {
            samples.clear();
        }
        samples.push(Sample {
            lap: row.lap,
            time_ms: row.lap_time_ms,
            wear_bp,
        });
    }
    samples
}

fn trend(samples: &[Sample]) -> Option<Trend> {
    if samples.len() < 3 {
        return None;
    }
    let first = samples.first()?;
    let last = samples.last()?;
    let intervals = last.lap - first.lap;
    Some(Trend {
        from_lap: first.lap,
        through_lap: last.lap,
        last_minus_first_ms: last.time_ms as i64 - first.time_ms as i64,
        mean_wear_increase_bp_per_lap: (last.wear_bp - first.wear_bp + intervals / 2) / intervals,
        every_lap_slower: samples.windows(2).all(|p| p[1].time_ms > p[0].time_ms),
    })
}

fn options(
    o: &PlayerObservation,
    plan: &[DeclaredRemainingStint],
    advance: bool,
) -> Vec<StrategyOption> {
    menu(
        o.completed_laps,
        o.total_laps,
        &o.remaining_planned_pit_laps,
        plan,
        advance,
        if o.can_pit_next_lap {
            &o.allowed_tire_ids
        } else {
            &[]
        },
    )
}

fn menu(
    completed: u16,
    total: u16,
    stops: &[u16],
    plan: &[DeclaredRemainingStint],
    advance: bool,
    tires: &[String],
) -> Vec<StrategyOption> {
    let service = completed + 1;
    let choice = |action, stops: Vec<u16>, tire: Option<&String>| {
        let end = stops.first().copied().unwrap_or(total);
        StrategyOption {
            action,
            more_laps_on_current_set: end - completed,
            next_set: tire.map(|id| NextSet {
                tire_id: id.clone(),
                laps: stops.get(1).copied().unwrap_or(total) - end,
            }),
            remaining_stops: stops,
        }
    };
    let mut out = vec![choice(
        Action::KeepPlan,
        stops.to_vec(),
        plan.get(1).map(|s| &s.tire_id),
    )];
    if tires.is_empty() {
        return out;
    }
    if advance
        && let (Some(&target), Some(next)) = (stops.first(), plan.get(1))
        && target > service
        && tires.contains(&next.tire_id)
    {
        let mut moved = stops.to_vec();
        moved[0] = service;
        out.push(choice(
            Action::AdvanceNextStop {
                planned_pit_lap: target,
            },
            moved,
            Some(&next.tire_id),
        ));
    }
    for id in tires {
        out.push(choice(
            Action::PitNextLap {
                tire_id: id.clone(),
            },
            vec![service],
            Some(id),
        ));
    }
    out
}

pub fn strategy_brief_identity() -> ArtifactIdentity {
    static SCHEMA: OnceLock<ArtifactIdentity> = OnceLock::new();
    SCHEMA
        .get_or_init(|| {
            let value: serde_json::Value = serde_json::from_str(include_str!(
                "../../../../schemas/racing-strategy-brief/v1.json"
            ))
            .expect("checked-in strategy schema");
            ArtifactIdentity {
                id: "racing-strategy-brief".parse().unwrap(),
                version: "1.0.0".parse().unwrap(),
                digest: canonical_json_digest(&value).unwrap(),
            }
        })
        .clone()
}

impl LocalControlledRacingSession {
    /// Only installed after service authorization validation, before lap one.
    /// Does not extend the service menu, event policy, or evidence schema.
    pub(crate) fn enable_service_advice(&mut self) {
        self.advisory_history = Some(ControllerContextPolicy {
            schema_version: ControllerContextPolicyVersion::V1,
            history_laps: 5,
        });
    }

    pub(crate) fn local_strategy_window(
        &self,
    ) -> Result<Option<SimulationObservationV1<StrategyBrief>>, String> {
        self.pending_strategy_observation(
            self.config
                .execution_id
                .parse()
                .map_err(|_| "Expected a local execution UUID")?,
        )
    }

    /// Local pilot only. No implicit model request, clock advance or new grant.
    pub fn pending_strategy_observation(
        &self,
        execution_id: ExecutionId,
    ) -> Result<Option<SimulationObservationV1<StrategyBrief>>, String> {
        let Some(o) = &self.pending else {
            return Ok(None);
        };
        let source = if let Some(policy) = &self.advisory_history {
            let mut view = self
                .context_for_policy(policy)?
                .ok_or("Missing completed service lap")?;
            if o.planned_review.is_some() {
                view.review_reasons
                    .push(ConsultationReason::PlannedStopReview);
            }
            if o.trigger.is_some() {
                view.review_reasons
                    .push(ConsultationReason::RivalStopEpisode);
            }
            if view.review_reasons.is_empty() || self.config.advance_next_stop.is_some() {
                return Err("Unsupported signed strategy window".into());
            }
            o.observation_with_context(execution_id, &view)?
        } else {
            o.simulation_observation(execution_id)?
        };
        let context = source.payload();
        let plan = &o
            .strategy
            .as_ref()
            .ok_or("strategy detail required")?
            .remaining_stints;
        let m = &context.measurement;
        let last_stop = self.context_history.last_service_lap;
        let comparable_laps = samples(&context.recent_laps, last_stop);
        let rival_stops: Vec<_> = o
            .trigger
            .iter()
            .flat_map(|e| &e.evidence)
            .map(|e| HistoricalStop {
                lap: e.lap,
                abs_pre_stop_crossing_gap_ms: e.pre_stop_gap_us / 1000,
            })
            .collect();
        if rival_stops.len() > 15 || o.allowed_tire_ids.len() > 16 || o.total_laps > 256 {
            return Err("strategy brief exceeds local limits".into());
        }
        let brief = StrategyBrief {
            completed_laps: m.lap,
            total_laps: o.total_laps,
            reasons: context.review_reasons.clone(),
            current_set: CurrentSet {
                tire_id: m.state_tire_id.clone(),
                laps_completed: m.lap - last_stop,
                wear_bp: (m.tire_wear_fraction * 10_000.).round() as u16,
                surface_c: m.tire_surface_temperature_c.round() as i32,
                carcass_c: m.tire_carcass_temperature_c.map(|c| c.round() as i32),
                engine_c: m.engine_temperature_c.round() as i32,
                fuel_g: (m.fuel_mass_kg * 1000.).round() as u64,
                last_lap_ms: m.lap_time_ms,
                last_lap_tire_id: m.completed_lap_tire_id.clone(),
                last_lap_phase: m.state_phase,
            },
            trend: trend(&comparable_laps),
            comparable_laps,
            rival_stops,
            configured_loss_per_stop_ms: self.session.pit_loss_ms,
            remaining_plan: plan.clone(),
            options: options(o, plan, self.config.advance_next_stop.is_some()),
        };
        if serde_json::to_vec(&brief).map_err(|e| e.to_string())?.len() > 8192 {
            return Err("strategy brief exceeds 8192 bytes".into());
        }
        let mut metadata = source.metadata().clone();
        metadata.stream_id = "racing.player.strategy".parse().unwrap();
        metadata.payload_schema = strategy_brief_identity();
        metadata
            .source_records
            .push(source.digest().map_err(|e| e.to_string())?);
        SimulationObservationV1::new(metadata, brief)
            .map(Some)
            .map_err(|e| e.to_string())
    }
}
