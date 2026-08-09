//! klaude-iterm2 - marks the iTerm2 tab of every Claude Code session.
//!
//! Claude Code calls this as a hook on session lifecycle events. The binary
//! writes iTerm2 escape sequences into the session's own pty: the project name
//! and branch as a badge, the state as the tab color.

mod git;
mod install;
mod iterm;
mod proc;
mod registry;
mod status;

use std::fmt::Write as _;
use std::io::{Read, Write as _};
use std::path::{Path, PathBuf};

use registry::Rank;
use status::{Status, TabColor};

fn main() {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "hook".to_owned());
    let rest: Vec<String> = args.collect();

    let code = match command.as_str() {
        // The hook must never fail: a non-zero exit would surface to the user
        // as an error, and exit 2 would block the prompt.
        "hook" => {
            run_hook();
            0
        }
        "adopt" => adopt(),
        "preview" => {
            preview(&rest);
            0
        }
        "clear" => {
            clear();
            0
        }
        "install" => install::install(rest.iter().any(|arg| arg == "--dry-run")),
        "uninstall" => install::uninstall(),
        "help" | "--help" | "-h" => {
            print_usage();
            0
        }
        other => {
            eprintln!("klaude-iterm2: unknown command '{other}'\n");
            print_usage();
            2
        }
    };

    std::process::exit(code);
}

fn print_usage() {
    eprint!(
        "\
klaude-iterm2 - tell Claude Code sessions apart in iTerm2 tabs

COMMANDS
  hook                 Read a hook JSON event on stdin and update the tab (default)
  install [--dry-run]  Install the hooks into ~/.claude/settings.json
  uninstall            Remove the hooks
  adopt                Mark already running sessions without restarting them
  preview [state]      Draw the tab without a hook: starting|working|needs-input|idle
  clear                Remove the badge and restore the tab color

ENVIRONMENT
  KLAUDE_ITERM2_DISABLE=1          Do nothing
  KLAUDE_ITERM2_NO_BADGE=1         Tab color only, no badge
  KLAUDE_ITERM2_NO_TAB_COLOR=1     Badge only, no tab color
  KLAUDE_ITERM2_NO_TAB_TITLE=1     Leave the tab title to Claude Code
  KLAUDE_ITERM2_BADGE=<format>     Custom badge, e.g. '\\(user.klaudeIcon) \\(user.klaudeProject)'
  KLAUDE_ITERM2_BADGE_SCALE=<1-8>  Badge size, higher is smaller (default 3)
  KLAUDE_ITERM2_LOG=<path>         Append hook events to a log file
"
    );
}

/// Everything that marking one tab requires.
struct Tab {
    status: Status,
    project: String,
    head: String,
    /// Position, when the same project is open in several tabs.
    rank: Option<Rank>,
    session_id: Option<String>,
}

impl Tab {
    fn new(status: Status, cwd: &Path) -> Self {
        let repo = git::discover(cwd);
        let root = repo.as_ref().map_or(cwd, |repo| repo.root.as_path());

        Self {
            status,
            project: root.file_name().and_then(|name| name.to_str()).unwrap_or("/").to_owned(),
            head: repo.and_then(|repo| repo.head).unwrap_or_default(),
            rank: None,
            session_id: None,
        }
    }

    fn with_session_id(mut self, session_id: Option<&str>) -> Self {
        self.session_id = session_id.map(|id| short_id(id).to_owned());
        self
    }

    /// Registers the session and looks up its position among its namesakes.
    fn with_rank(mut self, pid: libc::pid_t) -> Self {
        self.rank = registry::rank(&self.project, pid);
        self
    }

    /// The tab title: the project, plus numbering if there are namesakes.
    ///
    /// A tab is narrow, so only the essential fits. The state is left out: the
    /// tab color already says it.
    fn title(&self) -> String {
        let mut title = self.project.clone();
        if let Some(rank) = &self.rank {
            let _ = write!(title, " {}/{}", rank.position, rank.total);
        }
        title
    }

    /// Line 1 identifies the session, line 2 separates parallel tabs of one project.
    fn badge(&self) -> String {
        if self.status == Status::Ended {
            return String::new();
        }

        let mut badge = String::new();
        if !self.status.icon().is_empty() {
            badge.push_str(self.status.icon());
            badge.push(' ');
        }
        badge.push_str(&self.project);
        if let Some(rank) = &self.rank {
            let _ = write!(badge, " {}/{}", rank.position, rank.total);
        }
        // main/master is left out: it is the same in every tab and so tells them
        // apart from nothing. `user.klaudeBranch` still holds the real value.
        if git::is_notable(&self.head) {
            badge.push('\n');
            badge.push_str(&self.head);
        }
        badge
    }

