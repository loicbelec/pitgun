//! Read-only strategy projection. Only the pending, frozen observation, the
//! player's own committed stops and the configured loss are visible here.
//! The proposed action still goes through the original receipt/window checks.
use super::*;
use pitgun_contract::{ArtifactIdentity, ExecutionId, SimulationObservationV1};
use std::sync::OnceLock;

#[derive(Debug, Serialize)]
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

#[derive(Debug, Serialize)]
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

#[derive(Debug, Serialize)]
struct Sample {
    lap: u16,
    time_ms: u64,
    wear_bp: u16,
}

#[derive(Debug, Serialize)]
struct Trend {
    from_lap: u16,
    through_lap: u16,
    last_minus_first_ms: i64,
    mean_wear_increase_bp_per_lap: u16,
    every_lap_slower: bool,
}

#[derive(Debug, Serialize)]
struct HistoricalStop {
    lap: u16,
    abs_pre_stop_crossing_gap_ms: u64,
}

#[derive(Debug, Serialize)]
pub struct StrategyOption {
    pub action: Action,
    remaining_stops: Vec<u16>,
    more_laps_on_current_set: u16,
    next_set: Option<NextSet>,
}

#[derive(Debug, Serialize)]
struct NextSet {
    tire_id: String,
    laps: u16,
}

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
    let stops = &o.remaining_planned_pit_laps;
    let service = o.completed_laps + 1;
    let choice = |action, stops: Vec<u16>, tire: Option<&String>| {
        let end = stops.first().copied().unwrap_or(o.total_laps);
        StrategyOption {
            action,
            more_laps_on_current_set: end - o.completed_laps,
            next_set: tire.map(|id| NextSet {
                tire_id: id.clone(),
                laps: stops.get(1).copied().unwrap_or(o.total_laps) - end,
            }),
            remaining_stops: stops,
        }
    };
    let mut out = vec![choice(
        Action::KeepPlan,
        stops.clone(),
        plan.get(1).map(|s| &s.tire_id),
    )];
    if !o.can_pit_next_lap {
        return out;
    }
    if advance
        && let (Some(&target), Some(next)) = (stops.first(), plan.get(1))
        && target > service
        && o.allowed_tire_ids.contains(&next.tire_id)
    {
        let mut moved = stops.clone();
        moved[0] = service;
        out.push(choice(
            Action::AdvanceNextStop {
                planned_pit_lap: target,
            },
            moved,
            Some(&next.tire_id),
        ));
    }
    for id in &o.allowed_tire_ids {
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

fn identity() -> ArtifactIdentity {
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
    /// Local pilot only. No implicit model request, clock advance or new grant.
    pub fn pending_strategy_observation(
        &self,
        execution_id: ExecutionId,
    ) -> Result<Option<SimulationObservationV1<StrategyBrief>>, String> {
        let Some(o) = &self.pending else {
            return Ok(None);
        };
        let source = o.simulation_observation(execution_id)?;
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
        metadata.payload_schema = identity();
        metadata
            .source_records
            .push(source.digest().map_err(|e| e.to_string())?);
        SimulationObservationV1::new(metadata, brief)
            .map(Some)
            .map_err(|e| e.to_string())
    }
}
