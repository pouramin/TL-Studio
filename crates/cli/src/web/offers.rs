//! The providers with free models: those the program knows, and those it finds
//! in the model database.

use crate::store;
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};
use tl_agent::discover::{self, Offer};
use tl_agent::providers::{self, Provider};

/// A day: free offers come and go, but not by the hour.
const FRESH: u64 = 24 * 60 * 60;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn cached() -> (Vec<Offer>, u64) {
    let cache = store::offers_cache();
    let offers = serde_json::from_value(cache["offers"].clone()).unwrap_or_default();
    (offers, cache["at"].as_u64().unwrap_or(0))
}

fn download() -> Result<Vec<Offer>, String> {
    let url = std::env::var("TL_CATALOG_URL").unwrap_or_else(|_| discover::CATALOG_URL.into());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let bytes = runtime.block_on(discover::fetch(&url))?;
    let offers = discover::offers(&bytes, &providers::all())?;
    store::save_offers_cache(&json!({"at": now(), "offers": offers}))?;
    Ok(offers)
}

fn host(url: &str) -> &str {
    url.split("://")
        .nth(1)
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or_default()
}

fn card(provider: &Provider, kind: &str, offer: Option<&Offer>) -> Value {
    let connected = provider.free.as_deref() != Some("local")
        && (provider.key_env.is_none() || store::key(provider).is_some());
    let free: Vec<&str> = offer
        .map(|o| o.free.iter().map(|m| m.id.as_str()).collect())
        .unwrap_or_default();
    json!({"id": provider.id, "name": provider.name, "kind": kind,
           "host": host(&provider.base_url), "keyUrl": provider.key_url,
           "needsKey": provider.key_env.is_some(), "connected": connected,
           "freeCount": free.len(), "models": free.iter().take(6).collect::<Vec<_>>()})
}

/// Everything to show. The database is downloaded when what is kept is old or
/// `refresh` asks; without a network the known providers are still listed.
pub fn list(refresh: bool) -> Value {
    let (mut offers, mut at) = cached();
    let mut failed = None;
    if refresh || now().saturating_sub(at) > FRESH {
        match download() {
            Ok(new) => (offers, at) = (new, now()),
            Err(why) => failed = Some(why),
        }
    }
    let of = |id: &str| offers.iter().find(|o| o.id == id);
    let known = providers::all();
    let mut cards: Vec<Value> = Vec::new();
    for provider in &known {
        let kind = match provider.free.as_deref() {
            Some(kind) => kind,
            // Added before from those found.
            None if provider
                .key_env
                .as_ref()
                .is_some_and(|k| k.starts_with("TL_KEY_")) =>
            {
                "found"
            }
            None => continue,
        };
        // What runs here is whatever was downloaded, not what the database lists.
        let offer = of(&provider.id).filter(|_| kind != "local");
        cards.push(card(provider, kind, offer));
    }
    for offer in &offers {
        if !known.iter().any(|p| p.id == offer.id) {
            cards.push(card(&offer.provider(), "found", Some(offer)));
        }
    }
    json!({"providers": cards, "at": at, "error": failed})
}

/// The provider to connect to under `id`, adding it first if it was found.
pub fn adopt(id: &str) -> Result<Provider, String> {
    if let Ok(provider) = providers::find(id) {
        return Ok(provider);
    }
    let (offers, _) = cached();
    let offer = offers
        .iter()
        .find(|o| o.id == id)
        .ok_or("that provider is not in the list")?;
    store::add_provider(offer.provider())?;
    providers::find(id)
}

/// Free models of a provider according to the database.
pub fn free_models(id: &str) -> Vec<String> {
    let (offers, _) = cached();
    offers
        .into_iter()
        .find(|o| o.id == id)
        .map(|o| o.free.into_iter().map(|m| m.id).collect())
        .unwrap_or_default()
}
