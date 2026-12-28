//! A plugin is a pinned instance of the v1 JSON adapter. Discovery reads
//! metadata only. Neither executable paths nor arguments come from a manifest.
use super::{Adapter, checked_file, fingerprint, folder, valid};
#[cfg(test)]
mod tests;
use crate::{Result, directory, protection, settings, tr};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    protocol: u8,
    name: String,
    version: String,
    roles: Vec<String>,
    sha256: String,
}

pub(super) struct Plugin {
    dir: PathBuf,
    project: PathBuf,
    id: String,
    manifest: Manifest,
    revision: String,
}

fn invalid() -> &'static str {
    tr(
        "Check agent.json, agent.exe and the plugin version.",
        "请检查插件目录里的 agent.json、agent.exe 和协议版本。",
    )
}

fn disabled() -> &'static str {
    tr(
        "Plugin disabled or changed. Check Agent manager.",
        "插件未启用或已变化，请在 Agent 管理中核对。",
    )
}

impl Plugin {
    pub(super) fn read(dir: &Path, project: &Path, id: &str) -> Result<(Self, File)> {
        if !valid(id) || id != id.to_ascii_lowercase() {
            return Err(invalid().into());
        }
        let home = folder(dir, project)?.join(id);
        directory(&home)?;
        if home.canonicalize()?.starts_with(project.canonicalize()?) {
            return Err(invalid().into());
        }
        let mut guard = checked_file(&home.join("agent.json"), 8192)?;
        let mut bytes = Vec::new();
        guard.read_to_end(&mut bytes)?;
        let mut spec: Manifest = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
        if spec.protocol != 1
            || !valid(&spec.version.replace('.', "-"))
            || spec.name.is_empty()
            || spec.name.trim() != spec.name
            || spec.name.chars().count() > 64
            || spec.name.chars().any(|c| {
                c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
            || protection::credential_literal(&spec.name)
            || spec.roles.is_empty()
            || spec.roles.len() > 3
            || spec.roles.iter().enumerate().any(|(i, r)| {
                !matches!(r.as_str(), "plan" | "build" | "review") || spec.roles[..i].contains(r)
            })
            || spec.sha256.len() != 64
            || !spec.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(invalid().into());
        }
        spec.sha256.make_ascii_lowercase();
        checked_file(&home.join("agent.exe"), 512 * 1024 * 1024)?;
        Ok((
            Self {
                dir: dir.into(),
                project: project.into(),
                id: id.into(),
                manifest: spec,
                revision: format!("{:x}", Sha256::digest(&bytes)),
            },
            guard,
        ))
    }

    fn executable(&self) -> PathBuf {
        self.dir
            .join("mone-agents")
            .join(&self.id)
            .join("agent.exe")
    }

    fn permission(&self) -> PathBuf {
        self.dir
            .join("mone-plugin-access")
            .join(format!("{}.txt", self.id))
    }

    fn enabled(&self) -> bool {
        let path = self.permission();
        let mut text = String::new();
        directory(path.parent().unwrap()).is_ok()
            && checked_file(&path, 64)
                .and_then(|mut f| Ok(f.read_to_string(&mut text)?))
                .is_ok()
            && text == self.revision
    }

    pub(super) fn card(&self) -> Value {
        let m = &self.manifest;
        json!({"id":self.id,"version":m.version,"name":m.name,"roles":m.roles,
            "digest":m.sha256,"revision":self.revision,"enabled":self.enabled()})
    }

    pub(super) fn set_enabled(&self, revision: &str, enable: bool) -> Result<()> {
        if revision != self.revision {
            return Err(disabled().into());
        }
        if enable {
            self.verify_exe()?;
        }
        let path = self.permission();
        let parent = path.parent().unwrap();
        fs::create_dir_all(parent)?;
        directory(parent)?;
        if parent
            .canonicalize()?
            .starts_with(self.project.canonicalize()?)
        {
            return Err(invalid().into());
        }
        settings::write_file(&path, if enable { &self.revision } else { "disabled" })
    }

    fn verify_exe(&self) -> Result<()> {
        if fingerprint(&self.executable())?.1 != self.manifest.sha256 {
            return Err(tr(
                "Plugin SHA-256 mismatch.",
                "插件程序与清单中的 SHA-256 不一致。",
            )
            .into());
        }
        Ok(())
    }

    fn require(&self, role: &str) -> Result<()> {
        if !self.enabled() {
            return Err(disabled().into());
        }
        if !self.manifest.roles.iter().any(|r| r == role) {
            return Err(tr("Plugin does not support this role.", "该插件不支持此角色。").into());
        }
        Ok(())
    }

    pub(super) fn guard(&self, role: &str) -> Result<File> {
        let (current, guard) = Self::read(&self.dir, &self.project, &self.id)?;
        if current.revision != self.revision {
            return Err(disabled().into());
        }
        current.require(role)?;
        Ok(guard)
    }
}

impl Adapter {
    pub(in super::super) fn plugin(dir: &Path, root: &Path, id: &str, role: &str) -> Result<Self> {
        let (plugin, _guard) = Plugin::read(dir, root, id)?;
        plugin.require(role)?;
        plugin.verify_exe()?;
        Ok(Self {
            cli: None,
            script: None,
            path: plugin.executable(),
            name: plugin.manifest.name.clone(),
            digest: plugin.manifest.sha256.clone(),
            plugin: Some(Box::new(plugin)),
        })
    }
}
