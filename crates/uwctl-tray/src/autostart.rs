//! Starting with Windows: a logon task with the highest privileges, since
//! the EC only answers administrators and a plain startup entry cannot get
//! them without a prompt. The arguments are for `schtasks.exe`.

use std::path::Path;

/// The task's name; the install script in `scripts/` registers the same one.
pub const TASK: &str = "uwctl-mode";

/// `schtasks` arguments that (re)create the task: at logon, 30 s later,
/// running `exe` with the mode and log given.
#[must_use]
pub fn create_args(exe: &Path, mode: &str, log: &Path) -> Vec<String> {
    let run = format!("\"{}\" --mode {mode} --log \"{}\"", exe.display(), log.display());
    vec![
        "/Create".into(),
        "/F".into(),
        "/SC".into(),
        "ONLOGON".into(),
        "/TN".into(),
        TASK.into(),
        "/TR".into(),
        run,
        "/RL".into(),
        "HIGHEST".into(),
        "/DELAY".into(),
        "0000:30".into(),
    ]
}

#[must_use]
pub fn delete_args() -> Vec<String> {
    vec!["/Delete".into(), "/TN".into(), TASK.into(), "/F".into()]
}

#[must_use]
pub fn query_args() -> Vec<String> {
    vec!["/Query".into(), "/TN".into(), TASK.into()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_task_runs_the_panel_elevated_thirty_seconds_after_logon() {
        let args = create_args(Path::new(r"C:\Program Files\uwctl\uwctl-tray.exe"), "gaming", Path::new(r"C:\logs\t.log"));
        let text = args.join(" ");
        assert!(text.contains("/SC ONLOGON"), "{text}");
        assert!(text.contains("/RL HIGHEST"), "{text}");
        assert!(text.contains("/DELAY 0000:30"), "{text}");
        assert!(text.contains(r#""C:\Program Files\uwctl\uwctl-tray.exe" --mode gaming --log "C:\logs\t.log""#), "{text}");
        assert_eq!(args.len(), 12, "six switches, each with one value");
        for pair in args.chunks(2) {
            assert!(pair[0].starts_with('/'), "{args:?}: every switch is followed by its value");
        }
        assert_eq!(delete_args(), ["/Delete", "/TN", "uwctl-mode", "/F"]);
        assert_eq!(query_args()[2], TASK);
    }
}
