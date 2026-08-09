# klaude-iterm2

[![CI](https://github.com/matti/klaude-iterm2/actions/workflows/ci.yml/badge.svg)](https://github.com/matti/klaude-iterm2/actions/workflows/ci.yml)

Marks the iTerm2 tab of every Claude Code session, so ten identical-looking
tabs stop being a guessing game.

![Five Claude Code tabs in iTerm2, each colored by its session state, and a badge naming the active project](docs/preview.svg)

- **Tab title**: the project name. Claude Code sets the title to a description
  of the task at hand, which truncates into something unreadable in a narrow
  tab ("Fix the parse…"). `~/dev/assembly` shows up as `assembly` instead.
- **Badge overlay** in the top-right corner: the project name, larger.
- **Tab color** shows the state, including for tabs that are not in front:

| State | Mark | Tab color | From |
|---|---|---|---|
| Session started | `○` | grey | `SessionStart` |
| Claude is working | `●` | blue | `UserPromptSubmit` |
| Waiting for you | `▲` | orange | `Notification` (permission prompt) |
| Turn finished | `✓` | green | `Stop` |
| Session ended | - | profile default | `SessionEnd` |

In practice: an orange tab is the only one that needs you right now, green ones
are done and blue ones are still chewing.

## What the badge says

```
● assembly          project
```

The badge stays short, because a long badge is as unreadable as no badge at
all. Two extra lines appear only when they actually tell tabs apart:

- **Branch**, if it is not `main` or `master`. The default branch is the same
  in every tab, so showing it would be pure repetition.
- **Numbering** `1/2`, `2/2`, if the same project is open in several tabs.

```
● agentz 2/2
feature/badge
```

## Requirements

macOS, iTerm2 and a Rust toolchain to build with. The binary itself has no
runtime dependencies.

## Install

```sh
git clone https://github.com/matti/klaude-iterm2
cd klaude-iterm2
cargo install --path .
klaude-iterm2 install     # hooks into ~/.claude/settings.json
klaude-iterm2 adopt       # marks already open tabs right away
```

New sessions pick up the hooks immediately. `adopt` marks sessions that are
already running, without a restart. To remove: `klaude-iterm2 uninstall`.

Details: [docs/install.md](docs/install.md).

## Commands

```
klaude-iterm2 hook                 Read a hook JSON event on stdin (Claude Code calls this)
klaude-iterm2 install [--dry-run]  Install the hooks into ~/.claude/settings.json
klaude-iterm2 uninstall            Remove the hooks
klaude-iterm2 adopt                Mark already running sessions
klaude-iterm2 preview [state]      Draw the tab without a hook (for testing)
klaude-iterm2 clear                Remove the badge and restore the tab color
```

## Troubleshooting

The hook cannot write to stdout (Claude Code would read it into its context),
so problems show up in the log:

```sh
KLAUDE_ITERM2_LOG=/tmp/klaude-hook.log claude -p "OK"
cat /tmp/klaude-hook.log
```

## How it works

Claude Code runs hooks with no controlling terminal, so `/dev/tty` will not
open. The binary walks up the process tree (`hook` → `claude`), finds the
session's pty and writes the iTerm2 escape sequences straight into it. One run
costs about 2.6 ms and prints nothing to stdout.

More detail: [docs/architecture.md](docs/architecture.md).

## Customization

Badge contents, colors and font size can be adjusted with environment variables
and iTerm2 profile settings: [docs/customization.md](docs/customization.md).

## License

MIT, see [LICENSE](LICENSE).
