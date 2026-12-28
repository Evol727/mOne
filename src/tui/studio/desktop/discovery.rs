//! Local metadata only. Never run --version, load shell profiles or read accounts.
use crate::{Result, tr};
use serde_json::{Value, json};
use std::{
    env,
    path::{Path, PathBuf},
};

const TOOLS: &[(&str, &str, &str)] = &[
    ("claude", "Claude Code", ".claude"),
    ("gemini", "Gemini CLI", ".gemini"),
    ("copilot", "GitHub Copilot CLI", ".copilot"),
    ("cursor-agent", "Cursor Agent", ".cursor"),
    ("codebuddy", "CodeBuddy", ".codebuddy"),
    ("openclaw", "OpenClaw", ".openclaw"),
    ("hermes", "Hermes Agent", ".hermes"),
    ("grok", "Grok CLI", ".grok"),
    ("qwen", "Qwen Code", ".qwen"),
    ("kimi", "Kimi CLI", ".kimi"),
    ("kiro-cli", "Kiro CLI", ".kiro"),
    ("aider", "Aider", ".aider"),
    ("goose", "Goose", ".config/goose"),
    ("pi", "Pi", ".pi/agent"),
    ("opencode", "OpenCode CLI", ".config/opencode"),
    ("codex", "Codex CLI", ".codex"),
];

pub(super) struct Tool {
    pub id: &'static str,
    pub name: &'static str,
    pub executable: PathBuf,
    pub script: Option<PathBuf>,
}

struct Search {
    dirs: Vec<PathBuf>,
    home: Option<PathBuf>,
    root: Option<PathBuf>,
}

fn local(path: &Path) -> bool {
    matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)|std::path::Prefix::VerbatimDisk(_)))
        && path.is_absolute()
}

