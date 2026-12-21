use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, bail};
use clap::{Arg, ArgMatches, Command as ClapCommand};

const DEFAULT_SOURCE_DIR: &str = "~/DotFiles/submodules/cly-rust";
const DEFAULT_INSTALL_DIR: &str = "~/.local/bin";
const LOCAL_VERSION_FILE: &str = ".local-version";
const BINARIES: [&str; 2] = ["cly-rust", "bragging"];

pub fn command() -> ClapCommand {
    ClapCommand::new("update")
        .visible_alias("u")
        .about("Build and install cly-rust from source")
        .arg(
            Arg::new("source")
                .short('s')
                .long("source")
                .value_name("DIR")
                .help("Override source directory for local build"),
        )
        .arg(
            Arg::new("install-dir")
                .long("install-dir")
                .value_name("DIR")
                .help("Override install directory"),
        )
}

pub fn run(matches: &ArgMatches) -> Result<()> {
    let source_dir = resolve_source_dir(matches.get_one::<String>("source").map(String::as_str));
    let install_dir =
        resolve_install_dir(matches.get_one::<String>("install-dir").map(String::as_str));

    if !source_dir.join("Cargo.toml").is_file() {
        bail!(
            "no Cargo.toml found in {} (pass --source DIR or set CLY_RUST_SOURCE_DIR)",
            source_dir.display()
        );
    }

    println!("⚡ Pulling latest changes...");
    git_pull(&source_dir);

    let version = next_alpha_version(&source_dir);
    write_local_version(&source_dir, &version)?;
    println!("🏷️  Local version: {version}");

    println!(
        "⚡ Building cly-rust {version} from {}",
        source_dir.display()
    );
    build_release(&source_dir, &version)?;

    install_binaries(&source_dir, &install_dir)?;
    Ok(())
}

fn resolve_source_dir(flag: Option<&str>) -> PathBuf {
    if let Some(dir) = flag.filter(|value| !value.trim().is_empty()) {
        return expand_path(dir);
    }
    if let Some(dir) = env::var("CLY_RUST_SOURCE_DIR")
        .ok()
        .filter(|value| !value.trim().is_empty())
    {
        return expand_path(&dir);
    }
    expand_path(DEFAULT_SOURCE_DIR)
}

fn resolve_install_dir(flag: Option<&str>) -> PathBuf {
    if let Some(dir) = flag.filter(|value| !value.trim().is_empty()) {
        return expand_path(dir);
    }
    if let Some(dir) = env::var("CLY_RUST_INSTALL_DIR")
        .ok()
        .filter(|value| !value.trim().is_empty())
    {
        return expand_path(&dir);
    }
    expand_path(DEFAULT_INSTALL_DIR)
}

fn git_pull(source_dir: &Path) {
    match Command::new("git")
        .args(["pull", "--rebase"])
        .current_dir(source_dir)
        .status()
    {
        Ok(status) if status.success() => {}
        Ok(status) => {
            eprintln!("⚠️  git pull --rebase failed ({status}); continuing with local checkout")
        }
        Err(err) => {
            eprintln!("⚠️  could not run git pull --rebase: {err}; continuing with local checkout")
        }
    }
}

fn build_release(source_dir: &Path, version: &str) -> Result<()> {
    let target_dir = source_dir.join("target");
    let status = Command::new("cargo")
        .args(["build", "--release", "--target-dir"])
        .arg(&target_dir)
        .current_dir(source_dir)
        .env("CLY_RUST_VERSION", version)
        .status()
        .context("could not run cargo build --release")?;

    if !status.success() {
        bail!("cargo build --release failed ({status})");
    }
    Ok(())
}

fn install_binaries(source_dir: &Path, install_dir: &Path) -> Result<()> {
    fs::create_dir_all(install_dir).with_context(|| {
        format!(
            "could not create install directory {}",
            install_dir.display()
        )
    })?;

    let release_dir = source_dir.join("target").join("release");
    for binary in BINARIES {
        let src = release_dir.join(binary);
        if !src.is_file() {
            bail!("built binary not found: {}", src.display());
        }
        let dst = install_dir.join(binary);
        install_binary(&src, &dst)?;
        println!("✅ Installed {} -> {}", binary, dst.display());
    }
    Ok(())
}

