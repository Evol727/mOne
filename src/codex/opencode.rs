//! Windows desktop OpenCode integration. Run only the pinned sibling executable.
//! A fresh local session, home and authenticated loopback route live for one turn.
use super::{
    adapter::Route,
    local::{self, Commands},
    provider::{Profile, Wire},
    turn::Reply,
};
use crate::{Result, Task, directory, tr};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io,
    os::windows::{fs::OpenOptionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
    sync::{atomic::AtomicBool, mpsc::SyncSender},
    time::Duration,
};

const SHA256: &str = "eea8f02c886ab2ed94a2b7c67b1bcee03fb63f813c3bfb8492794a475be0865f";

pub(crate) fn path() -> Option<PathBuf> {
    let dir = env::current_exe().ok()?.with_file_name("opencode");
    directory(&dir).ok()?;
    let file = dir.join("opencode.exe");
    file.symlink_metadata().ok()?.is_file().then_some(file)
}

fn lock(exe: &Path) -> Result<File> {
    let changed = tr(
        "Bundled OpenCode changed. Extract a fresh copy of mOne.",
        "内置 OpenCode 已变化，请重新解压 mOne。",
    );
    if path().as_deref() != Some(exe) {
        return Err(changed.into());
    }
    let mut file = File::options().read(true).share_mode(1).open(exe)?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    if format!("{:x}", hash.finalize()) != SHA256 {
        return Err(changed.into());
    }
    Ok(file)
}

fn prepare(exe: &Path, cwd: &Path, profile: &Profile, read_only: bool) -> Result<Commands> {
    let (route, local) = Route::opencode(profile, read_only)?;
    let package = match profile.wire {
        Wire::Chat => "openai-compatible",
        Wire::Messages => "anthropic",
        Wire::Responses => "openai",
    };
    let permissions = [
        "*",
        "read",
        "glob",
        "grep",
        "edit",
        "shell",
        "external_directory",
        "webfetch",
        "websearch",
        "execute",
        "subagent",
        "skill",
        "question",
    ]
    .map(|action| {
        let allow = matches!(action, "read" | "glob" | "grep") || (action == "edit" && !read_only);
        json!({"action":action,"resource":"*","effect":if allow{"allow"}else{"deny"}})
    });
    let config = json!({
        "providers":{"mone":{"name":"mOne","env":["MONE_EPHEMERAL_KEY"],
            "package":format!("@opencode/ai/providers/{package}"),
            "settings":{"baseURL":local.base},"models":{"model":{"name":"model"}}}},
        "permissions":permissions
    });
    let mut exec = Command::new(exe);
    exec.creation_flags(0x08000000)
        .env_clear()
        .current_dir(cwd)
        .args([
            "run",
            "--standalone",
            "--title",
            "mOne",
            "--format",
            "json",
            "--model",
            "mone/model",
        ]);
    let windows = PathBuf::from(env::var_os("SystemRoot").ok_or("Missing SystemRoot")?);
    let system = windows.join("System32");
    exec.env("SystemRoot", &windows)
        .env("WINDIR", &windows)
        .env("COMSPEC", system.join("cmd.exe"))
        .env("PATH", &system);
    // Keep logs, SQLite, caches and settings outside the imported working tree.
    let root = cwd.with_file_name("session");
    fs::create_dir(&root)?;
    for (name, keys) in [
        ("home", &["USERPROFILE", "HOME"][..]),
        ("local", &["LOCALAPPDATA"]),
        ("app", &["APPDATA"]),
        ("config", &["XDG_CONFIG_HOME"]),
        ("state", &["XDG_STATE_HOME"]),
        ("data", &["XDG_DATA_HOME"]),
        ("cache", &["XDG_CACHE_HOME"]),
        ("tmp", &["TEMP", "TMP"]),
        ("oc", &["OPENCODE_CONFIG_DIR"]),
    ] {
        let dir = root.join(name);
        fs::create_dir(&dir)?;
        for key in keys {
            exec.env(key, &dir);
        }
    }
    for flag in [
        "DISABLE_MODELS_FETCH",
        "DISABLE_AUTOUPDATE",
        "DISABLE_CLAUDE_CODE",
        "CONFIG_PROJECT_DISABLE",
        "FILEWATCHER_DISABLE",
        "DISABLE_FFF",
        "DISABLE_TELEMETRY",
    ] {
        exec.env(format!("OPENCODE_{flag}"), "1");
    }
    exec.env("OPENCODE_DB", root.join("opencode.db"))
        .env("HTTP_PROXY", "http://127.0.0.1:1")
        .env("HTTPS_PROXY", "http://127.0.0.1:1")
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env(
            "MONE_EPHEMERAL_KEY",
            local.credential()?.ok_or("Missing route token")?,
        )
        .env("OPENCODE_CONFIG_CONTENT", config.to_string());
    Ok(Commands {
        login: None,
        exec,
        route: Some(route),
        read_only,
        opencode: true,
    })
}

pub(crate) fn run(
    task: &Task,
    agent: (&Path, &Profile),
    prompt: String,
    timeout: Duration,
    progress: &SyncSender<&'static str>,
    stop: &AtomicBool,
    read_only: bool,
) -> Result<String> {
    let (exe, profile) = agent;
    let _file = lock(exe)?;
    local::exchange(task, prompt, timeout, progress, stop, |cwd| {
        prepare(exe, cwd, profile, read_only)
    })
}

pub(super) fn event(reply: &mut Reply, row: &Value) -> Option<&'static str> {
    let part = &row["part"];
    match row["type"].as_str()? {
        "step_start" => {
            reply.completed = false;
            reply.text.clear();
            Some(tr("OpenCode is working", "OpenCode 正在处理需求"))
        }
        "text" => {
            let room = 12000usize.saturating_sub(reply.text.chars().count());
            reply.text.extend(part["text"].as_str()?.chars().take(room));
            Some(tr("Received a reply", "已收到助手回复"))
        }
        "tool_use" => Some(if part["state"]["status"] != "completed" {
            tr("Tool reported an error", "工具调用未成功")
        } else if matches!(part["tool"].as_str(), Some("write" | "edit")) {
            tr("Edited files in the copy", "已修改临时副本文件")
        } else {
            tr("Inspected project files", "已查看项目文件")
        }),
        "step_finish" if part["reason"] == "stop" => {
            reply.completed = !reply.text.trim().is_empty();
            Some(tr("Turn complete", "本轮执行结束"))
        }
        "retry" | "error" => {
            reply.failed = true;
            Some(tr("OpenCode reported an error", "OpenCode 报告错误"))
        }
        _ => None,
    }
}