impl Search {
    fn safe(&self, p: &Path) -> Option<PathBuf> {
        if !local(p) {
            return None;
        }
        let real = p.canonicalize().ok()?;
        if !local(&real) || self.root.as_ref().is_some_and(|r| real.starts_with(r)) {
            return None;
        }
        // Older Windows launchers do not understand verbatim paths. Use a
        // regular drive path only when it resolves to the same file.
        if let Some(short) = real.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
            let path = PathBuf::from(short);
            if path.canonicalize().is_ok_and(|p| p == real) {
                return Some(path);
            }
        }
        Some(real)
    }

    fn add(&mut self, path: PathBuf) {
        if self.dirs.len() >= 128 || path.ends_with("Microsoft/WindowsApps") {
            return;
        }
        if let Some(real) = self.safe(&path) {
            if real.is_dir() && !self.dirs.contains(&real) {
                self.dirs.push(real)
            }
        }
    }

    fn versions(&mut self, root: PathBuf, child: &str) {
        let Some(base) = self.safe(&root) else { return };
        let Ok(entries) = std::fs::read_dir(base) else {
            return;
        };
        let mut dirs = entries
            .take(48)
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
            .collect::<Vec<_>>();
        dirs.sort();
        for version in dirs.into_iter().rev().take(8) {
            self.add(version.join(child))
        }
    }

    fn new(project: Option<&Path>) -> Self {
        let home = env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .filter(|p| local(p));
        let mut s = Self {
            dirs: vec![],
            home,
            root: project.map(|p| p.canonicalize().unwrap_or_else(|_| p.to_owned())),
        };
        if let Some(paths) = env::var_os("PATH") {
            for path in env::split_paths(&paths).take(160) {
                s.add(path)
            }
        }
        for (var, paths) in [
            (
                "USERPROFILE",
                &[
                    ".local/bin",
                    ".claude/local",
                    ".gemini/bin",
                    ".opencode/bin",
                    ".bun/bin",
                    "bin",
                    "scoop/shims",
                    ".volta/bin",
                    ".npm-global/bin",
                    ".yarn/bin",
                    ".cargo/bin",
                    "go/bin",
                    ".grok/bin",
                    ".hermes/venv/Scripts",
                    ".local/share/mise/shims",
                ][..],
            ),
            ("APPDATA", &["npm", "fnm/aliases/default"]),
            (
                "LOCALAPPDATA",
                &[
                    "Programs/claude",
                    "Programs/OpenCode",
                    "Programs/OpenCode/resources",
                    "Programs/nodejs",
                    "pnpm",
                    "pnpm/bin",
                    "Volta/bin",
                    "Yarn/bin",
                    "Microsoft/WinGet/Links",
                    "fnm/aliases/default",
                    "Author Software/nvm/.nodejs",
                ],
            ),
            ("ProgramFiles", &["nodejs", "OpenCode"]),
            ("ProgramData", &["scoop/shims", "chocolatey/bin"]),
            ("NVM_SYMLINK", &[""]),
            ("NVM_HOME", &[".nodejs", ".shim"]),
            ("PNPM_HOME", &["", "bin"]),
            ("VOLTA_HOME", &["bin"]),
            ("BUN_INSTALL", &["bin"]),
            ("NPM_CONFIG_PREFIX", &["", "bin"]),
            ("FNM_DIR", &["aliases/default"]),
        ] {
            if let Some(base) = env::var_os(var).map(PathBuf::from) {
                for child in paths {
                    s.add(base.join(child))
                }
            }
        }
        for (key, rel, bin) in [
            ("NVM_HOME", "", ""),
            ("APPDATA", "nvm", ""),
            ("LOCALAPPDATA", "Author Software/nvm/installs", ""),
            ("LOCALAPPDATA", "fnm/node-versions", "installation"),
            ("USERPROFILE", ".local/share/mise/installs/node", ""),
            ("LOCALAPPDATA", "cursor-agent/versions", ""),
        ] {
            if let Some(root) = env::var_os(key).map(PathBuf::from) {
                s.versions(root.join(rel), bin)
            }
        }
        s
    }

    fn file(&self, dir: &Path, rel: &str) -> Option<PathBuf> {
        let path = dir.join(rel);
        if !path.is_file() {
            return None;
        }
        let file = self.safe(&path)?;
        let expected = path.extension()?;
        (file.is_file() && file.extension()?.eq_ignore_ascii_case(expected)).then_some(file)
    }

    fn find(&self, id: &str) -> Option<Tool> {
        let &(id, name, _) = TOOLS.iter().find(|t| t.0 == id)?;
        if id == "cursor-agent" {
            for (key, suffix) in [
                (
                    "APPDATA",
                    "Cursor/User/globalStorage/anysphere.cursor-agent-worker/agent-cli/.local/share/cursor-agent/versions",
                ),
                ("LOCALAPPDATA", "cursor-agent/versions"),
                ("USERPROFILE", ".local/share/cursor-agent/versions"),
            ] {
                let Some(base) = env::var_os(key)
                    .map(PathBuf::from)
                    .and_then(|b| self.safe(&b.join(suffix)))
                else {
                    continue;
                };
                let Ok(entries) = std::fs::read_dir(base) else {
                    continue;
                };
                let mut versions = entries
                    .take(64)
                    .flatten()
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                    .map(|e| e.path())
                    .collect::<Vec<_>>();
                versions.sort();
                for dir in versions.into_iter().rev() {
                    if self.file(&dir, "cursor-agent.cmd").is_none() {
                        continue;
                    }
                    if let (Some(executable), Some(script)) =
                        (self.file(&dir, "node.exe"), self.file(&dir, "index.js"))
                    {
                        return Some(Tool {
                            id,
                            name,
                            executable,
                            script: Some(script),
                        });
                    }
                }
            }
        }
        let js = match id {
            "claude" => Some("node_modules/@anthropic-ai/claude-code/cli.js"),
            "gemini" => Some("node_modules/@google/gemini-cli/dist/index.js"),
            _ => None,
        };
        for d in &self.dirs {
            if let Some(executable) = self.file(d, &format!("{id}.exe")).or_else(|| {
                if id == "opencode" {
                    self.file(d, "opencode-cli.exe")
                } else {
                    None
                }
            }) {
                return Some(Tool {
                    id,
                    name,
                    executable,
                    script: None,
                });
            }
            if let Some(script) = js.and_then(|rel| self.file(d, rel)) {
                if let Some(executable) = self
                    .file(d, "node.exe")
                    .or_else(|| self.dirs.iter().find_map(|p| self.file(p, "node.exe")))
                {
                    return Some(Tool {
                        id,
                        name,
                        executable,
                        script: Some(script),
                    });
                }
            }
        }
        None
    }

    fn row(&self, id: &str, name: &str, config: &str) -> Value {
        let (status, path, script) = if let Some(tool) = self.find(id) {
            (
                if matches!(id, "claude" | "gemini" | "cursor-agent") {
                    "ready"
                } else {
                    "found"
                },
                Some(tool.executable),
                tool.script,
            )
        } else if let Some(path) = self.dirs.iter().find_map(|d| {
            ["cmd", "ps1", "bat"]
                .iter()
                .find_map(|ext| self.file(d, &format!("{id}.{ext}")))
        }) {
            ("shim", Some(path), None)
        } else if let Some(path) = self
            .home
            .as_ref()
            .and_then(|h| self.safe(&h.join(config)))
            .filter(|p| p.is_dir())
        {
            ("config", Some(path), None)
        } else {
            ("missing", None, None)
        };
        json!({"id":id,"name":name,"path":path,"status":status,"script":script})
    }
}

