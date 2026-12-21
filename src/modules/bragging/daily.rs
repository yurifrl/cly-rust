use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::pkg::log;

use super::date::{format_moment, TargetDate};
use super::markdown;
use super::template::render_template;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct DailyNotesConfig {
    pub folder: Option<String>,
    pub format: Option<String>,
    pub template: Option<String>,
}

impl DailyNotesConfig {
    pub fn load(vault: &Path) -> Self {
        let file = vault.join(".obsidian/daily-notes.json");
        match fs::read_to_string(&file) {
            Ok(contents) => match serde_json::from_str::<DailyNotesConfig>(&contents) {
                Ok(config) => config,
                Err(err) => {
                    log::warn(format!(
                        "could not parse {}: {err}; using defaults",
                        file.display()
                    ));
                    Self::default()
                }
            },
            Err(err) => {
                log::warn(format!(
                    "could not read {}: {err}; using defaults",
                    file.display()
                ));
                Self::default()
            }
        }
    }
}

pub fn relative_note_path(config: &DailyNotesConfig, target: TargetDate) -> PathBuf {
    let format = config
        .format
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("YYYY-MM-DD");
    let mut relative = format_moment(format, target.date);
    if !relative.ends_with(".md") {
        relative.push_str(".md");
    }
    let folder = config
        .folder
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .trim_matches('/');
    if folder.is_empty() {
        PathBuf::from(relative)
    } else {
        PathBuf::from(folder).join(relative)
    }
}

pub fn note_path(vault: &Path, config: &DailyNotesConfig, target: TargetDate) -> PathBuf {
    vault.join(relative_note_path(config, target))
}

pub fn note_title(config: &DailyNotesConfig, target: TargetDate) -> String {
    relative_note_path(config, target)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| target.label())
}

pub fn template_path(vault: &Path, config: &DailyNotesConfig) -> Option<PathBuf> {
    let template = config
        .template
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())?;
    let mut path = vault.join(template);
    if !path.to_string_lossy().ends_with(".md") {
        path.set_extension("md");
    }
    Some(path)
}

fn default_note_content(heading: &str) -> String {
    format!("{}\n1. \n", heading.trim())
}

/// Creates the daily note from Obsidian's daily-notes config + template when missing.
pub fn ensure_note(
    vault: &Path,
    config: &DailyNotesConfig,
    target: TargetDate,
    heading: &str,
) -> Result<PathBuf> {
    let path = note_path(vault, config, target);
    if path.exists() {
        return Ok(path);
    }

    let title = note_title(config, target);
    let mut content = match template_path(vault, config) {
        Some(template_file) => match fs::read_to_string(&template_file) {
            Ok(template) => render_template(&template, &title, target),
            Err(err) => {
                log::warn(format!(
                    "could not read template {}: {err}; using default daily note",
                    template_file.display()
                ));
                default_note_content(heading)
            }
        },
        None => default_note_content(heading),
    };
    content = markdown::ensure_heading(&content, heading);

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("could not create {}", parent.display()))?;
    }
    fs::write(&path, content).with_context(|| format!("could not write {}", path.display()))?;
    log::info(format!(
        "created daily note for {} -> {}",
        target.label(),
        path.display()
    ));
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_nested_daily_path_from_config() {
        let config = DailyNotesConfig {
            folder: Some("Global/Dailies".into()),
            format: Some("YYYY/MM/YYYY-MM-DD".into()),
            template: None,
        };
        let target = TargetDate::from_override(Some("2026-12-20"));
        assert_eq!(
            relative_note_path(&config, target),
            PathBuf::from("Global/Dailies/2026/12/2026-12-20.md")
        );
        assert_eq!(note_title(&config, target), "2026-12-20");
    }
}
