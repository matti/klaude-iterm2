//! Process information via libproc.
//!
//! Two uses: locating this session's pty (the hook) and finding every running
//! Claude Code session (`adopt`). Both go through syscalls rather than `ps`, so
//! the hook adds no measurable latency to your turn.

use std::ffi::CStr;
use std::path::PathBuf;

/// The `e_tdev` value for a process with no controlling terminal (NODEV, -1 as u32).
const NODEV: u32 = u32::MAX;

/// How many steps to walk up the process tree before giving up.
const MAX_DEPTH: usize = 12;

/// `PROC_ALL_PIDS` from `sys/proc_info.h`. Not in the libc crate.
const PROC_ALL_PIDS: u32 = 1;

/// Claude Code installs into a versioned path, e.g.
/// `~/.local/share/claude/versions/2.1.226`. The kernel's `pbi_comm` is
/// therefore a version number rather than a program name, so detection goes by
/// path.
const CLAUDE_PATH: &str = "/claude/";

/// The fallback identifier, for a binary literally named `claude`.
const CLAUDE_COMM: &str = "claude";

/// A running Claude Code session whose tab can be marked.
pub struct Session {
    pub pid: libc::pid_t,
    pub tty: String,
    pub cwd: PathBuf,
}

/// A session's terminal and the process that owns it.
pub struct Terminal {
    /// The process owning the terminal, in practice `claude`. Unlike the hook's
    /// own pid, this identifier lasts for the lifetime of the session.
    pub pid: libc::pid_t,
    /// The device path, e.g. `/dev/ttys016`.
    pub tty: String,
}

/// Locates this session's terminal.
///
/// Claude Code runs hooks with no controlling terminal, so `/dev/tty` will not
/// open. The right device is on the first ancestor that has one:
/// `hook` -> `claude`.
pub fn session_terminal() -> Option<Terminal> {
    let mut pid = unsafe { libc::getpid() };

    for _ in 0..MAX_DEPTH {
        let info = bsd_info(pid)?;

        if info.e_tdev != NODEV {
            return Some(Terminal { pid, tty: device_path(info.e_tdev)? });
        }

        // launchd (1) and the kernel (0) end the walk.
        pid = libc::pid_t::try_from(info.pbi_ppid).ok()?;
        if pid <= 1 {
            break;
        }
    }

    None
}

/// Finds every Claude Code session of this user that has a terminal.
pub fn claude_sessions() -> Vec<Session> {
    let uid = unsafe { libc::getuid() };

    all_pids()
        .into_iter()
        .filter_map(|pid| {
            let info = bsd_info(pid)?;
            // Terminal first: it rules out the Claude desktop app's helper
            // processes and is the cheapest check.
            if info.e_tdev == NODEV || info.pbi_uid != uid || !is_claude(pid, &info) {
                return None;
            }
            Some(Session { pid, tty: device_path(info.e_tdev)?, cwd: cwd(pid)? })
        })
        .collect()
}

/// Is this process a Claude Code session?
fn is_claude(pid: libc::pid_t, info: &libc::proc_bsdinfo) -> bool {
    comm(info) == CLAUDE_COMM
        || exe_path(pid).is_some_and(|path| path.to_string_lossy().contains(CLAUDE_PATH))
}

/// The path of the process's executable.
fn exe_path(pid: libc::pid_t) -> Option<PathBuf> {
    let mut buffer = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let capacity = u32::try_from(buffer.len()).ok()?;

    let length =
        unsafe { libc::proc_pidpath(pid, buffer.as_mut_ptr().cast::<libc::c_void>(), capacity) };
    let length = usize::try_from(length).ok().filter(|&length| length > 0)?;

    buffer.truncate(length);
    String::from_utf8(buffer).ok().map(PathBuf::from)
}

/// Reads a process's BSD-level info: name, owner, parent and terminal.
fn bsd_info(pid: libc::pid_t) -> Option<libc::proc_bsdinfo> {
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = c_int_size::<libc::proc_bsdinfo>()?;

    let written = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast::<libc::c_void>(),
            size,
        )
    };

    // A partial write means the process is already gone.
    (written == size).then_some(info)
}

/// A process's working directory. Requires the same owner or root.
fn cwd(pid: libc::pid_t) -> Option<PathBuf> {
    let mut paths: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
    let size = c_int_size::<libc::proc_vnodepathinfo>()?;

    let written = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            (&raw mut paths).cast::<libc::c_void>(),
            size,
        )
    };
    if written != size {
        return None;
    }

    // vip_path is a zeroed MAXPATHLEN buffer, so NUL termination is guaranteed.
    let path = unsafe { CStr::from_ptr(paths.pvi_cdir.vip_path.as_ptr().cast::<libc::c_char>()) };
    path.to_str().ok().filter(|path| !path.is_empty()).map(PathBuf::from)
}

