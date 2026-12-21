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

    pub fn save_entries(&self, entries: &[String]) -> Result<PathBuf> {
        let path = self.ensure_note()?;
        let content = fs::read_to_string(&path)
            .with_context(|| format!("could not read {}", path.display()))?;
        let updated = markdown::append_entries(&content, &self.heading, entries);
        fs::write(&path, updated)
            .with_context(|| format!("could not write {}", path.display()))?;
        Ok(path)
    }
}
