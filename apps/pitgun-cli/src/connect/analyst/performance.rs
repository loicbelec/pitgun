//! Bounded Racing facts. Units and names here are for the model, not for the wire.
use super::Lap;
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Facts {
    era: u8,
    #[serde(deserialize_with = "Option::deserialize")]
    installed: Option<String>,
    peak_loss_bp: Vec<Option<u16>>,
    #[serde(deserialize_with = "Option::deserialize")]
    straight: Option<Straight>,
    #[serde(deserialize_with = "Option::deserialize")]
    hq_check: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Straight {
    start_m: u32,
    end_m: u32,
    times: [Times; 2],
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Times {
    player_ms: u32,
    rival_ms: u32,
}

impl Facts {
    pub(super) fn instructions(&self) -> String {
        let observation = if self.straight.is_some() {
            "Both laps compare the player against one estimated trajectory on the same straight. The display supplies the measured gaps. Use no numbers in the interpretation. Discuss only the player’s setup."
        } else {
            "Quote only the available lap times in seconds. Equal times do not isolate a cause."
        };
        let hypothesis = if self.hq_check.is_some() {
            "The player has NOT installed the listed HQ option. In hypothesis explain why the player might check this option on their own car. Do not attribute equipment to anyone else."
        } else {
            "Give one tentative hypothesis about the player's own setup. Mention no development."
        };
        format!("You are the Performance Analyst. Return concise English JSON, one sentence per field. Use only the supplied evidence. {observation} {hypothesis} Peak thermal loss is a lap maximum. Wear used is the percentage points lost within each lap. Compare only adjacent laps. A rising cumulative counter alone is not evidence of faster degradation. Ignore missing values. Suggest one listed control for a matched A/B test. No numeric settings, promised gain, buying instructions or race orders. State a limitation.")
    }

    pub(super) fn project(&self, laps: &[Lap]) -> Result<Value> {
        ensure!(
            self.era <= 100
                && self.peak_loss_bp.len() == laps.len()
                && self.peak_loss_bp.iter().flatten().all(|p| *p <= 10000),
            "Invalid power evidence"
        );
        let engine = match self.installed.as_deref() {
            Some("v8_1960") => Some("1960 V8"),
            Some("v8_1970") => Some("1970 V8"),
            Some("v6t") => Some("V6 turbo"),
            Some("v6t_hybrid") => Some("Hybrid V6 turbo"),
            None => None,
            _ => anyhow::bail!("Unknown power unit"),
        };
        let peak_loss: Vec<_> = self
            .peak_loss_bp
            .iter()
            .map(|p| p.map(|n| f64::from(n) / 100.))
            .collect();
        let mut facts = json!({"era":self.era,"installed_engine":engine,"peak_thermal_power_loss_pct_by_lap":peak_loss});
        if let Some(s) = &self.straight {
            ensure!(
                laps.len() == 2
                    && laps[0].lap + 1 == laps[1].lap
                    && s.end_m <= 100000
                    && s.start_m < s.end_m
                    && s.end_m - s.start_m >= 200,
                "Invalid section"
            );
            let mut comparisons = Vec::new();
            for (t, lap) in s.times.iter().zip(laps) {
                ensure!(
                    (1..=lap.time_ms).contains(&t.player_ms) && (1..=3600000).contains(&t.rival_ms),
                    "Invalid section duration"
                );
                comparisons.push(
                    json!({"lap":lap.lap,"player_s":f64::from(t.player_ms)/1000.,
                  "estimated_rival_s":f64::from(t.rival_ms)/1000.,
                  "player_relative_to_estimate":match t.player_ms.cmp(&t.rival_ms) {
                        std::cmp::Ordering::Less=>"faster",std::cmp::Ordering::Greater=>"slower",std::cmp::Ordering::Equal=>"equal"
                  },
                  "gap_s":f64::from(t.player_ms.abs_diff(t.rival_ms))/1000.}),
                );
            }
            facts["straight"] = json!({"start_m":s.start_m,"end_m":s.end_m,"times":comparisons});
        }
        if let Some(check) = self.hq_check.as_deref() {
            ensure!(
                self.straight
                    .as_ref()
                    .is_some_and(|s| s.times.iter().all(|t| t.player_ms > t.rival_ms)),
                "Unsubstantiated HQ check"
            );
            facts["player_uninstalled_HQ_option"] =
                json!(match (check, self.installed.as_deref()) {
                    ("e2_v8_engine", Some("v8_1960")) if self.era >= 2 => "V8 Engine Architecture",
                    ("e3_turbocharger", Some("v8_1970")) if self.era >= 3 => "Turbocharger",
                    _ => anyhow::bail!("Inconsistent HQ check"),
                });
        }
        Ok(facts)
    }
}
