use std::{fs, path::Path};

const WAKE_FILE: &str = "bragging.wake";

/// Current wake revision. A launcher that finds the lock held bumps it so a
/// snoozing prompt can show itself again instead of silently dropping the launch.
pub(super) fn revision(state_dir: &Path) -> u64 {
    fs::read_to_string(state_dir.join(WAKE_FILE))
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(0)
}

pub(super) fn request(state_dir: &Path) -> std::io::Result<()> {
    let next = revision(state_dir).wrapping_add(1);
    let tmp = state_dir.join(format!("{WAKE_FILE}.tmp-{}", std::process::id()));
    fs::write(&tmp, format!("{next}\n"))?;
    fs::rename(&tmp, state_dir.join(WAKE_FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_advances_the_revision() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(revision(dir.path()), 0);
        request(dir.path()).unwrap();
        assert_eq!(revision(dir.path()), 1);
        request(dir.path()).unwrap();
        assert_eq!(revision(dir.path()), 2);
    }
}
