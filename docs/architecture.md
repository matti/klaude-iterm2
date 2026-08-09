# Architecture

## The problem

Claude Code sessions look identical in the iTerm2 tab bar. The tab title is
narrow and Claude Code writes it itself, so it cannot be reliably hijacked.
What is needed is a marker that
(a) is visible even when the tab is not in front and
(b) does not fight with Claude Code's own drawing.

iTerm2 offers two mechanisms that fit:

- **Badge**: large semi-transparent text in the top-right corner of the
  session. Visible only in the active session, but it tells you immediately
  which tab is in front of you.
- **Tab background color**: visible in the tab bar for every tab at once.

The badge says *which*, the tab color says *in what state*. Together they
answer both questions without cycling through tabs.

## Escape sequences

All three are documented iTerm2 sequences:

| Purpose | Sequence |
|---|---|
| Badge | `OSC 1337 ; SetBadgeFormat=<base64> ST` |
| Variable | `OSC 1337 ; SetUserVar=<key>=<base64> ST` |
| Tab color | `OSC 6 ; 1 ; bg ; <channel> ; brightness ; <0-255> ST` |
| Color reset | `OSC 6 ; 1 ; bg ; * ; default ST` |

Badge text is an iTerm2 *interpolated string*, where `\(expression)` is
evaluated. A directory name could in principle contain one, so `badge()`
neutralizes sequences starting with `\(`. A user-supplied format
(`KLAUDE_ITERM2_BADGE`) passes through as-is via `badge_format()`.

The same information is also set as session variables (`user.klaudeProject`,
`user.klaudeBranch`, `user.klaudeStatus`, `user.klaudeIcon`,
`user.klaudeSession`). They are usable in the status bar and the tab title
without a badge.

## Locating the pty

This is the only non-obvious part. Claude Code runs hooks **with no
controlling terminal**: `/dev/tty` returns `ENXIO` ("device not configured")
and `tty(1)` says "not a tty". Writing the escape sequence to stdout is not an
option, because Claude Code captures the hook's stdout (and on `SessionStart`
and `UserPromptSubmit` feeds it into its own context).

The fix is to walk up the process tree to the first process that has a tty
device:

```
hook (no tty)  ->  claude (ttys016)  ->  -zsh  ->  login  ->  iTermServer
```

The walk uses `proc_pidinfo(PROC_PIDTBSDINFO)`, which returns both the
`pbi_ppid` and the `e_tdev` field in a single syscall. `devname(3)` turns the
device number into a name, and the result is `/dev/ttysNNN`. The alternative
would have been shelling out to `ps`, which would cost about 10 ms per turn.

The write is one `write` into the opened pty. Escape sequences draw no
characters, so they do not disturb Claude Code's TUI.

## What the badge shows

The value of a badge is that you read it at a glance. Every extra character
eats into that, so by default the badge holds only the project name. Two
additions are made only when they genuinely tell tabs apart:

- **Branch** is left out when it is `main` or `master`. Nearly every repo sits
  on its default branch, so showing it would repeat the same line in every tab.
  The `user.klaudeBranch` variable still always holds the real value.
- **Numbering** (`1/2`, `2/2`) is added only when the same project is open in
  more than one session.

## Numbering parallel sessions

Numbering requires a session to know about the others. Listing every process
(`proc_listpids`) costs about 12 ms, which is too much per turn: it would
quadruple the cost of the hook.

The cheaper structure is a registry in a temp directory,
`$TMPDIR/klaude-iterm2-<uid>/`. Each session writes a file named after the
`claude` process's pid, containing the project name. Reading the directory
costs under a millisecond.

Dead entries are pruned on the same read with a `kill(pid, 0)` check. `EPERM`
counts as alive: the process exists, it just belongs to someone else.

The ordering is pid order. Pids increase monotonically, so it matches start
order and stays stable for as long as the sessions live.

## Speed

The hook runs on every prompt, so its latency sits in the user's immediate
feedback loop.

Measured over 50 runs against a `/usr/bin/true` baseline in the same loop:
**2.6 ms** of real work per run. The rest of the measured time is the shell's
fork/exec cost, which the hook does not pay, because Claude Code starts the
process directly.

Three deliberate choices keep it there:

- **No `git` subprocess.** The branch is read from `.git/HEAD`. Worktrees and
  submodules are handled by following the `gitdir:` pointer.
- **No `ps` calls.** The process tree is read through libproc.
- **No process listing in the hook.** Parallel sessions are found from the
  registry files, not with `proc_listpids`.

## Modules

| File | Responsibility |
|---|---|
| `main.rs` | Commands, reading the hook JSON, assembling the badge |
| `proc.rs` | Locating the session's pty and finding running sessions |
| `registry.rs` | Detecting and numbering parallel sessions |
| `iterm.rs` | Escape sequences and base64 |
| `status.rs` | Hook event → icon and tab color |
| `git.rs` | Repository root and branch by reading files |
| `install.rs` | Editing `settings.json` |

## Sessions that are already running

Hooks are read when a session starts, so tabs open at install time would go
unmarked until a restart. `adopt` finds them with `proc_listpids`, reads each
working directory (`PROC_PIDVNODEPATHINFO`) and writes the badge straight into
their ptys.

Detection goes by the executable's path rather than the process name. Claude
Code installs into a versioned path
(`~/.local/share/claude/versions/2.1.226`), so the kernel's `pbi_comm` is a
version number. The checks run cheapest-first: terminal, owner, path. The
terminal requirement also filters out the Claude desktop app's helper
processes.

These sessions get their own state, `Status::Adopted`, which has no icon and no
tab color. They run no hooks, so a guessed color would freeze permanently and
lie about the session's state. The badge tells you the project, which is the
piece needed to tell tabs apart.

## Error handling

The `hook` command is designed to be invisible when something goes wrong:

- It always returns 0. Exit 2 would block the user's prompt entirely.
- It never writes to stdout.
- If the pty is not found or cannot be opened, it does nothing. That is also
  the right behavior when Claude Code runs somewhere other than iTerm2.
- An unknown or state-irrelevant event is skipped silently.
