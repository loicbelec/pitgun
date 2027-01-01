//! Optional local, final-only player evidence. Never added to the control
//! journal, accepted race output or provider request. See docs/RACE_REPORT.md.
use super::{JournalEntry, LocalControlledRacingSession, ProposalSource};
use crate::{
    IncrementalExecutionStreamEventV1 as Event, IncrementalRacingSession,
    RacingSessionProgressV1 as Progress, RacingSessionStreamBatchV1,
};
use pitgun_core::{LocatedValue, Reading, WindowStats};
use pitgun_racing_solver::ResolvedSimulationLapV3;
use serde::Serialize;

const MAX_STINTS: usize = 8;
const MAX_CHANGES: usize = 8;
pub const MAX_REPORT_BYTES: usize = 12 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LapValue {
    pub lap: u16,
    pub value: u64,
}
fn located(sample: LocatedValue) -> LapValue {
    LapValue {
        lap: sample.index as u16,
        value: sample.value.round() as u64,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pace {
    pub comparable_laps: u16,
    pub excluded_laps: u16,
    pub mean_ms: Option<u64>,
    pub best_ms: Option<LapValue>,
    pub slowest_ms: Option<LapValue>,
    pub first_ms: Option<LapValue>,
    pub last_ms: Option<LapValue>,
}
impl From<&WindowStats> for Pace {
    fn from(w: &WindowStats) -> Self {
        Self {
            comparable_laps: w.stats().count() as u16,
            excluded_laps: w.excluded() as u16,
            mean_ms: w.stats().mean().map(|n| n.round() as u64),
            best_ms: w.minimum().map(located),
            slowest_ms: w.maximum().map(located),
            first_ms: w.first().map(located),
            last_ms: w.last().map(located),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stint {
    pub from_lap: u16,
    pub through_lap: u16,
    pub compound: String,
    pub pace: Pace,
    pub opening_lap_ms: u64,
    pub in_lap_ms: Option<u64>,
    pub service_ms: Option<u64>,
    pub first_end_wear_bp: u16,
    pub last_end_wear_bp: u16,
    pub first_end_surface_c: i32,
    pub last_end_surface_c: i32,
    pub position_before_service: Option<u32>,
    pub end_position: u32,
    pub fuel_after_g: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StopChange {
    pub observed_after_lap: u16,
    pub service_lap: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct Decisions {
    pub applied: u16,
    pub fallbacks: u16,
    pub changed_stops: u16,
    pub first_changes: Vec<StopChange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finish {
    pub position: u32,
    pub gap_to_leader_ms: u64,
    pub total_time_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RaceReport {
    pub schema_version: &'static str,
    pub run_digest: pitgun_contract::Digest,
    pub laps: u16,
    pub observed_through_us: u64,
    pub pace: Pace,
    pub first_position: u32,
    pub best_position: LapValue,
    pub worst_position: LapValue,
    pub finish: Finish,
    pub peak_engine_c: i32,
    pub peak_engine_lap: u16,
    pub minimum_available_power_bp: Option<LapValue>,
    pub laps_with_derating: u16,
    pub missing_power_laps: u16,
    pub start_fuel_g: u64,
    pub stops: u16,
    pub total_service_ms: u64,
    pub omitted_stints: u16,
    pub stints: Vec<Stint>,
    pub decisions: Decisions,
}

// The split service path drops the driving arrays at the next boundary.
// Keep only scalars until the solver commits the stop or continuation.
#[derive(Clone, Copy)]
struct Crossing {
    lap: u16,
    wear_bp: u16,
    surface_c: i32,
    peak_engine_c: f64,
    min_factor: Option<f64>,
    pre_service_position: Option<u32>,
}
impl Crossing {
    fn read(lap: &ResolvedSimulationLapV3) -> Result<Self, &'static str> {
        let s = &lap.solution;
        let wear = *s.tire_wear.last().ok_or("missing tyre wear")?;
        let surface = *s.tire_temp.last().ok_or("missing tyre temperature")?;
        if !(0.0..=1.0).contains(&wear)
            || !surface.is_finite()
            || s.temp.is_empty()
            || s.temp.iter().any(|v| !v.is_finite())
        {
            return Err("invalid driving measurements");
        }
        let factors = &s.engine_derating_factor;
        // Final node repeats the last segment. Missing arrays are unavailable.
        let min_factor = if factors.len() == s.t.len()
            && factors.len() >= 2
            && factors.iter().all(|v| (0.0..=1.0).contains(v))
        {
            factors[..factors.len() - 1]
                .iter()
                .copied()
                .reduce(f64::min)
        } else {
            None
        };
        Ok(Self {
            lap: lap.lap_index,
            wear_bp: (wear * 10_000.).round() as u16,
            surface_c: surface.round() as i32,
            peak_engine_c: s.temp.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            min_factor,
            pre_service_position: None,
        })
    }
}

struct OpenStint {
    first: Crossing,
    opening_lap_ms: u64,
    pace: WindowStats,
}

pub(super) struct Collector {
    error: Option<&'static str>,
    pending: Option<Crossing>,
    pace: WindowStats,
    positions: WindowStats,
    engine: WindowStats,
    power: WindowStats,
    derated: u16,
    last_end_us: u64,
    open: Option<OpenStint>,
    stints: Vec<Stint>,
    stops: u16,
    service_ms: u64,
    finish: Option<Finish>,
}

impl Collector {
    fn new() -> Self {
        Self {
            error: None,
            pending: None,
            pace: WindowStats::new(1),
            positions: WindowStats::new(1),
            engine: WindowStats::new(1),
            power: WindowStats::new(1),
            derated: 0,
            last_end_us: 0,
            open: None,
            stints: vec![],
            stops: 0,
            service_ms: 0,
            finish: None,
        }
    }

    pub(super) fn observe(
        &mut self,
        session: &IncrementalRacingSession,
        batch: &RacingSessionStreamBatchV1,
    ) {
        // A broken analysis must never interrupt physics or return a partial report.
        if self.error.is_none() {
            self.error = self.ingest(session, batch).err();
        }
    }

    fn ingest(
        &mut self,
        session: &IncrementalRacingSession,
        batch: &RacingSessionStreamBatchV1,
    ) -> Result<(), &'static str> {
        let player = session
            .competitors
            .iter()
            .find(|p| p.is_player)
            .ok_or("missing player")?;
        let lap = player.latest_lap.as_ref().ok_or("missing lap")?;
        let mut position = None;
        for record in batch.records() {
            match record.event() {
                Event::Complete(output) => {
                    let standing = output
                        .standings
                        .iter()
                        .find(|s| s.competitor_id == player.competitor_id)
                        .ok_or("missing final standing")?;
                    if self.pace.bounds() != Some((1, u64::from(session.laps)))
                        || self.pending.is_some()
                        || self.open.is_some()
                        || standing.laps_completed != session.laps
                    {
                        return Err("incomplete race coverage");
                    }
                    self.finish = Some(Finish {
                        position: standing.position,
                        gap_to_leader_ms: standing.gap_to_leader_ms,
                        total_time_ms: standing.total_time_ms,
                    });
                    return Ok(());
                }
                Event::Progress(Progress::Grid {
                    lap: index,
                    competitors,
                }) if *index == lap.lap_index => {
                    position = competitors
                        .iter()
                        .find(|p| p.competitor_id == player.competitor_id)
                        .map(|p| p.position);
                }
                _ => {}
            }
        }
        if session.service_pending {
            if self.pending.is_some() {
                return Err("duplicate driving prefix");
            }
            let mut prefix = Crossing::read(lap)?;
            prefix.pre_service_position = position;
            self.pending = Some(prefix);
            return Ok(());
        }
        let crossing = match self.pending.take() {
            Some(prefix) if prefix.lap == lap.lap_index => prefix,
            Some(_) => return Err("unmatched service prefix"),
            None => Crossing::read(lap)?,
        };
        let index = u64::from(lap.lap_index);
        let end = crate::physical_time_us(lap.cumulative_time_s);
        if index == 0 || index > u64::from(session.laps) || end <= self.last_end_us {
            return Err("invalid lap boundary");
        }
        if index != self.pace.bounds().map_or(1, |(_, last)| last + 1) {
            return Err("invalid lap coverage");
        }
        let elapsed = end - self.last_end_us;
        let driving = crate::physical_time_us(lap.lap_time_s);
        let lap_ms = (lap.lap_time_s * 1000.).round() as u64;
        let service = lap.pit_stop_completed;
        if driving > elapsed + 1 || (!service && elapsed.abs_diff(driving) > 1) {
            return Err("inconsistent lap duration");
        }
        let open = self.open.get_or_insert_with(|| OpenStint {
            first: crossing,
            opening_lap_ms: lap_ms,
            pace: WindowStats::new(index),
        });
        let pace = if index == u64::from(open.first.lap) || service {
            Reading::Excluded
        } else {
            Reading::Value(lap_ms as f64)
        };
        let position = position.ok_or("missing committed grid")?;
        for (window, value) in [
            (&mut self.pace, pace),
            (&mut open.pace, pace),
            (&mut self.positions, Reading::Value(f64::from(position))),
            (&mut self.engine, Reading::Value(crossing.peak_engine_c)),
            (
                &mut self.power,
                crossing.min_factor.map_or(Reading::Missing, Reading::Value),
            ),
        ] {
            window
                .push(index, value)
                .map_err(|_| "invalid lap coverage")?;
        }
        self.derated += u16::from(crossing.min_factor.is_some_and(|v| v < 1.));
        self.last_end_us = end;
        if service || lap.lap_index == session.laps {
            let compound = player
                .stint_plan
                .tire_by_lap
                .get(index as usize - 1)
                .filter(|v| v.len() <= 32)
                .ok_or("missing or oversized compound")?;
            let service_ms = service.then(|| (elapsed.saturating_sub(driving) + 500) / 1000);
            self.service_ms += service_ms.unwrap_or_default();
            self.stops += u16::from(service);
            let summary = Stint {
                from_lap: open.first.lap,
                through_lap: lap.lap_index,
                compound: compound.clone(),
                pace: (&open.pace).into(),
                opening_lap_ms: open.opening_lap_ms,
                in_lap_ms: service.then_some(lap_ms),
                service_ms,
                first_end_wear_bp: open.first.wear_bp,
                last_end_wear_bp: crossing.wear_bp,
                first_end_surface_c: open.first.surface_c,
                last_end_surface_c: crossing.surface_c,
                position_before_service: if service {
                    crossing.pre_service_position
                } else {
                    None
                },
                end_position: position,
                fuel_after_g: (lap.state_after_lap.fuel_mass * 1000.).round() as u64,
            };
            if self.stints.len() == MAX_STINTS {
                self.stints.pop();
            }
            self.stints.push(summary);
            self.open = None;
        }
        Ok(())
    }
}

impl LocalControlledRacingSession {
    /// Opt in before the first batch. Computation and disclosures stay independent.
    pub fn enable_race_report(&mut self) -> Result<(), &'static str> {
        if self.session.completed
            || self
                .session
                .competitors
                .iter()
                .any(|c| c.latest_lap.is_some())
        {
            return Err("enable analysis before the first batch");
        }
        self.report
            .get_or_insert_with(|| Box::new(Collector::new()));
        Ok(())
    }

    /// Read after the host reveals the finish. The host owns the playback
    /// horizon. A partially revealed race cannot expose an early aggregate.
    pub fn final_race_report(
        &self,
        revealed_laps: u16,
    ) -> Result<Option<RaceReport>, &'static str> {
        let Some(c) = self.report.as_ref() else {
            return Ok(None);
        };
        if revealed_laps > self.session.laps {
            return Err("invalid reveal horizon");
        }
        if !self.session.completed || revealed_laps < self.session.laps {
            return Ok(None);
        }
        if let Some(error) = c.error {
            return Err(error);
        }
        let player = self
            .session
            .competitors
            .iter()
            .find(|p| p.is_player)
            .ok_or("missing player")?;
        let peak = c.engine.maximum().ok_or("missing engine evidence")?;
        let mut decisions = Decisions::default();
        for entry in &self.journal {
            if let JournalEntry::Applied(a) = entry {
                decisions.applied += 1;
                decisions.fallbacks +=
                    u16::from(matches!(a.proposal.source, ProposalSource::Fallback { .. }));
                if let Some(service_lap) = a.pit_after_lap {
                    decisions.changed_stops += 1;
                    if decisions.first_changes.len() < MAX_CHANGES {
                        decisions.first_changes.push(StopChange {
                            observed_after_lap: a.proposal.completed_laps,
                            service_lap,
                        });
                    }
                }
            }
        }
        Ok(Some(RaceReport {
            schema_version: "pitgun.racing-race-report/experimental-v1",
            run_digest: self.run_digest,
            laps: self.session.laps,
            observed_through_us: c.last_end_us,
            pace: (&c.pace).into(),
            first_position: c.positions.first().ok_or("missing first grid")?.value as u32,
            best_position: located(c.positions.minimum().ok_or("missing best position")?),
            worst_position: located(c.positions.maximum().ok_or("missing worst position")?),
            finish: c.finish.clone().ok_or("missing finish")?,
            peak_engine_c: peak.value.round() as i32,
            peak_engine_lap: peak.index as u16,
            minimum_available_power_bp: c.power.minimum().map(|p| {
                located(LocatedValue {
                    value: p.value * 10_000.,
                    ..p
                })
            }),
            laps_with_derating: c.derated,
            missing_power_laps: c.power.missing() as u16,
            start_fuel_g: (player.request.state.fuel_mass * 1000.).round() as u64,
            stops: c.stops,
            total_service_ms: c.service_ms,
            omitted_stints: c.stops + 1 - c.stints.len() as u16,
            stints: c.stints.clone(),
            decisions,
        }))
    }
}

impl RaceReport {
    pub fn to_bounded_json(&self) -> Result<String, &'static str> {
        let json = serde_json::to_string(self).map_err(|_| "invalid race report")?;
        if json.len() > MAX_REPORT_BYTES {
            return Err("report exceeds evidence budget");
        }
        Ok(json)
    }
}

#[cfg(test)]
mod tests;
