//! Choosing the model for a task: the cheapest tier likely to manage it, one
//! tier up when that one did not, and no paid model past the monthly budget
//! without asking. Rules only: nothing here calls a model.

use super::models::{self, Pick};
use crate::store;
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    Free,
    Cheap,
    Strong,
}

impl Tier {
    pub fn name(self) -> &'static str {
        match self {
            Tier::Free => "free",
            Tier::Cheap => "cheap",
            Tier::Strong => "strong",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        [Tier::Free, Tier::Cheap, Tier::Strong]
            .into_iter()
            .find(|t| t.name() == name)
    }

    fn up(self) -> Self {
        match self {
            Tier::Free => Tier::Cheap,
            _ => Tier::Strong,
        }
    }
}

/// Words that ask for something to be made or mended, in either language.
const BIG: [&str; 20] = [
    "build",
    "create",
    "make",
    "add",
    "implement",
    "fix",
    "refactor",
    "design",
    "app",
    "website",
    "بساز",
    "ساخت",
    "اضافه",
    "درست کن",
    "پیاده",
    "رفع",
    "طراحی",
    "برنامه",
    "سایت",
    "قابلیت",
];

/// The tier a task starts at, and why. `before` is the tier of the last task of
/// this chat, when that one did not finish.
pub fn choose(task: &str, before: Option<Tier>) -> (Tier, &'static str) {
    if let Some(failed) = before {
        return (failed.up(), "again");
    }
    let lower = task.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '\u{200c}')
        .collect();
    let asks_work = BIG.iter().any(|w| {
        if w.contains(' ') {
            lower.contains(w)
        } else if w.is_ascii() {
            words.contains(w)
        } else {
            words.iter().any(|word| word.starts_with(w))
        }
    });
    let question = task.trim_end().ends_with(['?', '؟']);
    if task.chars().count() < 400 && (question || !asks_work) {
        (Tier::Free, "small")
    } else {
        (Tier::Cheap, "work")
    }
}

fn config() -> Value {
    store::web_settings()["router"].clone()
}

pub fn on() -> bool {
    config()["on"] == true
}

/// Who says how hard a task is: `rules`, `laya` or `jev`.
pub fn decider() -> String {
    config()["by"].as_str().unwrap_or("rules").to_string()
}

/// The model set for a tier. The free one needs no setting: any free model that
/// can be used will do.
fn set(tier: Tier) -> Option<Pick> {
    let entry = &config()[tier.name()];
    let text = |name: &str| {
        let value = entry[name].as_str().unwrap_or_default().trim();
        (!value.is_empty()).then(|| value.to_string())
    };
    match (text("provider"), text("model")) {
        (Some(provider), Some(model)) => Some(Pick { provider, model }),
        _ if tier == Tier::Free => models::backups(&[]).into_iter().next(),
        _ => None,
    }
}

/// The model for a tier, or for the nearest one that has a model: cheaper ones
/// first, so that nothing is spent that was not meant to be.
pub fn pick(wanted: Tier) -> Option<(Tier, Pick)> {
    let order = match wanted {
        Tier::Free => [Tier::Free, Tier::Cheap, Tier::Strong],
        Tier::Cheap => [Tier::Cheap, Tier::Free, Tier::Strong],
        Tier::Strong => [Tier::Strong, Tier::Cheap, Tier::Free],
    };
    order.into_iter().find_map(|t| set(t).map(|p| (t, p)))
}

/// This month, as "2027-01".
fn month() -> String {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400) as i64;
    let (year, month) = year_month(days);
    format!("{year}-{month:02}")
}

/// The year and month of a day counted from 1970.
fn year_month(days: i64) -> (i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month)
}

fn price(tier: Tier) -> f64 {
    config()[tier.name()]["price"]
        .as_str()
        .and_then(|p| p.trim().parse().ok())
        .unwrap_or(0.0)
}

