use std::{
    env, fs,
    path::PathBuf,
    time::Duration,
};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::pkg::log;

pub const DEFAULT_HEADING: &str = "## 🌤 Accomplishments (Bragging)";
pub const DEFAULT_PROMPT_TEXT: &str = "What did you accomplish today?";
pub const DEFAULT_PROMPT_HOUR: u32 = 18;
pub const DEFAULT_SNOOZE_SECONDS: u64 = 600;

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawConfig {
    vault: Option<String>,
    heading: Option<String>,
    snooze_minutes: Option<f64>,
    snooze_seconds: Option<f64>,
    prompt_text: Option<String>,
    prompt_hour: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub vault: PathBuf,
    pub heading: String,
    pub snooze: Duration,
    pub prompt_text: String,
    pub prompt_hour: u32,
}

impl Config {
    pub fn snooze_label(&self) -> String {
        let secs = self.snooze.as_secs_f64();
        if secs >= 60.0 && (secs % 60.0).abs() < 0.001 {
            format!("{} min", (secs / 60.0) as u64)
        } else if secs >= 60.0 {
            format!("{:.1} min", secs / 60.0)
        } else {
            format!("{}s", secs.round() as u64)
        }
    }
}

pub fn expand_path(input: &str) -> PathBuf {
    if input == "~" {
        return home_dir();
    }
    if let Some(rest) = input.strip_prefix("~/") {
        return home_dir().join(rest);
    }
    PathBuf::from(input)
}

fn home_dir() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn default_config_path() -> PathBuf {
    if let Some(path) = env::var_os("BRAGGING_CONFIG") {
        return expand_path(&path.to_string_lossy());
    }
    home_dir().join(".config/bragging/config.json")
}

pub fn load(path_override: Option<&str>) -> Result<Config> {
    let path = path_override
        .map(expand_path)
        .unwrap_or_else(default_config_path);

    let raw = match fs::read_to_string(&path) {
        Ok(contents) => serde_json::from_str::<RawConfig>(&contents)
            .with_context(|| format!("invalid JSON in {}", path.display()))?,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            log::warn(format!(
                "config not found at {}; using defaults",
                path.display()
            ));
            RawConfig::default()
        }
        Err(err) => {
            return Err(err).with_context(|| format!("could not read {}", path.display()));
        }
    };

    let vault = raw
        .vault
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(expand_path)
        .unwrap_or_else(|| home_dir().join("Obsidian"));

    let heading = raw
        .heading
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| DEFAULT_HEADING.to_owned());

    let prompt_text = raw
        .prompt_text
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| DEFAULT_PROMPT_TEXT.to_owned());

    let snooze_seconds = raw
        .snooze_seconds
        .filter(|value| value.is_finite() && *value > 0.0)
        .or_else(|| {
            raw.snooze_minutes
                .filter(|value| value.is_finite() && *value > 0.0)
                .map(|minutes| minutes * 60.0)
        });
    let snooze = match snooze_seconds {
        Some(seconds) => Duration::from_secs_f64(seconds),
        None => Duration::from_secs(DEFAULT_SNOOZE_SECONDS),
    };

    let prompt_hour = raw
        .prompt_hour
        .filter(|hour| *hour < 24)
        .unwrap_or(DEFAULT_PROMPT_HOUR);

    Ok(Config {
        vault,
        heading,
        snooze,
        prompt_text,
        prompt_hour,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_snooze_minutes_and_defaults() {
        let json = serde_json::json!({
            "vault": "/tmp/vault",
            "heading": "## Done",
            "snoozeMinutes": 5,
            "promptText": "Hi",
            "promptHour": 9
        });
        let raw: RawConfig = serde_json::from_value(json).unwrap();
        assert_eq!(raw.snooze_minutes, Some(5.0));
        assert_eq!(raw.snooze_seconds, None);
        assert_eq!(raw.prompt_hour, Some(9));
    }
}
