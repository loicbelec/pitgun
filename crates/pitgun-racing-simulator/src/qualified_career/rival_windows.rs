//! Initial pit windows for the unsigned five-era client. No live observations,
//! random draws, player strategy, wall time or changes to the tyre sequence.
use super::{CompetitorSpec, CompetitorStintStrategy, FIVE_ERA_BYTES, QualifiedCareerProfile};
use crate::works_engines::preview::rival_plan;
use serde_json::Value;

// Frozen v1.10.7 geometry proxy: share of samples in a bend of radius <200 m.
// The bands are tested against the catalog below. No track scan in the worker.
// This is a strategy heuristic, not a measured wear coefficient.
fn bends(track: &str) -> i32 {
    match track {
        "BAKU" | "JEDDAH" | "LASVEGAS" | "MONTREAL" | "MONZA" | "SPA" | "SPIELBERG" => 1,
        "MELBOURNE" | "SILVERSTONE" | "SUZUKA" | "YASMARINA" => 2,
        _ => 3,
    }
}

struct Window<'a> {
    order: Vec<&'a str>,
    bends: i32,
}

impl<'a> Window<'a> {
    fn new(profile: &'a QualifiedCareerProfile, track: &str) -> Self {
        let bends = bends(track);
        // Rank conservation relative to the frozen field. On winding tracks
        // tyre management carries more weight than on short, isolated turns.
        let mut order: Vec<_> = profile.roster.keys().map(String::as_str).collect();
        order.sort_by_key(|&id| {
            let driver = &profile.roster[id].resource.traits;
            let points = |v: f64| (100. * v).round() as i32;
            (
                bends * points(driver.tire_management) + points(driver.consistency)
                    - points(driver.limit_exploitation),
                id,
            )
        });
        Self { order, bends }
    }

    fn adjust(&self, actor: &str, plan: &mut CompetitorStintStrategy) -> Result<(), String> {
        let rank = self
            .order
            .iter()
            .position(|&id| id == actor)
            .ok_or("unknown rival")? as i32;
        // A central driver keeps the reference window. A 1.3% step gives
        // adjacent approaches a chance to share a lap, including at Spa.
        let shift = (rank - 4) * 13;
        let laps: i32 = plan.stints.iter().map(|s| i32::from(s.laps)).sum();
        let hardness = |tire: &str| match tire {
            "soft" => Ok(0),
            "medium" => Ok(1),
            "hard" => Ok(2),
            _ => Err("unexpected qualified compound"),
        };
        let mut previous = 0;
        for (pair, stop) in plan.stints.windows(2).zip(&mut plan.pit_laps) {
            let delta = hardness(&pair[0].tire_id)? - hardness(&pair[1].tire_id)?;
            // Bring the softer stint in sooner, especially on winding circuits.
            let weighted = laps * (shift + 8 * self.bends * delta);
            let end = i32::from(*stop) + (weighted + 500 * weighted.signum()) / 1000;
            if end <= previous || end >= laps {
                return Err("invalid rival service window".into());
            }
            *stop = end as u16;
            previous = end;
        }
        let mut start = 0;
        for (stint, end) in plan
            .stints
            .iter_mut()
            .zip(plan.pit_laps.iter().copied().chain([laps as u16]))
        {
            stint.laps = end - start;
            start = end;
        }
        Ok(())
    }
}

pub(super) fn apply(
    profile: &QualifiedCareerProfile,
    track: &str,
    field: &mut [CompetitorSpec],
) -> Result<(), String> {
    let window = Window::new(profile, track);
    for driver in field.iter_mut().filter(|d| !d.is_player) {
        window.adjust(
            &driver.id,
            driver
                .stint_strategy
                .as_mut()
                .ok_or("missing rival strategy")?,
        )?;
    }
    Ok(())
}

// The local builder reads these final plans from the WASM once. Key by the
// actual starting plan so distinct budgets and the carbon grid stay separate.
pub(super) fn with_plans(mut metadata: Value) -> Value {
    let profile: QualifiedCareerProfile = serde_json::from_slice(FIVE_ERA_BYTES).unwrap();
    let mut plans = serde_json::Map::new();
    for context in &profile.contexts {
        let window = Window::new(&profile, &context.circuit);
        for case in &context.cases {
            let laps = case.strategy.stints.iter().map(|s| s.laps).sum();
            let carbon = (context.era == 4)
                .then(|| rival_plan(&case.actor, laps))
                .flatten();
            for plan in std::iter::once(&case.strategy).chain(carbon.as_ref()) {
                let base = plan
                    .stints
                    .iter()
                    .map(|s| format!("{}{}", s.tire_id, s.laps))
                    .collect::<Vec<_>>()
                    .join(".");
                let key = format!("{}/{}/{base}", context.circuit, case.actor);
                plans.entry(key).or_insert_with(|| {
                    let mut next = plan.clone();
                    window.adjust(&case.actor, &mut next).expect("fixed field");
                    serde_json::to_value(next).unwrap()
                });
            }
        }
    }
    metadata["rival_plans"] = Value::Object(plans);
    metadata
}

#[cfg(test)]
mod tests;
