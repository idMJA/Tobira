//! Reverse geocoding for the approximate location shown in login prompts.
//!
//! Uses OpenStreetMap's Nominatim endpoint with a short timeout and an in-memory cache. Callers
//! keep showing coordinates when the lookup fails, so login prompts still work offline.

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::Value;

const ENDPOINT: &str = "https://nominatim.openstreetmap.org/reverse";
const USER_AGENT: &str = "Tobira/0.1.7 (Android; moe.mja.tobira)";

static CACHE: OnceLock<Mutex<BTreeMap<(i64, i64, String), String>>> = OnceLock::new();

fn cache_key(lat: f64, lon: f64, lang: &str) -> (i64, i64, String) {
    (
        (lat * 1000.0).round() as i64,
        (lon * 1000.0).round() as i64,
        lang.to_string(),
    )
}

fn normalize_language(lang: &str) -> &'static str {
    let lower = lang.to_ascii_lowercase();
    let short = lower.split(['_', '-']).next().unwrap_or("");
    match short {
        "id" => "id",
        "es" => "es",
        "pt" => "pt",
        "fr" => "fr",
        "de" => "de",
        "ru" => "ru",
        "tr" => "tr",
        "vi" => "vi",
        "pl" => "pl",
        "it" => "it",
        "fil" | "tl" => "fil",
        "ja" => "ja",
        "zh" => "zh",
        "ko" => "ko",
        "ar" => "ar",
        "th" => "th",
        "hi" => "hi",
        _ => "en",
    }
}

fn lookup(lat: f64, lon: f64, lang: &str) -> Option<String> {
    let url = format!(
        "{ENDPOINT}?format=jsonv2&lat={lat:.5}&lon={lon:.5}&zoom=10&addressdetails=1&accept-language={lang}"
    );
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(6))
        .timeout_write(Duration::from_secs(5))
        .build();
    let resp = agent
        .get(&url)
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/json")
        .set("Accept-Language", lang)
        .call()
        .ok()?;
    let body = resp.into_string().ok()?;
    let root: Value = serde_json::from_str(&body).ok()?;
    parse_response(&root)
}

pub fn reverse(lat: f64, lon: f64, lang: &str) -> Option<String> {
    if !lat.is_finite() || !lon.is_finite() {
        return None;
    }
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    if lat == 0.0 && lon == 0.0 {
        return None;
    }
    let lang = normalize_language(lang);
    let key = cache_key(lat, lon, lang);
    let cache = CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Ok(cache) = cache.lock()
        && let Some(place) = cache.get(&key)
    {
        return Some(place.clone());
    }
    let place = lookup(lat, lon, lang)?;
    if let Ok(mut cache) = cache.lock() {
        cache.insert(key, place.clone());
    }
    Some(place)
}

fn address_field(address: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        address
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    })
}

pub fn parse_response(root: &Value) -> Option<String> {
    let Some(address) = root.get("address") else {
        return root
            .get("display_name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
    };
    let mut parts: Vec<String> = Vec::new();
    let candidates = [
        address_field(
            address,
            &[
                "city_district",
                "city",
                "town",
                "municipality",
                "village",
                "county",
                "state",
            ],
        ),
        address_field(address, &["city"]),
        address_field(address, &["state", "province", "region", "state_district"]),
        address_field(address, &["country"]),
    ];
    for value in candidates.into_iter().flatten() {
        if !parts.iter().any(|part| part.eq_ignore_ascii_case(&value)) {
            parts.push(value);
        }
    }
    if parts.is_empty() {
        return root
            .get("display_name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
    }
    parts.truncate(3);
    Some(parts.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jakarta_and_amsterdam_addresses() {
        let jakarta: Value = serde_json::from_str(
            r#"{
                "address": {
                    "village": "Pasar Manggis",
                    "city_district": "Jakarta Selatan",
                    "city": "Daerah Khusus Ibukota Jakarta",
                    "country": "Indonesia"
                }
            }"#,
        )
        .unwrap();
        assert_eq!(
            parse_response(&jakarta).as_deref(),
            Some("Jakarta Selatan, Daerah Khusus Ibukota Jakarta, Indonesia")
        );

        let amsterdam: Value = serde_json::from_str(
            r#"{
                "address": {
                    "city": "Amsterdam",
                    "municipality": "Amsterdam",
                    "state": "North Holland",
                    "region": "Netherlands",
                    "country": "Netherlands"
                }
            }"#,
        )
        .unwrap();
        assert_eq!(
            parse_response(&amsterdam).as_deref(),
            Some("Amsterdam, North Holland, Netherlands")
        );
    }

    #[test]
    fn falls_back_to_display_name_and_rejects_invalid_coordinates() {
        let root: Value = serde_json::from_str(r#"{"display_name":"Somewhere, Earth"}"#).unwrap();
        assert_eq!(parse_response(&root).as_deref(), Some("Somewhere, Earth"));
        assert!(parse_response(&serde_json::json!({})).is_none());
        assert!(reverse(0.0, 0.0, "en").is_none());
        assert!(reverse(f64::NAN, 10.0, "en").is_none());
        assert!(reverse(91.0, 10.0, "en").is_none());
    }

    #[test]
    fn normalizes_language_codes() {
        assert_eq!(normalize_language("id"), "id");
        assert_eq!(normalize_language("id_ID"), "id");
        assert_eq!(normalize_language("en_US"), "en");
        assert_eq!(normalize_language("fr"), "fr");
        assert_eq!(normalize_language("es_ES"), "es");
        assert_eq!(normalize_language("tr_TR"), "tr");
        assert_eq!(normalize_language("vi_VN"), "vi");
        assert_eq!(normalize_language("pl_PL"), "pl");
        assert_eq!(normalize_language("it_IT"), "it");
        assert_eq!(normalize_language("fil_PH"), "fil");
        assert_eq!(normalize_language("ja_JP"), "ja");
        assert_eq!(normalize_language("zh_CN"), "zh");
        assert_eq!(normalize_language("ko_KR"), "ko");
        assert_eq!(normalize_language("ar_SA"), "ar");
        assert_eq!(normalize_language("th_TH"), "th");
        assert_eq!(normalize_language("hi_IN"), "hi");
        assert_eq!(normalize_language("xx"), "en");
    }
}
