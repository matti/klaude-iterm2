# Installation

## Requirements

- macOS and iTerm2 (tested with 3.6.11)
- A Rust toolchain to build with (`cargo`), 1.88 or newer

At run time the binary needs nothing: it is statically linked against its own
dependencies and uses only the system libc.

## Getting started

```sh
cargo install --path .     # -> ~/.cargo/bin/klaude-iterm2
klaude-iterm2 install
```

`install` writes the hooks into `~/.claude/settings.json` (or
`$CLAUDE_CONFIG_DIR/settings.json` if that variable is set).

Put the binary in a permanent location **before** running `install`: the hook
records the binary's absolute path as it is at that moment. If you run
`install` straight out of `target/release/`, a `cargo clean` breaks the hooks.

### What goes into settings.json

One entry is added for each of the five events:

```json
{
  "hooks": [
    { "type": "command", "command": "/Users/<you>/.cargo/bin/klaude-iterm2 hook", "timeout": 5 }
  ]
}
```

Events: `SessionStart`, `UserPromptSubmit`, `Notification`, `Stop`, `SessionEnd`.

Tool-level hooks (`PreToolUse`, `PostToolUse`) are not used. They would fire
dozens of times per turn without saying anything new about the session.

### Safety with regard to your existing hooks

- The edit is additive: our entries go in **alongside** existing ones, in the
  same event array. Your own `Stop` hook, for instance, survives.
- A backup is taken before writing: `settings.json.bak-<unix-time>`.
- Key order is preserved (via `serde_json`'s `preserve_order`).
- `install` is idempotent: it first removes its own old entries and adds them
  back, so running it twice produces no duplicates.
- Review the change up front: `klaude-iterm2 install --dry-run`.

## Adopting sessions that are already open

Hooks are read when a session starts, so tabs that are already open do not get
them before a restart. `adopt` marks them right away:

```sh
klaude-iterm2 adopt
```

The command finds every Claude Code process of this user that has a terminal
and writes the badge straight into each session's pty.

`adopt` does **not** color the tabs. Those sessions run no hooks, so the color
would freeze in whatever state they happened to be in at the moment they were
marked, and lie from there on. The badge tells you the project, which is the
piece needed to tell tabs apart. Color follows once the session is restarted.

Detection goes by the executable's path (`/claude/`), because Claude Code
installs into a versioned path such as
`~/.local/share/claude/versions/2.1.226`. The kernel's process name is
therefore a version number rather than the program name.

## Removal

```sh
klaude-iterm2 uninstall     # removes the hooks, takes a backup
klaude-iterm2 clear         # removes the badge and tab color from this tab
```

`uninstall` only removes entries whose command contains `klaude-iterm2`, and
prunes the structures left empty.

## Troubleshooting

**The badge does not show up.** Check iTerm2: *Settings > Profiles > General >
Badge*. The font size may be zero or the badge color transparent (*Settings >
Profiles > Colors > Badge*). Test it directly:

```sh
printf "\033]1337;SetBadgeFormat=%s\007" "$(printf 'TEST' | base64)"
```

**The tab color does not change.** iTerm2 does not color the tab chrome in
some layouts when macOS is set to the "Graphite" accent color or a minimal
theme is in use. Check *Settings > Appearance > Theme*; "Minimal" and "Compact"
render the tab color differently from "Regular".

**Nothing happens at all.** The hook cannot report problems on stdout or
stderr, so use the log:

```sh
KLAUDE_ITERM2_LOG=/tmp/klaude-hook.log claude -p "OK"
cat /tmp/klaude-hook.log
```

A working session produces lines like:

```
[72663] SessionStart -> starting (/dev/ttys016)
[72672] UserPromptSubmit -> working (/dev/ttys016)
[72741] Stop -> idle (/dev/ttys016)
[72854] SessionEnd -> ended (/dev/ttys016)
```

An empty log means Claude Code never called the hook: check that the binary
exists at the path written in `settings.json`. A line saying "no terminal found
in the process tree" means the process is detached from its terminal, for
example started in the background as `(cmd &)`.

**The hook is in the way.** `export KLAUDE_ITERM2_DISABLE=1` turns it off
without uninstalling.