/// Adds one answer to this month's use. What the service says it cost counts;
/// without that, the price the person gave for the tier.
pub fn spend(tier: Tier, tokens: u64, cost: Option<f64>) {
    let cost = cost.unwrap_or_else(|| tokens as f64 / 1e6 * price(tier));
    let mut all = store::spending();
    if !all.is_object() {
        all = json!({});
    }
    let entry = &mut all[month()][tier.name()];
    let used = entry["tokens"].as_u64().unwrap_or(0) + tokens;
    let paid = entry["cost"].as_f64().unwrap_or(0.0) + cost;
    *entry = json!({"tokens": used, "cost": paid});
    let _ = store::save_spending(&all);
}

/// What this month has used, tier by tier.
pub fn used() -> Value {
    store::spending()[month()].clone()
}

/// The budget, when one is set and this month has reached it.
pub fn over_budget() -> Option<f64> {
    let budget: f64 = config()["budget"].as_str()?.trim().parse().ok()?;
    let spent: f64 = used()
        .as_object()?
        .values()
        .filter_map(|v| v["cost"].as_f64())
        .sum();
    (budget > 0.0 && spent >= budget).then_some(budget)
}

/// What the page may set: which models, their prices, the budget.
pub fn configure(wanted: &Value) -> Result<(), String> {
    let text = |value: &Value| -> String {
        value
            .as_str()
            .unwrap_or_default()
            .trim()
            .chars()
            .take(200)
            .collect()
    };
    let number = |value: &Value| {
        let text = text(value);
        match text.parse::<f64>() {
            _ if text.is_empty() => Ok(text),
            Ok(n) if n.is_finite() && n >= 0.0 => Ok(text),
            _ => Err(format!("not a number: {text}")),
        }
    };
    let by = wanted["by"]
        .as_str()
        .filter(|by| ["laya", "jev"].contains(by))
        .unwrap_or("rules");
    let mut router = json!({"on": wanted["on"] == true, "by": by,
        "budget": number(&wanted["budget"])?});
    for name in ["free", "cheap", "strong"] {
        let tier = Tier::parse(name).expect("a tier");
        router[tier.name()] = json!({"provider": text(&wanted[name]["provider"]),
            "model": text(&wanted[name]["model"]), "price": number(&wanted[name]["price"])?});
    }
    let mut settings = store::web_settings();
    settings["router"] = router;
    store::save_web_settings(&settings)
}

/// For the page.
pub fn state() -> Value {
    json!({"config": config(), "used": used()})
}

/// The tier of the last task of a chat, if that one did not finish and was not
/// stopped by the person.
pub fn failed_before(events: &[Value]) -> Option<Tier> {
    let end = events.iter().rposition(|e| e["t"] == "end")?;
    let last = &events[end];
    if last["ok"] == true || last["reason"] == "stopped" {
        return None;
    }
    let routed = events[..end].iter().rfind(|e| e["t"] == "routed")?;
    Tier::parse(routed["tier"].as_str()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_things_go_free_work_goes_cheap_and_failure_goes_up() {
        assert_eq!(choose("what does this file do?", None).0, Tier::Free);
        assert_eq!(choose("این تابع چه می‌کند؟", None).0, Tier::Free);
        assert_eq!(choose("ممنون", None).0, Tier::Free);
        assert_eq!(choose("add a dark mode", None).0, Tier::Cheap);
        assert_eq!(choose("یک برنامه‌ی یادداشت بساز", None).0, Tier::Cheap);
        assert_eq!(choose("hi", Some(Tier::Cheap)), (Tier::Strong, "again"));
        let events = [
            json!({"t": "routed", "tier": "free"}),
            json!({"t": "end", "ok": false, "reason": "still failing"}),
        ];
        assert_eq!(failed_before(&events), Some(Tier::Free));
        assert_eq!(year_month(0), (1970, 1));
        assert_eq!(year_month(20_819), (2027, 1));
    }
}