fn install_binary(src: &Path, dst: &Path) -> Result<()> {
    let dir = dst
        .parent()
        .context("install destination has no parent directory")?;
    let file_name = dst
        .file_name()
        .and_then(|name| name.to_str())
        .context("install destination has an invalid file name")?;
    let tmp = dir.join(format!(".{file_name}.install-{}", std::process::id()));

    fs::copy(src, &tmp)
        .with_context(|| format!("could not copy {} to {}", src.display(), tmp.display()))?;

    let result = (|| -> Result<()> {
        set_executable(&tmp)?;
        codesign(&tmp);
        fs::rename(&tmp, dst).with_context(|| format!("could not install {}", dst.display()))?;
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(path, permissions)
        .with_context(|| format!("could not chmod {}", path.display()))
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> Result<()> {
    Ok(())
}

#[cfg(target_os = "macos")]
fn codesign(path: &Path) {
    match Command::new("codesign")
        .args(["--force", "--sign", "-"])
        .arg(path)
        .output()
    {
        Ok(output) if output.status.success() => {}
        Ok(output) => eprintln!(
            "⚠️  codesign failed (non-fatal): {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ),
        Err(err) => eprintln!("⚠️  codesign failed (non-fatal): {err}"),
    }
}

#[cfg(not(target_os = "macos"))]
fn codesign(_path: &Path) {}

fn next_alpha_version(source_dir: &Path) -> String {
    let git_tag = latest_git_tag(source_dir);
    let local = fs::read_to_string(source_dir.join(LOCAL_VERSION_FILE))
        .map(|value| value.trim().to_string())
        .unwrap_or_default();
    next_alpha(&local, git_tag.as_deref())
}

fn next_alpha(local: &str, git_tag: Option<&str>) -> String {
    let (parsed_base, mut n) = parse_alpha(local);
    let mut base = parsed_base.to_string();

    if base.is_empty() {
        base = env!("CARGO_PKG_VERSION").to_string();
    }

    match git_tag {
        Some(tag) if !tag.is_empty() && is_greater(tag, &base) => {
            base = tag.to_string();
            n = 1;
        }
        _ => n += 1,
    }

    format!("{base}-alpha.{n}")
}

fn write_local_version(source_dir: &Path, version: &str) -> Result<()> {
    let path = source_dir.join(LOCAL_VERSION_FILE);
    fs::write(&path, format!("{version}\n"))
        .with_context(|| format!("could not write {}", path.display()))
}

fn parse_alpha(value: &str) -> (&str, u64) {
    match value.find("-alpha.") {
        Some(index) => {
            let n = value[index + "-alpha.".len()..].parse().unwrap_or(0);
            (&value[..index], n)
        }
        None => (value, 0),
    }
}

fn latest_git_tag(source_dir: &Path) -> Option<String> {
    let output = Command::new("git")
        .args(["describe", "--tags", "--abbrev=0"])
        .current_dir(source_dir)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let tag = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if tag.is_empty() {
        return None;
    }
    Some(tag.strip_prefix('v').unwrap_or(&tag).to_string())
}

fn is_greater(a: &str, b: &str) -> bool {
    let pa = parse_semver(a);
    let pb = parse_semver(b);
    let len = pa.len().max(pb.len());
    for i in 0..len {
        let left = pa.get(i).copied().unwrap_or(0);
        let right = pb.get(i).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

fn parse_semver(value: &str) -> Vec<u64> {
    let value = value.strip_prefix('v').unwrap_or(value);
    let value = value.split('-').next().unwrap_or(value);
    value
        .split('.')
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

fn expand_path(path: &str) -> PathBuf {
    let trimmed = path.trim();
    if trimmed == "~" {
        return home_dir();
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        return home_dir().join(rest);
    }
    PathBuf::from(trimmed)
}

fn home_dir() -> PathBuf {
    env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("~"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_alpha_splits_base_and_counter() {
        assert_eq!(parse_alpha("1.0.11-alpha.3"), ("1.0.11", 3));
        assert_eq!(parse_alpha("1.0.11"), ("1.0.11", 0));
    }

    #[test]
    fn semver_comparison_ignores_v_prefix_and_prerelease() {
        assert!(is_greater("1.0.10", "1.0.9"));
        assert!(is_greater("v1.1.0-rc.1", "1.0.9"));
        assert!(!is_greater("1.0.9", "1.0.10"));
        assert!(!is_greater("1.0.9", "1.0.9"));
    }

    #[test]
    fn next_alpha_increments_local_counter_and_resets_on_new_tag() {
        assert_eq!(next_alpha("1.0.11-alpha.3", None), "1.0.11-alpha.4");
        assert_eq!(
            next_alpha("1.0.11-alpha.3", Some("1.0.12")),
            "1.0.12-alpha.1"
        );
        assert_eq!(
            next_alpha("", None),
            format!("{}-alpha.1", env!("CARGO_PKG_VERSION"))
        );
    }
}
