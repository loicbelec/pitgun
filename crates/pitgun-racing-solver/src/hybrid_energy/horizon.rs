//! Experimental demand allocation for Balanced. Distances come from the
//! current backwards speed envelope, never from a future simulated trajectory.
use super::{
    Dispatch, HybridEnergyControllerV1, HybridEnergyStateV1,
    control::{available_shaft_j, distance_to_braking_m, selective_ceiling_w},
};

/// Stop budgeting the straight where the approach to braking takes over.
const APPROACH_S: f64 = 2.5;

struct Straight {
    start: f64,
    end: f64,
    weight: f64,
}

/// Cursor over long acceleration opportunities. Each station is inspected
/// at most twice plus a search for the portion straddling the timing line.
/// Repeated cells on the next lap are only a geometric forecast.
pub(crate) struct Horizon<'a> {
    s: &'a [f64],
    speed: &'a [f64],
    cruise: f64,
    next: usize,
    stop: usize,
    current: Option<Straight>,
    tactic: Option<super::HybridTacticV4>,
    exit_priority: bool,
}

impl<'a> Horizon<'a> {
    pub fn new(s: &'a [f64], speed: &'a [f64], cruise: f64, another_lap: bool) -> Self {
        let n = s.len() - 1;
        let mut h = Self {
            s,
            speed,
            cruise,
            next: 0,
            stop: if another_lap { 2 * n } else { n },
            current: None,
            tactic: None,
            exit_priority: false,
        };
        let mut prefix = 0.;
        if h.open(0) {
            let mut k = n;
            while k > 0 && h.open(k - 1) {
                k -= 1;
            }
            if k == 0 {
                // There is no distinct end for a straight on this layout.
                h.next = h.stop;
                return h;
            }
            prefix = s[n] - s[k];
        }
        h.seek(prefix);
        h
    }

    pub fn with_tactic(mut self, tactic: Option<super::HybridTacticV4>) -> Self {
        self.tactic = tactic;
        self
    }

    pub fn with_exit_priority(mut self, enabled: bool) -> Self {
        self.exit_priority = enabled;
        self
    }

    fn open(&self, k: usize) -> bool {
        let n = self.s.len() - 1;
        self.speed[if k < n { k } else { k - n }] >= 0.8 * self.cruise
    }

    fn station(&self, k: usize) -> f64 {
        let n = self.s.len() - 1;
        if k <= n {
            self.s[k]
        } else {
            self.s[n] + (self.s[k - n] - self.s[0])
        }
    }

    fn seek(&mut self, mut prefix: f64) {
        self.current = None;
        while self.next < self.stop {
            while self.next < self.stop && !self.open(self.next) {
                self.next += 1;
            }
            let start = self.station(self.next) - prefix;
            prefix = 0.;
            while self.next < self.stop && self.open(self.next) {
                self.next += 1;
            }
            let end = self.station(self.next);
            // Blend in from 8 to 11 seconds to avoid an abrupt change
            // when grip moves a single station across the speed threshold.
            let weight = (((end - start) / self.cruise - 8.) / 3.).clamp(0., 1.);
            if weight > 0. {
                self.current = Some(Straight { start, end, weight });
                return;
            }
        }
    }

