# klaude-iterm2

- Purpose: tell ten parallel Claude Code tabs apart in iTerm2.
- Means: an iTerm2 badge overlay (the project) and the tab background color
  (the session state).
- Language: Rust. No runtime dependencies, the binary stands alone.
- The hook may take at most a few milliseconds: it runs on every turn.
  - Current cost 2.6 ms. No `git` subprocess, no `ps` calls, no process
    listing in the hook.
- The `hook` command must **never** write to stdout: the stdout of the
  `SessionStart` and `UserPromptSubmit` hooks goes into Claude's context.
- The `hook` command always returns 0. Exit 2 would block the user's prompt.
- Escape sequences are written into the session's pty (`/dev/ttysNNN`), not to
  stdout.
- Keep the badge short. An extra line only if it tells the tab apart from the
  others: branch only when it is not `main`/`master`, numbering only for
  duplicates.
- Badge font size is a profile setting, not an escape sequence. It is adjusted
  by adding invisible lines (`KLAUDE_ITERM2_BADGE_SCALE`, default 3), because
  iTerm2 scales the badge to fit its height limit.
- Do not switch the session profile (`SetProfile`): it resets the badge format.
- `adopt` does not color tabs: hookless sessions never update the color, so it
  would freeze and lie.
- Claude Code is detected by path (`/claude/`), not by process name: the
  kernel's `pbi_comm` is a version number such as `2.1.226`.
- `install` edits the user's `~/.claude/settings.json`: surgically, backup
  first, and only entries containing the string `klaude-iterm2` are removed.

Docs: [docs/install.md](docs/install.md),
[docs/architecture.md](docs/architecture.md),
[docs/customization.md](docs/customization.md).
