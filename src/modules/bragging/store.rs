use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};

use super::daily::{self, DailyNotesConfig};
use super::date::TargetDate;
use super::markdown;

#[derive(Debug, Clone)]
pub struct NoteStore {
    vault: PathBuf,
    daily: DailyNotesConfig,
    heading: String,
    pub target: TargetDate,
}

impl NoteStore {
    pub fn new(vault: PathBuf, heading: String, target: TargetDate) -> Self {
        let daily = DailyNotesConfig::load(&vault);
        Self {
            vault,
            daily,
            heading,
            target,
        }
    }

    pub fn vault(&self) -> &Path {
        &self.vault
    }

    pub fn note_path(&self) -> PathBuf {
        daily::note_path(&self.vault, &self.daily, self.target)
    }

    pub fn ensure_note(&self) -> Result<PathBuf> {
        daily::ensure_note(&self.vault, &self.daily, self.target, &self.heading)
    }

    pub fn has_content(&self) -> Result<bool> {
        let path = self.ensure_note()?;
        let content = fs::read_to_string(&path)
            .with_context(|| format!("could not read {}", path.display()))?;
        Ok(markdown::section_has_content(&content, &self.heading))
    }

    /// Items already under the heading; empty when the note is missing or unreadable.
    pub fn entries(&self) -> Vec<String> {
        fs::read_to_string(self.note_path())
            .map(|content| markdown::read_entries(&content, &self.heading))
            .unwrap_or_default()
    }

    pub fn relative_note_path(&self) -> PathBuf {
        daily::relative_note_path(&self.daily, self.target)
    }

    /// Replaces the list under the heading with `entries`.
    pub fn save_entries(&self, entries: &[String]) -> Result<PathBuf> {
        self.update(|content| markdown::replace_entries(content, &self.heading, entries))
    }

    /// Adds `entries` after the items already under the heading.
    pub fn append_entries(&self, entries: &[String]) -> Result<PathBuf> {
        self.update(|content| markdown::append_entries(content, &self.heading, entries))
    }

    fn update(&self, edit: impl FnOnce(&str) -> String) -> Result<PathBuf> {
        let path = self.ensure_note()?;
        let content = fs::read_to_string(&path)
            .with_context(|| format!("could not read {}", path.display()))?;
        fs::write(&path, edit(&content))
            .with_context(|| format!("could not write {}", path.display()))?;
        Ok(path)
    }
}
