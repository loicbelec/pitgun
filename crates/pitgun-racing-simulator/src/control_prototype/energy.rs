//! One local energy order per committed player lap. No pit proposal is
//! synthesized, and doing nothing requires neither a receipt nor a model call.
use super::LocalControlledRacingSession;
use pitgun_contract::Digest;
use pitgun_racing_solver::hybrid_energy::HybridTacticV4;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct EnergyGate {
    pub run_digest: Digest,
    pub lap: u16,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Balanced,
    Harvest,
    Attack,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct EnergyOrder {
    pub gate: EnergyGate,
    pub mode: Mode,
}

impl LocalControlledRacingSession {
    pub(crate) fn energy_prefix(&self) -> bool {
        self.session.service_pending
            && self
                .session
                .competitors
                .iter()
                .any(|c| c.is_player && c.solver.has_live_energy())
    }

    pub(crate) fn energy_gate(&self) -> Option<EnergyGate> {
        if !self.session.service_player
            || self.session.service_pending
            || self.pending.is_some()
            || !self.session.pending_progress.is_empty()
        {
            return None;
        }
        let player = self.session.competitors.iter().find(|c| c.is_player)?;
        Some(EnergyGate {
            run_digest: self.run_digest,
            lap: player.solver.next_energy_lap()?,
        })
    }

    pub(crate) fn apply_energy(&mut self, order: EnergyOrder) -> Result<(), String> {
        if self.energy_gate() != Some(order.gate) {
            return Err("energy order outside its lap or execution".into());
        }
        let player = self
            .session
            .competitors
            .iter()
            .find(|c| c.is_player)
            .ok_or("missing player")?;
        let tactic = match order.mode {
            Mode::Balanced => None,
            Mode::Attack => Some(HybridTacticV4::Attack),
            Mode::Harvest => Some(HybridTacticV4::Harvest),
        };
        player.solver.set_energy_lap(order.gate.lap, tactic)
    }
}
