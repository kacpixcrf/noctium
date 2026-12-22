use std::collections::BTreeMap;
use chrono::{DateTime, Utc};
use serde_json::Value;
use crate::infra::constants::{BYTES_PER_KILOBYTE, BYTE_UNITS, DEFAULT_LANGUAGE, RELATIVE_TIME_UNITS};

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

pub struct BytePair {
    pub current: String,
    pub total: String,
    pub unit: &'static str,
}

pub struct I18n {
    locales: BTreeMap<String, Value>,
    languages: Vec<String>,
    current: String,
}

impl Default for I18n {
    fn default() -> Self {
        Self::new()
    }
}

impl I18n {
    pub fn new() -> Self {
        let mut locales = BTreeMap::new();
        let mut languages = Vec::new();
        for (tag, raw) in EMBEDDED_LOCALES {
            if let Ok(value) = serde_json::from_str::<Value>(raw) {
                locales.insert((*tag).to_string(), value);
                languages.push((*tag).to_string());
            }
        }
        Self {
            locales,
            languages,
            current: DEFAULT_LANGUAGE.to_string(),
        }
    }

    pub fn available_languages(&self) -> &[String] {
        &self.languages
    }

    pub fn current_language(&self) -> &str {
        &self.current
    }

    pub fn resolve_language(&self, requested: &str) -> String {
        if self.locales.contains_key(requested) {
            return requested.to_string();
        }
        let base = base_language(requested);
        self.languages
            .iter()
            .find(|candidate| base_language(candidate) == base)
            .cloned()
            .unwrap_or_else(|| DEFAULT_LANGUAGE.to_string())
    }

    pub fn set_language(&mut self, requested: &str) -> String {
        let resolved = self.resolve_language(requested);
        self.current = resolved.clone();
        resolved
    }

    pub fn language_display_name(&self, language: &str) -> String {
        lookup_value(self.locales.get(language), &["settings", "language_name"])
            .unwrap_or_else(|| language.to_string())
    }

    pub fn t(&self, key: &str) -> String {
        self.t_with(key, &[])
    }

    pub fn t_with(&self, key: &str, params: &[(&str, &str)]) -> String {
        let segments: Vec<&str> = key.split('.').collect();
        let mut text = lookup_value(self.locales.get(&self.current), &segments)
            .or_else(|| lookup_value(self.locales.get(DEFAULT_LANGUAGE), &segments))
            .unwrap_or_else(|| key.to_string());
        for (name, value) in params {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }
}

fn base_language(language: &str) -> String {
    language
        .split('-')
        .next()
        .unwrap_or(language)
        .to_ascii_lowercase()
}

fn lookup_value(root: Option<&Value>, segments: &[&str]) -> Option<String> {
    let mut current = root?;
    for segment in segments {
        current = current.get(*segment)?;
    }
    current.as_str().map(ToOwned::to_owned)
}

pub fn format_byte_pair(current: u64, total: u64) -> BytePair {
    let max_value = total.max(1) as f64;
    let raw_exponent = (max_value.ln() / BYTES_PER_KILOBYTE.ln()).floor() as isize;
    let exponent = raw_exponent.clamp(1, BYTE_UNITS.len() as isize) as usize;
    let divisor = BYTES_PER_KILOBYTE.powi(exponent as i32);
    BytePair {
        current: format!("{:.2}", current as f64 / divisor),
        total: format!("{:.2}", total as f64 / divisor),
        unit: BYTE_UNITS[exponent - 1],
    }
}

pub fn format_time_ago(iso_date: &str, now_secs: i64) -> Option<String> {
    let parsed = DateTime::parse_from_rfc3339(iso_date).ok()?.timestamp();
    let elapsed = (now_secs - parsed).max(0);
    let (unit, unit_seconds) = RELATIVE_TIME_UNITS
        .iter()
        .copied()
        .find(|(_, seconds)| elapsed >= *seconds)?;
    let amount = elapsed / unit_seconds;
    let suffix = if amount == 1 { "" } else { "s" };
    Some(format!("{amount} {unit}{suffix} ago"))
}

pub fn format_long_date(timestamp_secs: u64) -> Option<String> {
    let date = DateTime::<Utc>::from_timestamp(i64::try_from(timestamp_secs).ok()?, 0)?;
    Some(date.format("%B %-d, %Y").to_string())
}

pub fn format_iso_date(iso_date: &str) -> Option<String> {
    let date = DateTime::parse_from_rfc3339(iso_date).ok()?;
    Some(date.format("%B %-d, %Y").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_exact_and_base_languages() {
        let i18n = I18n::new();
        assert_eq!(i18n.resolve_language("pl-PL"), "pl-PL");
        assert_eq!(i18n.resolve_language("pl"), "pl-PL");
        assert_eq!(i18n.resolve_language("xx-YY"), DEFAULT_LANGUAGE);
    }

    #[test]
    fn formats_byte_pairs_and_interpolation() {
        let pair = format_byte_pair(1_048_576, 2_097_152);
        assert_eq!(pair.current, "1.00");
        assert_eq!(pair.total, "2.00");
        assert_eq!(pair.unit, "MB");

        let i18n = I18n::new();
        assert_eq!(
            i18n.t_with("home.welcome", &[("appName", "Noctium Client")]),
            "Welcome to Noctium Client!"
        );
    }

    #[test]
    fn all_locales_share_identical_keys() {
        let i18n = I18n::new();
        let baseline = collect_keys(i18n.locales.get(DEFAULT_LANGUAGE).unwrap(), "");
        for language in i18n.available_languages() {
            let keys = collect_keys(i18n.locales.get(language).unwrap(), "");
            assert_eq!(keys, baseline, "key mismatch in {language}");
        }
    }

    fn collect_keys(value: &Value, prefix: &str) -> Vec<String> {
        let mut keys = Vec::new();
        if let Some(map) = value.as_object() {
            for (key, child) in map {
                let full = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                if child.is_object() {
                    keys.extend(collect_keys(child, &full));
                } else {
                    keys.push(full);
                }
            }
        }
        keys.sort();
        keys
    }
}
