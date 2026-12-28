//! Explicitly installed, trusted host executables. No project discovery, shell,
//! templated arguments or provider credentials. See docs/agent-adapters.zh-CN.md.
mod plugin;
use crate::{Result, Task, codex::local, directory, sandbox::Checkout, tr};
use plugin::Plugin;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io::{self, Read},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub(super) struct Adapter {
    plugin: Option<Box<Plugin>>,
    cli: Option<&'static str>,
    script: Option<(PathBuf, String)>,
    path: PathBuf,
    pub name: String,
    digest: String,
}

fn valid(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn folder(dir: &Path, project: &Path) -> Result<PathBuf> {
    let path = dir.join("mone-agents");
    directory(dir)?;
    directory(&path)?;
    if path.canonicalize()?.starts_with(project.canonicalize()?) {
        return Err(tr(
            "Adapters must be outside the project.",
            "适配器必须放在项目之外。",
        )
        .into());
    }
    Ok(path)
}

pub(super) fn catalog(dir: Option<&Path>, project: &Path) -> Value {
    let path = dir.map(|d| d.join("mone-agents"));
    let mut known = Vec::new();
    let mut plugins = Vec::new();
    let mut invalid = Vec::new();
    if let Some((dir, list)) = dir.and_then(|d| {
        let list = fs::read_dir(folder(d, project).ok()?).ok()?;
        Some((d, list))
    }) {
        for entry in list.flatten().take(200) {
            let p = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                if let Some(id) = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .filter(|id| valid(id))
                {
                    match Plugin::read(dir, project, id) {
                        Ok((plugin, _)) => plugins.push(plugin.card()),
                        Err(_) => invalid.push(id.to_string()),
                    }
                }
                continue;
            }
            if p.extension().is_some_and(|s| s.eq_ignore_ascii_case("exe"))
                && entry.file_type().is_ok_and(|t| t.is_file())
            {
                if let Some(name) = p.file_stem().and_then(|n| n.to_str()).filter(|s| valid(s)) {
                    known.push(name.to_owned());
                }
            }
        }
    }
    known.sort();
    plugins.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    invalid.sort();
    json!({"path":path,"names":known,"plugins":plugins,"invalid":invalid})
}

pub(super) fn configure(dir: &Path, project: &Path, msg: &Value) -> Result<()> {
    let (plugin, _guard) = Plugin::read(dir, project, super::field(msg, "plugin")?)?;
    plugin.set_enabled(
        super::field(msg, "manifest")?,
        msg["enabled"].as_bool().ok_or("Missing plugin status")?,
    )
}

impl Adapter {
    pub fn local(project: &Path, id: &str) -> Result<Self> {
        let tool = super::discovery::resolve(project, id)?;
        let (_, digest) = fingerprint(&tool.executable)?;
        let script = if let Some(path) = tool.script {
            let (_, hash) = fingerprint(&path)?;
            Some((path, hash))
        } else {
            None
        };
        Ok(Self {
            plugin: None,
            cli: Some(tool.id),
            path: tool.executable,
            name: tool.name.into(),
            script,
            digest,
        })
    }

    pub fn open(dir: &Path, root: &Path, name: &str) -> Result<Self> {
        if !valid(name) {
            return Err("Invalid adapter name".into());
        }
        let path = folder(dir, root)?.join(format!("{name}.exe"));
        let (_, digest) = fingerprint(&path)?;
        Ok(Self {
            plugin: None,
            cli: None,
            script: None,
            path,
            name: name.to_owned(),
            digest,
        })
    }

    pub fn info(&self) -> Value {
        json!({"external":true,"name":self.name,"path":self.path,"digest":self.digest,"cli":self.cli,"script":self.script,
            "plugin":self.plugin.as_ref().map(|p|p.card())})
    }