pub(super) fn catalog(project: Option<&Path>) -> Value {
    let search = Search::new(project);
    Value::Array(
        TOOLS
            .iter()
            .map(|&(id, name, c)| search.row(id, name, c))
            .collect(),
    )
}

pub(super) fn resolve(project: &Path, id: &str) -> Result<Tool> {
    if !matches!(id, "claude" | "gemini" | "cursor-agent") {
        return Err("Unsupported CLI".into());
    }
    Search::new(Some(project))
        .find(id)
        .ok_or_else(|| tr("Agent missing. Scan again.", "未找到助手，请重新检测。").into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn config_shim_native_and_node_are_distinct() {
        let home = crate::demo::create_temp_project("detect").unwrap();
        let project = home.join("project");
        fs::create_dir(&project).unwrap();
        fs::write(project.join("claude.exe"), "untrusted").unwrap();
        let mut s = Search {
            home: Some(home.clone()),
            root: Some(project.canonicalize().unwrap()),
            dirs: vec![],
        };
        s.add(project);
        s.add(PathBuf::from("."));
        assert!(s.dirs.is_empty());
        fs::create_dir(home.join(".claude")).unwrap();
        let status = |s: &Search| s.row("claude", "Claude Code", ".claude")["status"].clone();
        assert_eq!(status(&s), "config");
        s.add(home.clone());
        s.add(home.clone());
        assert_eq!(s.dirs.len(), 1);
        fs::write(home.join("claude.cmd"), "never run").unwrap();
        assert_eq!(status(&s), "shim");
        fs::write(home.join("claude.exe"), "never run").unwrap();
        assert_eq!(status(&s), "ready");
        let js = home.join("node_modules/@google/gemini-cli/dist/index.js");
        fs::create_dir_all(js.parent().unwrap()).unwrap();
        fs::write(&js, "never run").unwrap();
        assert!(s.find("gemini").is_none());
        fs::write(home.join("node.exe"), "never run").unwrap();
        assert_eq!(
            s.find("gemini")
                .unwrap()
                .script
                .unwrap()
                .canonicalize()
                .unwrap(),
            js.canonicalize().unwrap()
        );
        assert!(resolve(&home, "../bad").is_err());
        fs::remove_dir_all(home).unwrap();
    }
}