    /// Assembles one pty write worth of escape sequences.
    fn render(&self) -> String {
        let mut out = String::new();

        // The variables are always set: they also work in the status bar and
        // the tab title.
        out.push_str(&iterm::user_var("klaudeProject", &self.project));
        out.push_str(&iterm::user_var("klaudeBranch", &self.head));
        out.push_str(&iterm::user_var("klaudeStatus", self.status.label()));
        out.push_str(&iterm::user_var("klaudeIcon", self.status.icon()));
        if let Some(id) = &self.session_id {
            out.push_str(&iterm::user_var("klaudeSession", id));
        }

        if !disabled("KLAUDE_ITERM2_NO_BADGE") {
            out.push_str(&match std::env::var("KLAUDE_ITERM2_BADGE") {
                Ok(custom) => iterm::badge_format(&custom),
                Err(_) => iterm::badge(&iterm::pad_to(&self.badge(), badge_scale())),
            });
        }

        // The title is not set for an ended session: the shell stays in the tab
        // and gets to decide what it says.
        if self.status != Status::Ended && !disabled("KLAUDE_ITERM2_NO_TAB_TITLE") {
            out.push_str(&iterm::tab_title(&self.title()));
        }

        if !disabled("KLAUDE_ITERM2_NO_TAB_COLOR") {
            out.push_str(&match self.status.tab_color() {
                TabColor::Set(color) => iterm::tab_color(color),
                TabColor::Reset => iterm::reset_tab_color(),
                TabColor::Leave => String::new(),
            });
        }

        out
    }
}

/// Reads the hook event on stdin and updates the tab accordingly.
fn run_hook() {
    if disabled("KLAUDE_ITERM2_DISABLE") {
        log("skipped: KLAUDE_ITERM2_DISABLE");
        return;
    }

    let mut input = String::new();
    if std::io::stdin().read_to_string(&mut input).is_err() {
        log("stdin was not readable");
        return;
    }
    let Ok(event) = serde_json::from_str::<serde_json::Value>(&input) else {
        log(&format!("JSON did not parse: {input}"));
        return;
    };

    let name = event["hook_event_name"].as_str().unwrap_or_default();
    let notification = event["notification_type"].as_str();
    let Some(status) = Status::from_hook(name, notification) else {
        log(&format!("{name}: does not affect the state"));
        return;
    };
    let Some(terminal) = proc::session_terminal() else {
        log(&format!("{name}: no terminal found in the process tree"));
        return;
    };
    log(&format!("{name} -> {} ({})", status.label(), terminal.tty));

    if status == Status::Ended {
        registry::forget(terminal.pid);
    }

    let cwd = event["cwd"]
        .as_str()
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();

    let mut tab = Tab::new(status, &cwd).with_session_id(event["session_id"].as_str());
    if status != Status::Ended {
        tab = tab.with_rank(terminal.pid);
    }

    emit(&terminal.tty, &tab.render());
}

/// Marks every running session at once.
///
/// Hooks are read when a session starts, so tabs already open at install time
/// do not get them without a restart. This writes the badge straight into each
/// session's pty. The tab color is left alone: those sessions never update it,
/// so the color would freeze in whatever state they happened to be in.
fn adopt() -> i32 {
    let sessions = proc::claude_sessions();
    if sessions.is_empty() {
        eprintln!("No running Claude Code sessions found.");
        return 1;
    }

    // The first pass registers every session, the second computes the positions
    // with the full picture.
    let tabs: Vec<Tab> = sessions
        .iter()
        .map(|session| Tab::new(Status::Adopted, &session.cwd).with_rank(session.pid))
        .collect();

    let own = proc::session_terminal();
    for (session, tab) in sessions.iter().zip(tabs) {
        let tab = tab.with_rank(session.pid);
        emit(&session.tty, &tab.render());

        let here = if own.as_ref().is_some_and(|own| own.tty == session.tty) {
            " <- this tab"
        } else {
            ""
        };
        println!("{}  pid {:>6}  {}{here}", session.tty, session.pid, session.cwd.display());
    }

    eprintln!(
        "\nMarked {} session(s). The tab color follows only after a session is restarted.",
        sessions.len()
    );
    0
}

/// Draws the tab in the given state from the current directory. Testing only.
fn preview(args: &[String]) {
    let status = match args.first().map(String::as_str) {
        Some("starting") => Status::Starting,
        Some("working") => Status::Working,
        Some("needs-input") => Status::NeedsInput,
        Some("ended") => Status::Ended,
        Some("adopted") => Status::Adopted,
        _ => Status::Idle,
    };

    let Some(terminal) = proc::session_terminal() else {
        return;
    };
    let cwd = std::env::current_dir().unwrap_or_default();
    emit(&terminal.tty, &Tab::new(status, &cwd).with_rank(terminal.pid).render());
}

/// Puts the tab back the way it was before installation.
fn clear() {
    let Some(terminal) = proc::session_terminal() else {
        return;
    };
    registry::forget(terminal.pid);
    emit(&terminal.tty, &format!("{}{}", iterm::badge(""), iterm::reset_tab_color()));
}

/// The first block of the session UUID is enough to tell tabs apart.
fn short_id(id: &str) -> &str {
    id.split('-').next().unwrap_or(id)
}

