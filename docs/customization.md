# Customization

## Environment variables

The variables are read when the hook runs, so they have to be set in the shell
that starts `claude` (e.g. in `~/.zshrc`).

| Variable | Effect |
|---|---|
| `KLAUDE_ITERM2_DISABLE=1` | The hook does nothing |
| `KLAUDE_ITERM2_NO_BADGE=1` | Tab color only |
| `KLAUDE_ITERM2_NO_TAB_COLOR=1` | Does not color the tab |
| `KLAUDE_ITERM2_NO_TAB_TITLE=1` | Leaves the tab title to Claude Code |
| `KLAUDE_ITERM2_BADGE=<format>` | Custom badge format |
| `KLAUDE_ITERM2_BADGE_SCALE=<1-8>` | Badge size, default 3 |
| `KLAUDE_ITERM2_LOG=<path>` | Appends hook events to a log file |

## Badge size

Badge font size is an iTerm2 profile setting with no escape sequence. At the
profile default the badge takes 20 % of the session height, which is roughly
two centimeters and dominates the screen.

`KLAUDE_ITERM2_BADGE_SCALE` works around that: iTerm2 scales the badge to fit
its height limit, so adding invisible lines underneath shrinks the font
proportionally. The default of 3 means a third of the profile's size.

```sh
export KLAUDE_ITERM2_BADGE_SCALE=4   # smaller
export KLAUDE_ITERM2_BADGE_SCALE=2   # bigger
export KLAUDE_ITERM2_BADGE_SCALE=1   # the profile's own size
```

The change shows up in new sessions. For ones already open:
`klaude-iterm2 adopt`.

A permanent size can instead be set in the profile:
*Settings > Profiles > General > Badge > Edit…*, in which case `SCALE` can stay
at 1.

## A custom badge format

The default badge is short:

```
● klaude-iterm2
```

The branch appears on a second line only when it is not `main` or `master`, and
the numbering (`1/2`) only when the same project is open in several tabs:

```
● agentz 2/2
feature/badge
```

If you want the branch always visible, write your own format:

```sh
export KLAUDE_ITERM2_BADGE='\(user.klaudeIcon) \(user.klaudeProject)\n\(user.klaudeBranch)'
```

`KLAUDE_ITERM2_BADGE` is an iTerm2 interpolated string, so it can reference any
session variable. This tool sets the following:

| Variable | Contents |
|---|---|
| `user.klaudeProject` | Name of the repository root or the working directory |
| `user.klaudeBranch` | Branch name, or a short SHA when HEAD is detached |
| `user.klaudeStatus` | `starting`, `working`, `needs-input`, `idle`, `ended` |
| `user.klaudeIcon` | `○`, `●`, `▲`, `✓`, `·` |
| `user.klaudeSession` | The first block of the session UUID |

Examples:

```sh
# Single line, no branch
export KLAUDE_ITERM2_BADGE='\(user.klaudeIcon) \(user.klaudeProject)'

# Project and session id, for when one project has many tabs
export KLAUDE_ITERM2_BADGE='\(user.klaudeProject)\n\(user.klaudeSession)'

# Mixed with iTerm2's own variables
export KLAUDE_ITERM2_BADGE='\(user.klaudeProject)\n\(session.name)'
```

Use single quotes: otherwise the backslash goes to the shell.

## The same information in the status bar

The variables also work in iTerm2's status bar, which lets you turn the badge
off entirely (`KLAUDE_ITERM2_NO_BADGE=1`).

*Settings > Profiles > Session > Status bar enabled > Configure Status Bar*,
drag an **Interpolated String** component into the bar and give it the value:

```
\(user.klaudeIcon) \(user.klaudeProject) \(user.klaudeBranch)
```

## Badge appearance

Badge font and size: *Settings > Profiles > General > Badge > Edit…*
Badge color: *Settings > Profiles > Colors > Badge*.

If the badge covers content, reduce the font size or lower the opacity in the
same place. The badge is anchored to the top-right corner, and its position can
be adjusted with the margins in the Edit dialog.

## State colors

The colors live in `src/status.rs`, in `Status::tab_color`. The values are RGB
triples from 0 to 255:

```rust
Self::Starting   => TabColor::Set((70, 72, 84)),     // grey
Self::Working    => TabColor::Set((38, 96, 186)),    // blue
Self::NeedsInput => TabColor::Set((198, 118, 22)),   // orange
Self::Idle       => TabColor::Set((34, 126, 72)),    // green
Self::Ended      => TabColor::Reset,                 // profile default
```

The shades are mid-saturation on purpose, because iTerm2 colors the entire tab
chrome and bright colors are distracting in a dark theme. After a change, run
`cargo install --path .`; `settings.json` needs no change as long as the
binary's path stays the same.

## Testing the states

```sh
klaude-iterm2 preview working
klaude-iterm2 preview needs-input
klaude-iterm2 preview idle
klaude-iterm2 clear
```
