use anyhow::Result;
use clap::Command;

use crate::modules;

pub fn root_command() -> Command {
    Command::new("cly-rust")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Modular Rust CLI utilities")
        .subcommand(modules::bragging::command())
}

pub fn run() -> Result<()> {
    let matches = root_command().get_matches_from(std::env::args_os());
    match matches.subcommand() {
        Some(("bragging", sub)) => modules::bragging::run(sub),
        _ => {
            root_command().print_help()?;
            Ok(())
        }
    }
}
