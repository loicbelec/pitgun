//! Experimental Racing adapter. The host delivers one committed fact per lap,
//! in order, for a single run. No new telemetry or observation wire format.
use pitgun_core::OnlineStats;
use pitgun_racing_simulator::control_prototype::{ControllerLapFact, ControllerStatePhase};
use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Lap {
    pub number: u16,
    pub end_us: u64,
    pub time_ms: Option<u64>,
    pub serviced: bool,
}

impl From<&ControllerLapFact> for Lap {
    fn from(row: &ControllerLapFact) -> Self {
        Self {
            number: row.lap,
            end_us: row.end_at_us,
            time_ms: Some(row.lap_time_ms),
            serviced: row.state_phase == ControllerStatePhase::AfterLapAndService,
        }
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    through: u16,
    end_us: u64,
    last_service: u16,
    race: OnlineStats,
    stint: OnlineStats,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Summary {
    pub first: u16,
    pub through: u16,
    pub included: u64,
    pub mean_ms: Option<f64>,
}

impl Summary {
    fn from_stats(first: u16, through: u16, stats: &OnlineStats) -> Self {
        Self {
            first,
            through,
            included: stats.count(),
            mean_ms: stats.mean(),
        }
    }
}

impl Pace {
    pub fn race(&self) -> Option<Summary> {
        (self.through > 0).then(|| Summary::from_stats(1, self.through, &self.race))
    }

    pub fn open_stint(&self) -> Option<Summary> {
        (self.through > self.last_service)
            .then(|| Summary::from_stats(self.last_service + 1, self.through, &self.stint))
    }

    /// A missed lap can hide a tyre change. Require prefix recovery rather
    /// than inferring continuity. A missing time with a known phase is legal.
    pub fn push(&mut self, lap: Lap, revealed_us: u64) -> Result<Option<Summary>, &'static str> {
        if self.through.checked_add(1) != Some(lap.number) || lap.number > 256 {
            return Err("expected next lap");
        }
        if lap.end_us <= self.end_us || lap.end_us > revealed_us {
            return Err("invalid or unrevealed end time");
        }
        // Illustrative pace eligibility only. Exclude launch, service and
        // first lap after service, including same-compound replacements.
        if !lap.serviced
            && lap.number > self.last_service + 1
            && let Some(time) = lap.time_ms
        {
            self.race.push(time as f64);
            self.stint.push(time as f64);
        }
        self.through = lap.number;
        self.end_us = lap.end_us;
        if !lap.serviced {
            return Ok(None);
        }
        let closed = self.open_stint();
        self.stint = OnlineStats::default();
        self.last_service = lap.number;
        Ok(closed)
    }
}
