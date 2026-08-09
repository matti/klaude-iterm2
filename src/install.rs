//! Installing the hooks into `~/.claude/settings.json`.
//!
//! That file usually holds hooks of your own, so the edit is surgical: only
//! this binary's own entries are added and removed, everything else is left
//! untouched.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

/// The events that reveal the state of a session. Tool-level hooks are left
/// out: they would fire dozens of times per turn without adding information.
const EVENTS: [&str; 5] =
    ["SessionStart", "UserPromptSubmit", "Notification", "Stop", "SessionEnd"];

/// Identifies this tool's own entries in the settings file.
const MARKER: &str = "klaude-iterm2";

pub fn install(dry_run: bool) -> i32 {
    let path = settings_path();
    let mut settings = match read_settings(&path) {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("klaude-iterm2: cannot read {}: {error}", path.display());
            return 1;
        }
    };

    let Ok(binary) = std::env::current_exe() else {
        eprintln!("klaude-iterm2: could not determine the path of this binary");
        return 1;
    };
    let command = format!("{} hook", binary.display());

    remove_own_entries(&mut settings);
    add_own_entries(&mut settings, &command);

    let rendered = match serde_json::to_string_pretty(&settings) {
        Ok(rendered) => rendered + "\n",
        Err(error) => {
            eprintln!("klaude-iterm2: could not serialize the settings: {error}");
            return 1;
        }
    };

    if dry_run {
        println!("{rendered}");
        eprintln!("(--dry-run: nothing was written)");
        return 0;
    }

    if path.exists()
        && let Err(error) = backup(&path)
    {
        eprintln!("klaude-iterm2: backup failed: {error}");
        return 1;
    }

    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(error) = std::fs::write(&path, rendered) {
        eprintln!("klaude-iterm2: write failed: {error}");
        return 1;
    }

    eprintln!("Hooks installed: {}", path.display());
    eprintln!("Events: {}", EVENTS.join(", "));
    eprintln!("New sessions pick them up right away; already open ones after a restart.");
    0
}

pub fn uninstall() -> i32 {
    let path = settings_path();
    let mut settings = match read_settings(&path) {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("klaude-iterm2: cannot read {}: {error}", path.display());
            return 1;
        }
    };

    remove_own_entries(&mut settings);

    let rendered = match serde_json::to_string_pretty(&settings) {
        Ok(rendered) => rendered + "\n",
        Err(error) => {
            eprintln!("klaude-iterm2: could not serialize the settings: {error}");
            return 1;
        }
    };

    if let Err(error) = backup(&path).and_then(|()| std::fs::write(&path, rendered)) {
        eprintln!("klaude-iterm2: write failed: {error}");
        return 1;
    }

    eprintln!("Hooks removed: {}", path.display());
    0
}

/// `$CLAUDE_CONFIG_DIR/settings.json`, `~/.claude/settings.json` by default.
fn settings_path() -> PathBuf {
    let dir =
        std::env::var("CLAUDE_CONFIG_DIR").map_or_else(|_| home().join(".claude"), PathBuf::from);
    dir.join("settings.json")
}

fn home() -> PathBuf {
    std::env::var("HOME").map_or_else(|_| PathBuf::from("."), PathBuf::from)
}

/// A missing file is an empty settings object, not an error.
fn read_settings(path: &PathBuf) -> Result<Value, String> {
    if !path.exists() {
        return Ok(json!({}));
    }
    let contents = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    if contents.trim().is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(&contents).map_err(|error| error.to_string())
}

fn backup(path: &PathBuf) -> Result<(), std::io::Error> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs());
    std::fs::copy(path, path.with_extension(format!("json.bak-{stamp}")))?;
    Ok(())
}

/// Removes this tool's hook entries and prunes the structures left empty.
fn remove_own_entries(settings: &mut Value) {
    let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else {
        return;
    };

    for groups in hooks.values_mut() {
        let Some(groups) = groups.as_array_mut() else {
            continue;
        };
        for group in groups.iter_mut() {
            if let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) {
                handlers.retain(|handler| !is_own(handler));
            }
        }
        // A group whose only handler was ours must not be left behind empty.
        groups.retain(|group| {
            group.get("hooks").and_then(Value::as_array).is_none_or(|handlers| !handlers.is_empty())
        });
    }

    hooks.retain(|_, groups| groups.as_array().is_none_or(|groups| !groups.is_empty()));

    if settings["hooks"].as_object().is_some_and(serde_json::Map::is_empty) {
        settings.as_object_mut().map(|settings| settings.remove("hooks"));
    }
}

fn is_own(handler: &Value) -> bool {
    handler["command"].as_str().is_some_and(|command| command.contains(MARKER))
}

fn add_own_entries(settings: &mut Value, command: &str) {
    if !settings["hooks"].is_object() {
        settings["hooks"] = json!({});
    }

    for event in EVENTS {
        if !settings["hooks"][event].is_array() {
            settings["hooks"][event] = json!([]);
        }
        settings["hooks"][event].as_array_mut().expect("just ensured to be an array").push(json!({
            "hooks": [{ "type": "command", "command": command, "timeout": 5 }]
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_preserves_existing_hooks() {
        let mut settings = json!({
            "model": "opus",
            "hooks": { "Stop": [{ "hooks": [{ "type": "agent", "prompt": "review" }] }] }
        });

        remove_own_entries(&mut settings);
        add_own_entries(&mut settings, "/bin/klaude-iterm2 hook");

        let stop = settings["hooks"]["Stop"].as_array().unwrap();
        assert_eq!(stop.len(), 2, "an existing Stop hook survives alongside ours");
        assert_eq!(stop[0]["hooks"][0]["type"], "agent");
        assert_eq!(settings["model"], "opus");
    }

    #[test]
    fn install_is_idempotent() {
        let mut settings = json!({});
        for _ in 0..3 {
            remove_own_entries(&mut settings);
            add_own_entries(&mut settings, "/bin/klaude-iterm2 hook");
        }
        assert_eq!(settings["hooks"]["Stop"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn uninstall_restores_original_shape() {
        let original = json!({
            "hooks": { "Stop": [{ "hooks": [{ "type": "agent", "prompt": "review" }] }] }
        });

        let mut settings = original.clone();
        add_own_entries(&mut settings, "/bin/klaude-iterm2 hook");
        remove_own_entries(&mut settings);

        assert_eq!(settings, original);
    }

    #[test]
    fn uninstall_drops_hooks_key_when_nothing_remains() {
        let mut settings = json!({ "model": "opus" });
        add_own_entries(&mut settings, "/bin/klaude-iterm2 hook");
        remove_own_entries(&mut settings);
        assert_eq!(settings, json!({ "model": "opus" }));
    }
}
