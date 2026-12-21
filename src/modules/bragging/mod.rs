pub mod app;
pub mod config;
pub mod daily;
pub mod date;
pub mod input;
pub mod markdown;
pub mod store;
pub mod template;
pub mod theme;
mod wake;

use std::{
    env, fs,
    fs::TryLockError,
    path::PathBuf,
};

use anyhow::{Context, Result, bail};
use clap::{Arg, ArgAction, ArgMatches, Command};

use crate::pkg::log;
use app::Runtime;
use date::TargetDate;
use store::NoteStore;

pub fn command() -> Command {
    Command::new("bragging")
        .about("Daily Accomplishments popup")
        .arg(Arg::new("config").long("config").value_name("PATH"))
        .arg(Arg::new("if-due").long("if-due").action(ArgAction::SetTrue))
        .arg(Arg::new("force").long("force").action(ArgAction::SetTrue))
        .arg(Arg::new("date").long("date").value_name("YYYY-MM-DD"))
        .arg(Arg::new("vault").long("vault").value_name("PATH"))
        .arg(Arg::new("snooze-seconds").long("snooze-seconds").value_name("SECONDS"))
        .arg(Arg::new("prompt-hour").long("prompt-hour").value_name("HOUR"))
        .arg(Arg::new("print-target").long("print-target").action(ArgAction::SetTrue))
        .arg(Arg::new("save-text").long("save-text").value_name("TEXT"))
}

pub fn run_standalone() -> Result<()> {
    let matches = command().get_matches();
    run(&matches)
}

pub fn run(matches: &ArgMatches) -> Result<()> {
    let mut config = config::load(matches.get_one::<String>("config").map(String::as_str))?;

    if let Some(vault) = matches.get_one::<String>("vault") {
        config.vault = config::expand_path(vault);
    }
    if let Some(hour) = matches.get_one::<String>("prompt-hour") {
        let hour: u32 = hour.parse().context("--prompt-hour must be an integer 0-23")?;
        if hour > 23 {
            bail!("--prompt-hour must be 0-23");
        }
        config.prompt_hour = hour;
    }
    if let Some(seconds) = matches.get_one::<String>("snooze-seconds") {
        let seconds: f64 = seconds.parse().context("--snooze-seconds must be a number")?;
        if !(seconds > 0.0) {
            bail!("--snooze-seconds must be > 0");
        }
        config.snooze = std::time::Duration::from_secs_f64(seconds);
    }

    let target = TargetDate::from_override(matches.get_one::<String>("date").map(String::as_str));
    let store = NoteStore::new(config.vault.clone(), config.heading.clone(), target);

    if matches.get_flag("print-target") {
        let path = store.note_path();
        let filled = if path.exists() {
            store.has_content().unwrap_or(false)
        } else {
            false
        };
        println!("{}\t{}", path.display(), if filled { "filled" } else { "empty" });
        return Ok(());
    }

    if let Some(text) = matches.get_one::<String>("save-text") {
        let entries: Vec<String> = text
            .split('\n')
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty())
            .collect();
        if entries.is_empty() {
            bail!("--save-text has no non-empty entries");
        }
        let path = store.append_entries(&entries)?;
        log::info(format!("saved {} item(s) to {}", entries.len(), path.display()));
        return Ok(());
    }

    let if_due = matches.get_flag("if-due");
    let force = matches.get_flag("force");
    if if_due && !force {
        if date::current_hour() < config.prompt_hour {
            log::info(format!(
                "before {}:00 and not forced; exiting",
                config.prompt_hour
            ));
            return Ok(());
        }
        if store.has_content()? {
            log::info("accomplishments already filled in today's note; exiting");
            return Ok(());
        }
    }

    let state_dir = state_dir();
    fs::create_dir_all(&state_dir)
        .with_context(|| format!("could not create {}", state_dir.display()))?;
    let lock_path = state_dir.join("bragging.lock");
    let lock = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(&lock_path)
        .with_context(|| format!("could not open lock {}", lock_path.display()))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            match wake::request(&state_dir) {
                Ok(()) => {
                    log::info("another Bragging prompt is running; asked it to show again");
                    return Ok(());
                }
                Err(err) => {
                    return Err(err).context(
                        "another Bragging prompt is running and could not be asked to show",
                    );
                }
            }
        }
        Err(TryLockError::Error(err)) => {
            return Err(err).context("could not lock bragging.lock");
        }
    }

    let runtime = std::rc::Rc::new(Runtime::new(config, store, lock));
    app::run(runtime)
}

pub fn state_dir() -> PathBuf {
    match env::var("BRAGGING_STATE_DIR") {
        Ok(value) if !value.trim().is_empty() => config::expand_path(&value),
        _ => config::expand_path("~/.local/state/bragging"),
    }
}
