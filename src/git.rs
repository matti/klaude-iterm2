//! Repository detection without spawning `git`.
//!
//! The hook runs on every turn, so a ~10 ms subprocess call would be pure
//! latency. Everything needed is in `.git/HEAD`.

use std::path::{Path, PathBuf};

pub struct Repo {
    /// The root of the working tree.
    pub root: PathBuf,
    /// The branch name, or a short SHA when HEAD is detached.
    pub head: Option<String>,
}

/// Branches that say nothing about a tab: nearly every repo sits on one, so
/// showing them is pure repetition.
const DEFAULT_BRANCHES: [&str; 2] = ["main", "master"];

/// Does this branch tell this tab apart from the others?
pub fn is_notable(head: &str) -> bool {
    !head.is_empty() && !DEFAULT_BRANCHES.contains(&head)
}

/// Finds the repository by walking up the directory tree.
pub fn discover(start: &Path) -> Option<Repo> {
    for root in start.ancestors() {
        let dot_git = root.join(".git");
        if !dot_git.exists() {
            continue;
        }
        // In a worktree or a submodule, `.git` is a file pointing elsewhere.
        let git_dir = if dot_git.is_dir() { dot_git } else { linked_git_dir(&dot_git, root)? };
        return Some(Repo { root: root.to_path_buf(), head: read_head(&git_dir) });
    }
    None
}

/// Reads the `gitdir: <path>` pointer out of a `.git` file.
fn linked_git_dir(dot_git: &Path, root: &Path) -> Option<PathBuf> {
    let contents = std::fs::read_to_string(dot_git).ok()?;
    let target = contents.strip_prefix("gitdir:")?.trim();
    let path = PathBuf::from(target);
    Some(if path.is_absolute() { path } else { root.join(path) })
}

/// `ref: refs/heads/main` -> `main`, otherwise a shortened SHA.
fn read_head(git_dir: &Path) -> Option<String> {
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();

    match head.strip_prefix("ref:") {
        Some(reference) => {
            reference.trim().rsplit('/').next().filter(|name| !name.is_empty()).map(str::to_owned)
        }
        None => head.get(..7).map(str::to_owned),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a temporary repo with the given HEAD contents.
    fn fixture(name: &str, head: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("klaude-iterm2-test-{name}"));
        let git_dir = root.join(".git");
        std::fs::create_dir_all(&git_dir).unwrap();
        std::fs::write(git_dir.join("HEAD"), head).unwrap();
        root
    }

    #[test]
    fn reads_branch_from_symbolic_head() {
        let root = fixture("branch", "ref: refs/heads/feature/badge\n");
        let repo = discover(&root).unwrap();
        assert_eq!(repo.head.as_deref(), Some("badge"));
        assert_eq!(repo.root, root);
    }

    #[test]
    fn shortens_detached_head() {
        let root = fixture("detached", "1234567890abcdef1234567890abcdef12345678\n");
        assert_eq!(discover(&root).unwrap().head.as_deref(), Some("1234567"));
    }

    #[test]
    fn discovers_from_subdirectory() {
        let root = fixture("nested", "ref: refs/heads/main\n");
        let nested = root.join("src/deep");
        std::fs::create_dir_all(&nested).unwrap();
        let repo = discover(&nested).unwrap();
        assert_eq!(repo.root, root);
        assert_eq!(repo.head.as_deref(), Some("main"));
    }

    #[test]
    fn returns_none_outside_a_repository() {
        let plain = std::env::temp_dir().join("klaude-iterm2-test-plain/a/b");
        std::fs::create_dir_all(&plain).unwrap();
        // /tmp itself is not a repo, so the walk reaches the root empty-handed.
        assert!(discover(&plain).is_none());
    }
}