    pub fn run(
        &self,
        task: &Task,
        role: &str,
        prompt: &str,
        handoff: &Value,
        timeout: Duration,
        stop: &AtomicBool,
    ) -> Result<String> {
        directory(self.path.parent().unwrap())?;
        let _manifest = self.plugin.as_ref().map(|p| p.guard(role)).transpose()?;
        // Keep the verified file open without write or delete sharing until exit.
        let (_guard, digest) = fingerprint(&self.path)?;
        if digest != self.digest {
            return Err(tr(
                "Adapter changed. Review again.",
                "适配器已更换，请重新核对。",
            )
            .into());
        }
        let copy = Checkout::temporary(task)?;
        let stamp = task.created()?;
        let mut cmd = Command::new(&self.path);
        cmd.current_dir(copy.path()).env_clear();
        for k in [
            "SystemRoot",
            "WINDIR",
            "TEMP",
            "TMP",
            "LOCALAPPDATA",
            "APPDATA",
            "USERPROFILE",
            "ProgramData",
        ] {
            if let Some(value) = env::var_os(k) {
                cmd.env(k, value);
            }
        }
        if let Some(system) = env::var_os("SystemRoot") {
            let system = PathBuf::from(system).join("System32");
            let mut paths = vec![system.clone()];
            if self.cli.is_some() {
                paths.push(system.join("WindowsPowerShell/v1.0"));
                if let Some(programs) = env::var_os("ProgramFiles").map(PathBuf::from) {
                    paths.push(programs.join("Git/cmd"));
                    paths.push(programs.join("Git/bin"));
                }
                if let Some(parent) = self.path.parent() {
                    paths.push(parent.to_owned())
                }
                for key in [
                    "COMSPEC",
                    "ProgramFiles",
                    "HOMEDRIVE",
                    "HOMEPATH",
                    "PATHEXT",
                ] {
                    if let Some(value) = env::var_os(key) {
                        cmd.env(key, value);
                    }
                }
            }
            cmd.env("PATH", env::join_paths(paths)?);
        }
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
        let _script_guard = if let Some((path, hash)) = &self.script {
            let (file, current) = fingerprint(path)?;
            if &current != hash {
                return Err(tr("Agent script changed.", "助手脚本已变化，请重新核对。").into());
            }
            cmd.arg(path);
            Some(file)
        } else {
            None
        };
        let build = role == "build";
        let packet = match self.cli {
            Some("cursor-agent") => {
                cmd.env("CURSOR_INVOKED_AS", "cursor-agent.cmd").args([
                    "--print",
                    "--output-format",
                    "json",
                ]);
                if !build {
                    cmd.args(["--mode", if role == "plan" { "plan" } else { "ask" }]);
                }
                prompt.to_owned()
            }
            Some("claude") => {
                cmd.args([
                    "-p",
                    "--output-format",
                    "json",
                    "--no-session-persistence",
                    "--strict-mcp-config",
                    "--setting-sources",
                    "user",
                    "--disable-slash-commands",
                    "--permission-mode",
                    if build { "acceptEdits" } else { "dontAsk" },
                    "--tools",
                    if build {
                        "Read,Glob,Grep,Edit,Write"
                    } else {
                        "Read,Glob,Grep"
                    },
                ]);
                prompt.to_owned()
            }
            Some("gemini") => {
                cmd.args([
                    "--output-format",
                    "json",
                    "--approval-mode",
                    if build { "auto_edit" } else { "plan" },
                ]);
                prompt.to_owned()
            }
            Some(_) => return Err("Unsupported CLI".into()),
            None => json!({"version":1,"role":role,"prompt":prompt,"handoff":handoff}).to_string(),
        };
        let (ok, bytes, _) = local::launch(
            cmd,
            Some(packet),
            |mut pipe| {
                let mut bytes = vec![];
                pipe.by_ref().take(65537).read_to_end(&mut bytes)?;
                io::copy(&mut pipe, &mut io::sink())?;
                Ok(bytes)
            },
            stop,
            Instant::now() + timeout,
        )?;
        let failed = if self.cli.is_some() {
            tr(
                "CLI failed. Check the tool's own login and headless mode.",
                "本机助手调用失败，请检查该工具的登录状态和非交互模式支持。",
            )
        } else {
            tr(
                "Adapter failed or returned an invalid response.",
                "适配器运行失败或返回格式错误。",
            )
        };
        if !ok || bytes.len() > 65536 || stop.load(Ordering::Acquire) {
            return Err(failed.into());
        }
        let result: Value = serde_json::from_slice(&bytes).map_err(|_| failed)?;
        let field = match self.cli {
            Some("cursor-agent") if result["type"] == "result" && result["is_error"] == false => {
                "result"
            }
            Some("claude") if result["is_error"] == false && result["subtype"] == "success" => {
                "result"
            }
            Some("gemini") if result["error"].is_null() => "response",
            None if result["version"] == 1 => "text",
            _ => return Err(failed.into()),
        };
        let text = result[field].as_str().ok_or(failed)?.trim();
        if text.is_empty()
            || text.chars().count() > 12000
            || text
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
            || crate::protection::credential_literal(text)
            || stamp != task.created()?
        {
            return Err(failed.into());
        }
        if role == "build" && !stop.load(Ordering::Acquire) {
            copy.import()?;
        }
        Ok(text.to_owned())
    }
}

fn checked_file(path: &Path, limit: u64) -> Result<File> {
    use std::os::windows::fs::MetadataExt;
    let meta = path.symlink_metadata()?;
    if !meta.is_file()
        || meta.len() > limit
        || meta.file_attributes() & 0x400 != 0
        || !mone_appcontainer::single_link(path)?
    {
        return Err("Invalid adapter file".into());
    }
    let file = File::options()
        .read(true)
        .share_mode(1)
        .custom_flags(0x00200000)
        .open(path)?;
    let current = file.metadata()?;
    if !current.is_file() || current.len() > limit || current.file_attributes() & 0x400 != 0 {
        return Err("Invalid adapter file".into());
    }
    Ok(file)
}

fn fingerprint(path: &Path) -> Result<(File, String)> {
    let mut file = checked_file(path, 512 * 1024 * 1024)?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    Ok((file, format!("{:x}", hash.finalize())))
}
