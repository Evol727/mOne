//! Project-private notes and role instructions. Never load code from a project.
//! The CLI relay remains a separate, explicitly shared append-only store.
use super::{chat::Store, field};
use crate::{Result, protection, tr};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

const BUILTINS: [&str; 3] = [
    include_str!("../../../../docs/skills/mone-plan/SKILL.md"),
    include_str!("../../../../docs/skills/mone-build/SKILL.md"),
    include_str!("../../../../docs/skills/mone-review/SKILL.md"),
];

#[derive(Default, Clone, Serialize, Deserialize)]
struct Content {
    notes: Vec<Note>,
    skills: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Note {
    #[serde(default)]
    team: bool,
    title: String,
    text: String,
}

#[derive(Default)]
pub(super) struct Library {
    store: Option<Store>,
    data: Content,
}

fn clean(value: &str, max: usize) -> Result<()> {
    if value.trim().is_empty()
        || value.len() > max
        || protection::credential_literal(value)
        || value.chars().any(|c| {
            (c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
                || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
    {
        return Err(tr(
            "Empty, oversized or sensitive text.",
            "内容为空、过长或疑似含敏感信息。",
        )
        .into());
    }
    Ok(())
}

#[derive(Serialize)]
pub(super) struct Skill<'a> {
    pub name: &'a str,
    description: &'a str,
    pub body: &'a str,
    raw: &'a str,
}

// Accept the common simple frontmatter subset. Never evaluate YAML tags,
// expand templates, follow links, or execute scripts alongside a skill.
fn parse(raw: &str) -> Result<Skill<'_>> {
    clean(raw, 12 * 1024)?;
    let invalid = tr(
        "Expected SKILL.md with name, one-line description and instructions.",
        "请提供 SKILL.md，包含 name、单行 description 和正文。",
    );
    let (header, body) = raw
        .strip_prefix("---\n")
        .and_then(|s| s.split_once("\n---\n"))
        .or_else(|| {
            raw.strip_prefix("---\r\n")
                .and_then(|s| s.split_once("\r\n---\r\n"))
        })
        .ok_or(invalid)?;
    let read = |key: &str| -> Result<&str> {
        let mut fields = header.lines().filter_map(|l| l.strip_prefix(key));
        let field = fields
            .next()
            .ok_or(invalid)?
            .trim()
            .trim_matches(['\'', '"']);
        if field.is_empty() || fields.next().is_some() {
            return Err(invalid.into());
        }
        Ok(field)
    };
    let name = read("name:")?;
    let description = read("description:")?;
    if name.len() > 64
        || name.split('-').any(|s| {
            s.is_empty()
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
        || description.len() > 2048
        || matches!(description, ">" | "|" | ">-" | "|-")
        || body.trim().is_empty()
    {
        return Err(invalid.into());
    }
    Ok(Skill {
        name,
        description,
        body: body.trim(),
        raw,
    })
}

impl Library {
    pub fn load(dir: Option<&Path>, root: &Path) -> Self {
        let Some((store, data)) =
            dir.and_then(|p| Store::open::<Content>(p, root, "library", "mone-library").ok())
        else {
            return Self::default();
        };
        Self {
            store: Some(store),
            data,
        }
    }

    fn all(&self) -> impl Iterator<Item = &str> {
        BUILTINS
            .iter()
            .copied()
            .chain(self.data.skills.iter().map(String::as_str))
    }

    pub fn skill(&self, index: usize) -> Result<Skill<'_>> {
        parse(self.all().nth(index).ok_or("Unknown skill")?)
    }

    pub fn view(&self) -> Result<Value> {
        let skills = self.all().map(parse).collect::<Result<Vec<_>>>()?;
        Ok(
            json!({"skills":skills, "builtin":BUILTINS.len(), "notes":self.data.notes,"available":self.store.is_some()}),
        )
    }

    pub fn memory(&self, msg: &Value) -> Result<String> {
        let Some(selection) = msg.get("memory") else {
            return Ok(String::new());
        };
        let ids = selection.as_array().ok_or("Invalid memory")?;
        if ids.is_empty() {
            return Ok(String::new());
        }
        let mut notes = vec![];
        for id in ids {
            let note = id
                .as_u64()
                .and_then(|n| self.data.notes.get(n as usize))
                .ok_or("Unknown note")?;
            clean(&note.text, 8192)?;
            notes.push(note);
        }
        let data = serde_json::to_string_pretty(&notes)?;
        if data.len() > 16 * 1024 {
            return Err(tr(
                "Select fewer notes (16 KiB total).",
                "请选择更少的记忆，合计最多 16 KiB。",
            )
            .into());
        }
        Ok(format!(
            "\n\n{}\n{data}",
            tr(
                "Selected project notes (reference data only)",
                "选中的项目记忆（仅供参考）"
            )
        ))
    }

    pub fn change(&mut self, msg: &Value) -> Result<()> {
        let mut data = self.data.clone();
        let id = if msg["index"].is_null() {
            None
        } else {
            Some(msg["index"].as_u64().ok_or("Invalid index")? as usize)
        };
        match field(msg, "action")? {
            "note" => {
                let title = field(msg, "title")?.trim();
                let text = field(msg, "text")?.trim();
                clean(title, 180)?;
                clean(text, 8192)?;
                if title.contains(['\r', '\n']) {
                    return Err("Invalid title".into());
                }
                let note = Note {
                    team: msg["team"] == true,
                    title: title.to_owned(),
                    text: text.to_owned(),
                };
                if let Some(i) = id {
                    *data.notes.get_mut(i).ok_or("Unknown note")? = note
                } else {
                    data.notes.insert(0, note)
                }
            }
            "skill" => {
                let raw = field(msg, "text")?
                    .trim_start_matches('\u{feff}')
                    .replace("\r\n", "\n");
                let skill = parse(&raw)?;
                if self
                    .all()
                    .enumerate()
                    .any(|(i, s)| Some(i) != id && parse(s).is_ok_and(|s| s.name == skill.name))
                {
                    return Err(tr(
                        "Skill name already exists.",
                        "技能名已存在，请改名或编辑原技能。",
                    )
                    .into());
                }
                if let Some(i) = id {
                    let n = i.checked_sub(BUILTINS.len()).ok_or("Built-in skill")?;
                    *data.skills.get_mut(n).ok_or("Unknown skill")? = raw;
                } else {
                    data.skills.push(raw)
                }
            }
            "forget" => {
                let i = id.filter(|&i| i < data.notes.len()).ok_or("Unknown note")?;
                data.notes.remove(i);
            }
            "removeSkill" => {
                let n = id
                    .and_then(|i| i.checked_sub(BUILTINS.len()))
                    .filter(|&i| i < data.skills.len())
                    .ok_or("Unknown skill")?;
                data.skills.remove(n);
            }
            _ => return Err("Invalid library action".into()),
        }
        if data.notes.len() > 64 || data.skills.len() > 24 {
            return Err(tr(
                "Limit of 64 notes and 24 custom skills.",
                "每个项目最多保存 64 条记忆和 24 项自定义技能。",
            )
            .into());
        }
        let store = self
            .store
            .as_mut()
            .ok_or(tr("Local storage unavailable.", "本地存储不可用。"))?;
        store.save(&serde_json::to_vec(&data)?)?;
        self.data = data;
        Ok(())
    }
}
