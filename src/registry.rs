//! The registry of parallel sessions.
//!
//! When the same project is open in several tabs, the project name alone does
//! not tell them apart. Sessions therefore have to know about each other.
//!
//! Listing every process would cost about 12 ms per turn, so the hook does not
//! do that. Instead each session drops a file in a temp directory: the name is
//! its pid, the contents the project name. Reading the directory costs under a
//! millisecond, and dead entries are pruned with a `kill(pid, 0)` check on the
//! same pass.

use std::path::PathBuf;

/// Position among the sessions of one project, oldest first.
pub struct Rank {
    pub position: usize,
    pub total: usize,
}

/// Registers the session and returns its position, if the same project is open
/// in more than one tab. `None` when the session is the only one.
pub fn rank(project: &str, pid: libc::pid_t) -> Option<Rank> {
    let dir = registry_dir();
    std::fs::create_dir_all(&dir).ok()?;
    std::fs::write(dir.join(pid.to_string()), project).ok()?;

    let mut siblings: Vec<libc::pid_t> = Vec::new();

    for entry in std::fs::read_dir(&dir).ok()?.flatten() {
        let path = entry.path();
        let Some(other) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Ok(other) = other.parse::<libc::pid_t>() else {
            continue;
        };

        if !is_alive(other) {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        if std::fs::read_to_string(&path).is_ok_and(|owner| owner == project) {
            siblings.push(other);
        }
    }

    if siblings.len() < 2 {
        return None;
    }

    // Pids increase monotonically, so this is start order and it stays stable
    // for as long as the sessions live.
    siblings.sort_unstable();
    let position = siblings.iter().position(|&other| other == pid)? + 1;

    Some(Rank { position, total: siblings.len() })
}

/// Drops the session from the registry.
pub fn forget(pid: libc::pid_t) {
    let _ = std::fs::remove_file(registry_dir().join(pid.to_string()));
}

/// Signal 0 checks that a process exists without sending anything. `EPERM`
/// means it exists but belongs to someone else.
fn is_alive(pid: libc::pid_t) -> bool {
    if unsafe { libc::kill(pid, 0) } == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Per-user directory, so a shared machine sees no collisions.
fn registry_dir() -> PathBuf {
    let base = std::env::var("TMPDIR").map_or_else(|_| PathBuf::from("/tmp"), PathBuf::from);
    base.join(format!("klaude-iterm2-{}", unsafe { libc::getuid() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_process_is_alive() {
        assert!(is_alive(unsafe { libc::getpid() }));
    }

    #[test]
    fn unused_pid_is_not_alive() {
        assert!(!is_alive(0x7FFF_FFFF));
    }

    #[test]
    fn registry_dir_is_user_scoped() {
        let dir = registry_dir();
        let name = dir.file_name().unwrap().to_str().unwrap();
        assert_eq!(name, format!("klaude-iterm2-{}", unsafe { libc::getuid() }));
    }

    #[test]
    fn solitary_session_has_no_rank() {
        let pid = unsafe { libc::getpid() };
        let project = format!("solitary-{pid}");
        assert!(rank(&project, pid).is_none());
        forget(pid);
    }

    #[test]
    fn dead_sessions_are_pruned() {
        let dir = registry_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let project = "ghost-test";
        let ghost = dir.join("2147483647");
        std::fs::write(&ghost, project).unwrap();

        let pid = unsafe { libc::getpid() };
        // A dead sibling must neither raise the count nor stay in the directory.
        assert!(rank(project, pid).is_none());
        assert!(!ghost.exists());
        forget(pid);
    }
}
