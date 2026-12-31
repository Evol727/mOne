use crate::{Result, settings, tr};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs, path::Path};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Prefs {
    theme: Theme,
    guided: bool,
    reduced: bool,
    silent: bool,
}
impl Prefs {
    pub fn read(dir: Option<&Path>) -> Self {
        dir.and_then(|d| {
            let path = d.join("desktop-ui.json");
            let meta = path.symlink_metadata().ok()?;
            if !meta.is_file() || meta.len() > 4096 {
                return None;
            }
            serde_json::from_slice(&fs::read(path).ok()?).ok()
        })
        .unwrap_or_default()
    }
    pub fn update(&mut self, dir: Option<&Path>, msg: &Value) -> Result<()> {
        let mut next = self.clone();
        if let Some(v) = msg.get("theme") {
            next.theme = serde_json::from_value(v.clone())?;
        }
        if let Some(v) = msg.get("guided") {
            next.guided = v.as_bool().ok_or("Invalid guide")?;
        }
        if let Some(v) = msg.get("reduced") {
            next.reduced = v.as_bool().ok_or("Invalid motion")?;
        }
        if let Some(v) = msg.get("silent") {
            next.silent = v.as_bool().ok_or("Invalid notification setting")?;
        }
        let dir = dir.ok_or(tr("Settings unavailable.", "设置目录不可用。"))?;
        settings::write_bytes(&dir.join("desktop-ui.json"), &serde_json::to_vec(&next)?)?;
        *self = next;
        Ok(())
    }
}
