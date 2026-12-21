//! The model picks two opaque keys. Only the host's own frozen menu can
//! resolve the choice to an action. Never parse a lap or tyre out of a reply.
use super::*;
use serde_json::{Value, json};
use std::collections::HashSet;

const PROMPT: &str = "Minimize total race time. Select exactly one choice and the key of one\nobserved fact most relevant to your choice. The car stays on its current set\nuntil the listed service. Each service has a configured cost. Compare how\nlong the following set has to last. A rival stop is a reason to review, not\nproof of a tyre issue. Pre-stop gaps are historical. Wear is accumulated in\nbasis points, not a failure threshold. Negative last_minus_first_ms means\nthe last comparable lap was faster. No predicted gain, tyre lifetime or\ncomparative compound performance is known. Keep the plan if evidence is\ninsufficient. Answer only with choice and evidence keys. Do not output prose.";

#[derive(Serialize)]
pub struct StrategyProjection {
    pub version: &'static str,
    pub instructions: &'static str,
    pub context: String,
    pub format: Value,
    #[serde(skip)]
    actions: BTreeMap<String, Action>,
    #[serde(skip)]
    evidence: Vec<&'static str>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    choice: String,
    evidence: String,
}

fn tire(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

// A remote participant cannot trust a supplied brief simply because it hashes
// correctly. Bound all dynamic text and recompute the menu and lap summary.
fn valid(b: &StrategyBrief) -> bool {
    let n = b.completed_laps;
    let c = &b.current_set;
    if n == 0
        || n >= b.total_laps
        || b.total_laps > 256
        || !(1..=4).contains(&b.reasons.len())
        || !tire(&c.tire_id)
        || !tire(&c.last_lap_tire_id)
        || c.laps_completed > n
        || c.wear_bp > 10000
        || b.rival_stops.len() > 15
        || b.rival_stops.iter().any(|r| r.lap == 0 || r.lap > n)
        || b.comparable_laps.len() > 5
        || b.comparable_laps
            .iter()
            .any(|s| s.lap == 0 || s.lap > n || s.wear_bp > 10000)
        || b.comparable_laps
            .windows(2)
            .any(|s| s[1].lap != s[0].lap + 1 || s[1].wear_bp < s[0].wear_bp)
        || b.comparable_laps
            .last()
            .is_some_and(|s| s.lap != n || s.time_ms != c.last_lap_ms || s.wear_bp != c.wear_bp)
        || trend(&b.comparable_laps) != b.trend
        || !(1..=33).contains(&b.remaining_plan.len())
        || !(1..=18).contains(&b.options.len())
    {
        return false;
    }
    let mut through = n;
    let mut stops = vec![];
    for stint in &b.remaining_plan {
        if !tire(&stint.tire_id)
            || stint.from_lap != through + 1
            || stint.through_lap < stint.from_lap
            || stint.through_lap > b.total_laps
        {
            return false;
        }
        through = stint.through_lap;
        if through < b.total_laps {
            stops.push(through);
        }
    }
    let mut ids = vec![];
    let mut advance = false;
    for opt in &b.options {
        match &opt.action {
            Action::PitNextLap { tire_id } => ids.push(tire_id.clone()),
            Action::AdvanceNextStop { .. } => advance = true,
            Action::KeepPlan => {}
        }
    }
    through == b.total_laps
        && ids.len() <= 16
        && ids.iter().all(|id| tire(id))
        && (ids.is_empty() || n + 1 < b.total_laps)
        && ids.iter().collect::<HashSet<_>>().len() == ids.len()
        && menu(n, b.total_laps, &stops, &b.remaining_plan, advance, &ids) == b.options
}

impl StrategyProjection {
    pub fn new(observation: &SimulationObservationV1<StrategyBrief>) -> Result<Self, String> {
        let meta = observation.metadata();
        let b = observation.payload();
        let bytes = pitgun_contract::canonical_json_bytes(b).map_err(|e| e.to_string())?;
        if meta.payload_schema != strategy_brief_identity()
            || meta.stream_id.to_string() != "racing.player.strategy"
            || meta.source_records.len() != 2
            || bytes.len() > 8192
            || !valid(b)
        {
            return Err("Invalid strategy brief".into());
        }
        let mut data = json!(b);
        let obj = data.as_object_mut().unwrap();
        obj.remove("options");
        obj.remove("remaining_plan");
        data["declared_stints"] = json!(b.remaining_plan);
        let mut evidence = vec!["mounted_set"];
        if b.trend.is_some() {
            evidence.extend(["last_minus_first_ms", "mean_wear_increase_bp_per_lap"]);
        }
        if !b.rival_stops.is_empty() {
            evidence.push("rival_stops");
        }
        data["available_evidence"] = json!(evidence);
        if let Some(best) = b.comparable_laps.iter().min_by_key(|s| s.time_ms) {
            data["window_reference"] = json!({
                "best_observed_lap":best.lap, "last_minus_best_observed_ms":b.current_set.last_lap_ms-best.time_ms,
                "sample_count":b.comparable_laps.len(), "samples_at_display_limit":b.comparable_laps.iter().filter(|l|l.wear_bp==10000).count()
            });
        }
        data["wear_scale"] = json!({"display_limit_bp":10000,"at_display_limit":b.current_set.wear_bp==10000,
            "interpretation":"At the display limit a flat reading cannot measure further wear."});
        let mut actions = BTreeMap::new();
        let mut keys = vec![];
        let mut choices = vec![];
        for opt in &b.options {
            let stops = &opt.remaining_stops;
            let key = match &opt.action {
                Action::KeepPlan => "keep_plan".into(),
                Action::AdvanceNextStop { planned_pit_lap } => {
                    format!("advance_{planned_pit_lap}_to_{}", stops[0])
                }
                Action::PitNextLap { tire_id } => format!("replace_at_{}_{tire_id}", stops[0]),
            };
            let removed: Vec<_> = b.options[0]
                .remaining_stops
                .iter()
                .skip(1)
                .filter(|s| !stops.contains(s))
                .collect();
            choices.push(json!({"choice":key,"stop_after_laps":stops,"more_laps_on_current_set":opt.more_laps_on_current_set,
                "next_set":opt.next_set,"stay_on":b.current_set.tire_id,"later_planned_stops_removed":removed,
                "next_set_runs_to_finish":opt.next_set.is_some() && stops.len()==1}));
            keys.push(key.clone());
            actions.insert(key, opt.action.clone());
        }
        data["choices"] = json!(choices);
        let format = json!({"type":"object","additionalProperties":false,"required":["choice","evidence"],"properties":{
            "choice":{"type":"string","enum":keys},"evidence":{"type":"string","enum":evidence}}});
        let bytes = pitgun_contract::canonical_json_bytes(&data).map_err(|e| e.to_string())?;
        if bytes.len() > 8192 {
            return Err("Strategy context exceeds budget".into());
        }
        Ok(Self {
            version: "pitgun.racing-strategy-context/v1",
            instructions: PROMPT,
            context: String::from_utf8(bytes).map_err(|e| e.to_string())?,
            format,
            actions,
            evidence,
        })
    }

    /// Validate the original provider text before JSON duplicate keys can be lost.
    pub fn resolve(&self, raw: &str) -> Result<(Value, Action), String> {
        if raw.len() > 512 {
            return Err("Oversized strategy response".into());
        }
        let answer: Answer = serde_json::from_str(raw).map_err(|_| "Invalid strategy response")?;
        let action = self
            .actions
            .get(&answer.choice)
            .ok_or("Unavailable choice")?;
        if !self.evidence.contains(&answer.evidence.as_str()) {
            return Err("Unavailable evidence".into());
        }
        Ok((json!(answer), action.clone()))
    }
}