/// How many lines to spread the badge over. A higher value shrinks the font.
///
/// The default of 3 is roughly a third of the profile's default size, which is
/// needlessly dominant at full size.
fn badge_scale() -> usize {
    const DEFAULT: usize = 3;
    const MAX: usize = 8;

    std::env::var("KLAUDE_ITERM2_BADGE_SCALE")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .map_or(DEFAULT, |scale| scale.clamp(1, MAX))
}

/// Writes into the session's pty. Failure is silent: without iTerm2 or a
/// terminal, the hook is supposed to go unnoticed.
fn emit(tty: &str, payload: &str) {
    if let Ok(mut pty) = std::fs::OpenOptions::new().write(true).open(tty) {
        let _ = pty.write_all(payload.as_bytes());
    }
}

fn disabled(variable: &str) -> bool {
    matches!(std::env::var(variable).as_deref(), Ok("1" | "true"))
}

/// Appends a line to the `KLAUDE_ITERM2_LOG` file, if the variable is set.
///
/// The hook cannot report its problems on stdout or stderr, so this is the only
/// way to see why a tab is not updating.
fn log(message: &str) {
    let Ok(path) = std::env::var("KLAUDE_ITERM2_LOG") else {
        return;
    };
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "[{}] {message}", std::process::id());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Tab that never touches the registry, so tests do not depend on tmp state.
    fn tab(status: Status, project: &str, head: &str) -> Tab {
        Tab {
            status,
            project: project.to_owned(),
            head: head.to_owned(),
            rank: None,
            session_id: None,
        }
    }

    #[test]
    fn badge_shows_icon_project_and_branch() {
        let out = tab(Status::Working, "klaude-iterm2", "feature/badge").badge();
        assert_eq!(out, "● klaude-iterm2\nfeature/badge");
    }

    #[test]
    fn badge_omits_missing_branch() {
        assert_eq!(tab(Status::Idle, "notes", "").badge(), "✓ notes");
    }

    #[test]
    fn badge_omits_default_branch() {
        // main/master is the same in every tab, so it is pure noise.
        assert_eq!(tab(Status::Idle, "notes", "main").badge(), "✓ notes");
        assert_eq!(tab(Status::Idle, "notes", "master").badge(), "✓ notes");
    }

    #[test]
    fn adopted_badge_has_no_status_icon() {
        assert_eq!(tab(Status::Adopted, "notes", "wip").badge(), "notes\nwip");
    }

    #[test]
    fn ended_session_clears_the_badge() {
        assert!(tab(Status::Ended, "notes", "main").badge().is_empty());
    }

    #[test]
    fn title_is_just_the_project() {
        // The state is left out of the title: the tab color says it.
        assert_eq!(tab(Status::Working, "assembly", "feature/x").title(), "assembly");
    }

    #[test]
    fn title_numbers_parallel_sessions() {
        let mut duplicate = tab(Status::Working, "assembly", "main");
        duplicate.rank = Some(Rank { position: 1, total: 2 });
        assert_eq!(duplicate.title(), "assembly 1/2");
    }

    #[test]
    fn render_sets_the_tab_title() {
        assert!(tab(Status::Working, "assembly", "").render().contains("\x1b]1;assembly\x07"));
    }

    #[test]
    fn ended_session_leaves_the_title_alone() {
        // The shell stays in the tab and gets to decide the title.
        assert!(!tab(Status::Ended, "assembly", "").render().contains("\x1b]1;"));
    }

    #[test]
    fn parallel_sessions_are_numbered() {
        let mut duplicate = tab(Status::Working, "assembly", "main");
        duplicate.rank = Some(Rank { position: 2, total: 3 });
        assert_eq!(duplicate.badge(), "● assembly 2/3");
    }

    #[test]
    fn session_id_is_shortened_to_first_block() {
        assert_eq!(short_id("caf4c151-0966-4b41-a565-04b455534b1a"), "caf4c151");
    }

    #[test]
    fn render_emits_badge_and_tab_color() {
        let out = tab(Status::Working, "notes", "main").render();
        assert!(out.contains("SetBadgeFormat="));
        assert!(out.contains("6;1;bg;red;brightness;38"));
        assert!(out.contains("SetUserVar=klaudeStatus="));
    }

    #[test]
    fn ended_session_resets_tab_color() {
        assert!(tab(Status::Ended, "notes", "main").render().contains("6;1;bg;*;default"));
    }

    #[test]
    fn adopted_session_leaves_tab_color_untouched() {
        let out = tab(Status::Adopted, "notes", "main").render();
        assert!(out.contains("SetBadgeFormat="));
        assert!(!out.contains("6;1;bg"), "adopt must not touch the tab color");
    }

    #[test]
    fn tab_reads_project_and_branch_from_path() {
        let tab = Tab::new(Status::Idle, Path::new("/tmp"));
        assert_eq!(tab.project, "tmp");
        assert!(tab.rank.is_none());
    }
}
