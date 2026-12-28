//! Index file names only. Resolve selected IDs again at review and freeze the
//! exact text inside the consent plan. Never follow a skill's linked files.
use crate::{Result, directory, protection, tr};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
};
const SOURCES: &[(&str, &str, &str, &str)] = &[
    ("login", ".codex", "skills", "AGENTS.md"),
    ("cli:claude", ".claude", "skills", "CLAUDE.md"),
    ("cli:gemini", ".gemini", "skills", "GEMINI.md"),
    ("cli:cursor-agent", ".cursor", "skills", "MEMORY.md"),
    ("cli:cursor-agent", ".cursor", "skills-cursor", ""),
    ("open", ".config/opencode", "skills", "AGENTS.md"),
    ("all", ".agents", "skills", ""),
    ("login", ".codex", "skills/.system", ""),
    ("login", ".codex/memories", "", "MEMORY.md"),
];
struct Resource {
    owner: &'static str,
    id: String,
    kind: &'static str,
    title: String,
    path: PathBuf,
}

fn eligible(path: &Path, project: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    path.symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 12288 && m.file_attributes() & 0x400 == 0)
        && path.canonicalize().is_ok_and(|p| !p.starts_with(project))
        && mone_appcontainer::single_link(path).unwrap_or(false)
}

fn subdirectory(parent: &Path, relative: &str) -> Option<PathBuf> {
    let mut path = parent.to_path_buf();
    if relative.is_empty() {
        return None;
    }
    for part in relative.split('/') {
        path.push(part);
        directory(&path).ok()?;
    }
    Some(path)
}

fn index(root: &Path) -> Vec<Resource> {
    let Some(home) = env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    else {
        return vec![];
    };
    let Ok(project) = root.canonicalize() else {
        return vec![];
    };
    let mut files = Vec::new();
    for (i, &(owner, base, skills, memory)) in SOURCES.iter().enumerate() {
        let Some(folder) = subdirectory(&home, base) else {
            continue;
        };
        if !folder
            .canonicalize()
            .is_ok_and(|p| !p.starts_with(&project))
        {
            continue;
        }
        let path = folder.join(memory);
        if !memory.is_empty() && eligible(&path, &project) {
            files.push(Resource {
                owner,
                id: format!("{i}/memory"),
                kind: "memory",
                title: memory.to_owned(),
                path,
            });
        }
        let Some(dir) = subdirectory(&folder, skills) else {
            continue;
        };
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.take(80).flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.')
                || name.len() > 96
                || name.chars().any(char::is_control)
                || directory(&entry.path()).is_err()
            {
                continue;
            }
            let path = entry.path().join("SKILL.md");
            if eligible(&path, &project) {
                files.push(Resource {
                    owner,
                    id: format!("{i}/skills/{name}"),
                    kind: "skill",
                    title: name,
                    path,
                });
            }
        }
    }
    files.sort_by(|a, b| a.id.cmp(&b.id));
    files
}
pub(super) fn list(root: &Path) -> Value {
    Value::Array(
        index(root)
            .into_iter()
            .map(|r| json!({"owner":r.owner,"id":r.id,"kind":r.kind,"title":r.title}))
            .collect(),
    )
}

pub(super) fn selected(root: &Path, item: &Value) -> Result<String> {
    let Some(list) = item.get("resources") else {
        return Ok(String::new());
    };
    let ids = list.as_array().ok_or("Invalid selection")?;
    if ids.is_empty() {
        return Ok(String::new());
    }
    if ids.len() > 2 {
        return Err("Select at most two resources".into());
    }
    let owner = match &item["model"] {
        Value::Null => "login",
        Value::String(s)
            if matches!(s.as_str(), "cli:claude" | "cli:gemini" | "cli:cursor-agent") =>
        {
            s
        }
        Value::Number(_) => "open",
        _ => return Err("Not a local agent".into()),
    };
    let mut context = String::new();
    let entries = index(root);
    for id in ids {
        let r = entries
            .iter()
            .find(|r| (r.owner == owner || r.owner == "all") && id == &r.id)
            .ok_or(tr("Refresh the agent list.", "技能或记忆已变化，请刷新。"))?;
        let mut text = String::new();
        fs::File::open(&r.path)?
            .take(12289)
            .read_to_string(&mut text)?;
        if text.len() > 12288
            || text.trim().is_empty()
            || text
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
            || protection::credential_literal(&text)
        {
            return Err(tr(
                "Check the selected agent file for size or secrets.",
                "所选文件为空、超过 12 KiB 或疑似包含凭据。",
            )
            .into());
        }
        context.push_str(&format!("\n\n[{} · {}]\n{}", r.kind, r.title, text));
    }
    Ok(context)
}