    pub fn at(
        &mut self,
        i: usize,
        speed: f64,
        base: &HybridEnergyControllerV1,
        stock: HybridEnergyStateV1,
    ) -> HybridEnergyControllerV1 {
        let x = self.s[i];
        if self.current.as_ref().is_some_and(|w| x >= w.end) {
            self.seek(0.);
        }
        let p = &base.parameters;
        // V5 spends as readily as Attack on corner exits, then tapers
        // between 70% and 95% of estimated ICE-only cruise. Harvest keeps
        // the same exit priority but protects its end-of-lap reserve.
        let exit = if self.exit_priority {
            1. + 0.30 * ((0.95 - speed / self.cruise) / 0.25).clamp(0., 1.)
        } else {
            1.
        };
        let (stock, original) = match self.tactic {
            None => (stock, selective_ceiling_w(p, stock) * exit),
            Some(super::HybridTacticV4::Attack)
                if matches!(base.dispatch, Dispatch::Selective { peak_attack: true }) =>
            {
                (stock, super::tactics::peak_attack_w(p, stock))
            }
            Some(order) => order.ceiling(
                p,
                stock,
                x - self.s[0],
                self.s[self.s.len() - 1] - self.s[0],
                speed / self.cruise,
                exit,
            ),
        };
        let mut limit = original;
        if let Some(window) = &self.current {
            let lead = (window.start - x) / self.cruise;
            let remaining = (window.end - x) / self.cruise;
            if lead <= APPROACH_S && remaining > APPROACH_S {
                // A linearly declining power profile of area E starts
                // at 2E/T. Recompute from the accepted stock each step.
                // Retain full V2 authority for the initial corner exit.
                let paced = 2. * available_shaft_j(p, stock) / (remaining - APPROACH_S);
                let high = ((speed / self.cruise - 0.55) / 0.15).clamp(0., 1.);
                limit -= window.weight * high * (original - paced).max(0.);
            }
        }
        // Avoid spending on speed that would immediately be scrubbed off.
        // Regeneration itself is booked only by a real braking step.
        if speed > 20.
            && let Some(metres) =
                distance_to_braking_m(speed, self.speed[i], self.speed[i + 1], self.s[i + 1] - x)
        {
            limit *= (metres / (speed * APPROACH_S)).min(1.);
        }
        HybridEnergyControllerV1 {
            parameters: *p,
            dispatch: Dispatch::Planned(limit.max(0.)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hybrid_energy::tests::selective_controller;

    fn cap(h: &mut Horizon<'_>, i: usize, speed: f64, stock: HybridEnergyStateV1) -> f64 {
        let controller = selective_controller();
        let candidate = h.at(i, speed, &controller, stock);
        assert_eq!(candidate.parameters, controller.parameters);
        let Dispatch::Planned(w) = candidate.dispatch else {
            panic!("missing step ceiling")
        };
        assert!((0. ..=selective_ceiling_w(&controller.parameters, stock)).contains(&w));
        w
    }

    fn battery() -> HybridEnergyStateV1 {
        HybridEnergyStateV1 {
            stored_energy_j: 600_000.,
            ..Default::default()
        }
    }

    #[test]
    fn near_braking_releases_power_before_a_short_corner_without_crediting_regen() {
        let s = [0., 10., 20., 30.];
        let speed = [45., 45., 40., 35.];
        let mut h = Horizon::new(&s, &speed, 70., true);
        assert!(h.current.is_none());
        let stock = battery();
        let original = cap(&mut h, 0, 40., stock);
        let approach = cap(&mut h, 1, 40., stock);
        assert!(approach > 0. && approach < original);
        assert_eq!(cap(&mut h, 2, 40., stock), 0.);
    }

    #[test]
    fn long_straight_preserves_launch_and_budgets_only_accessible_joules() {
        let s = [0., 100., 500., 1000., 1100.];
        let speed = [30., 90., 90., 40., 30.];
        let mut h = Horizon::new(&s, &speed, 70., false);
        let stock = battery();
        let launch = cap(&mut h, 1, 30., stock);
        let budget = cap(&mut h, 1, 65., stock);
        assert_eq!(launch, 110_000.);
        assert!(budget > 0. && budget < launch);
        assert!((budget - 2. * 360_000. / (900. / 70. - APPROACH_S)).abs() < 1e-8);
        let mut limited = stock;
        limited.discharged_store_energy_this_lap_j = 3_900_000.;
        assert_eq!(cap(&mut h, 1, 65., limited), budget / 4.);
        limited.discharged_store_energy_this_lap_j = 4_000_000.;
        assert_eq!(cap(&mut h, 1, 65., limited), 0.);
        assert_eq!(cap(&mut h, 1, 65., stock), budget);
    }

    #[test]
    fn next_lap_joins_both_halves_of_one_straight_but_the_finish_clips_it() {
        let s = [0., 200., 400., 600., 800., 1000., 1200.];
        let speed = [90., 90., 40., 40., 90., 90., 90.];
        let mut continuing = Horizon::new(&s, &speed, 70., true);
        let first = continuing.current.as_ref().unwrap();
        assert_eq!((first.start, first.end), (-400., 400.));
        let paced = cap(&mut continuing, 4, 65., battery());
        let last = continuing.current.as_ref().unwrap();
        assert_eq!((last.start, last.end), (800., 1600.));
        let mut finish = Horizon::new(&s, &speed, 70., false);
        assert!(paced < cap(&mut finish, 4, 65., battery()));
        assert!(finish.current.is_none());
    }

    #[test]
    fn constant_open_envelope_has_no_artificial_braking_zone() {
        let mut h = Horizon::new(&[0., 500., 900.], &[80., 80., 80.], 70., true);
        assert!(h.current.is_none());
        assert_eq!(cap(&mut h, 1, 65., battery()), 110_000.);
    }
}