/// Lists the system's processes. Asks for the required buffer size first.
fn all_pids() -> Vec<libc::pid_t> {
    let bytes = unsafe { libc::proc_listpids(PROC_ALL_PIDS, 0, std::ptr::null_mut(), 0) };
    let Ok(bytes) = usize::try_from(bytes) else {
        return Vec::new();
    };

    let mut pids: Vec<libc::pid_t> = vec![0; bytes / std::mem::size_of::<libc::pid_t>()];
    let Some(capacity) = c_int_size_of_slice(&pids) else {
        return Vec::new();
    };

    let written = unsafe {
        libc::proc_listpids(PROC_ALL_PIDS, 0, pids.as_mut_ptr().cast::<libc::c_void>(), capacity)
    };
    let Ok(written) = usize::try_from(written) else {
        return Vec::new();
    };

    pids.truncate(written / std::mem::size_of::<libc::pid_t>());
    pids.retain(|&pid| pid > 0);
    pids
}

/// The process's short name from the `pbi_comm` field.
fn comm(info: &libc::proc_bsdinfo) -> &str {
    let name = unsafe { CStr::from_ptr(info.pbi_comm.as_ptr()) };
    name.to_str().unwrap_or_default()
}

/// Turns a device number into a path, e.g. `/dev/ttys016`.
fn device_path(tdev: u32) -> Option<String> {
    let dev = libc::dev_t::try_from(tdev).ok()?;
    let ptr = unsafe { libc::devname(dev, libc::S_IFCHR) };
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .ok()
        .filter(|name| !name.is_empty())
        .map(|name| format!("/dev/{name}"))
}

fn c_int_size<T>() -> Option<libc::c_int> {
    libc::c_int::try_from(std::mem::size_of::<T>()).ok()
}

fn c_int_size_of_slice<T>(slice: &[T]) -> Option<libc::c_int> {
    libc::c_int::try_from(std::mem::size_of_val(slice)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_own_process_info() {
        let pid = unsafe { libc::getpid() };
        let info = bsd_info(pid).expect("our own process exists");
        assert_eq!(libc::pid_t::try_from(info.pbi_pid).unwrap(), pid);
        assert!(info.pbi_ppid > 0);
        assert_eq!(info.pbi_uid, unsafe { libc::getuid() });
    }

    #[test]
    fn missing_process_yields_none() {
        // The userland pid space ends before this, so the pid is certainly free.
        assert!(bsd_info(0x7FFF_FFFF).is_none());
    }

    #[test]
    fn reads_own_working_directory() {
        let mine = cwd(unsafe { libc::getpid() }).expect("the working directory is readable");
        assert_eq!(mine, std::env::current_dir().unwrap());
    }

    #[test]
    fn lists_running_processes() {
        let pids = all_pids();
        assert!(pids.len() > 10, "a system always has dozens of processes");
        assert!(pids.contains(&unsafe { libc::getpid() }));
    }

    #[test]
    fn resolved_path_points_into_dev() {
        // The test run may or may not have a terminal; both are valid.
        if let Some(terminal) = session_terminal() {
            assert!(terminal.tty.starts_with("/dev/tty"), "unexpected device: {}", terminal.tty);
            assert!(terminal.pid > 0);
        }
    }

    #[test]
    fn reads_own_executable_path() {
        let path = exe_path(unsafe { libc::getpid() }).expect("the path is readable");
        assert!(path.is_absolute());
        assert!(path.exists(), "the path points at an existing file: {path:?}");
    }

    #[test]
    fn versioned_install_path_is_recognised() {
        // The kernel's comm is a version number, so the name alone is not enough.
        let versioned = "/Users/x/.local/share/claude/versions/2.1.226";
        assert!(versioned.contains(CLAUDE_PATH));
        // This tool itself must not pass the check.
        assert!(!"/Users/x/.cargo/bin/klaude-iterm2".contains(CLAUDE_PATH));
        assert_ne!("klaude-iterm2", CLAUDE_COMM);
    }

    #[test]
    fn discovered_sessions_are_well_formed() {
        for session in claude_sessions() {
            assert!(session.tty.starts_with("/dev/tty"));
            assert!(session.cwd.is_absolute());
            assert!(session.pid > 0);
        }
    }
}
