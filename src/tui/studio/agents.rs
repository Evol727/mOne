//! The approved engine and its execution boundary. Studio callers specify
//! intent. Only this module chooses a model's read-only or writable entry point.
use super::Access;
use crate::{
    Result, Task, agent,
    codex::{self, provider::Profile},
    sandbox::Policy,
    save::Save,
    tr,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::SyncSender,
    },
};

#[derive(Clone, PartialEq)]
pub(super) enum Agent {
    #[cfg(windows)]
    OpenCode(PathBuf, Profile),
    ChatGpt(PathBuf),
    Custom(PathBuf, Profile),
    Isolated(PathBuf),
    Inspect,
    Demo,
}
impl Agent {
    pub(super) fn online(&self) -> bool {
        self.path().is_some()
    }

    pub(super) fn path(&self) -> Option<&PathBuf> {
        match self {
            Self::ChatGpt(p) | Self::Custom(p, _) | Self::Isolated(p) => Some(p),
            #[cfg(windows)]
            Self::OpenCode(p, _) => Some(p),
            Self::Demo | Self::Inspect => None,
        }
    }

    pub(super) fn profile(&self) -> Option<&Profile> {
        match self {
            Self::Custom(_, p) => Some(p),
            #[cfg(windows)]
            Self::OpenCode(_, p) => Some(p),
            _ => None,
        }
    }

    pub(super) fn available(access: Access, demo: bool) -> Vec<Self> {
        if demo {
            return vec![Self::Demo];
        }
        let mut choices = Vec::new();
        if access.can_request_network {
            if let Some(path) = agent::local_codex() {
                choices.push(Self::ChatGpt(path));
            }
            if let Some(path) = agent::isolated_codex() {
                choices.push(Self::Isolated(path));
            }
        }
        choices.push(Self::Inspect);
        choices
    }

    pub(super) fn title(&self) -> &str {
        match self {
            Self::Custom(_, p) => &p.model,
            #[cfg(windows)]
            Self::OpenCode(_, p) => &p.model,
            Self::ChatGpt(_) => tr("Codex · ChatGPT login", "Codex · ChatGPT 登录"),
            Self::Isolated(_) => tr("Codex · mOne sandbox (API)", "Codex · mOne 隔离运行 (API)"),
            Self::Inspect => tr("Offline checks", "本地检查"),
            Self::Demo => tr("Demo · local script", "演示 · 本地脚本"),
        }
    }
}

pub(super) struct Invocation<'a> {
    pub task: &'a Task,
    pub prompt: String,
    pub policy: Policy,
    pub progress: &'a SyncSender<&'static str>,
    pub stop: &'a AtomicBool,
}

#[derive(Clone, Copy)]
pub(super) enum Purpose {
    Turn {
        price_only: bool,
    },
    #[cfg(windows)]
    Build,
    #[cfg(windows)]
    Inspect,
}

impl Agent {
    pub(super) fn checkpoint(&self, root: &Path, name: &str) -> Result<Save> {
        let key = match self {
            #[cfg(windows)]
            Self::OpenCode(..) => "opencode",
            Self::Custom(..) => "codex-custom",
            Self::ChatGpt(_) => "codex-chatgpt",
            Self::Isolated(_) => "codex",
            Self::Demo => return Save::before_demo(root, name),
            Self::Inspect => return Save::quick(root, name),
        };
        Save::before_agent(root, name, key)
    }

    // Re-resolve the authorized binary at dispatch. A queued task may have
    // waited through a tool update or a change to the local configuration.
    pub(super) fn validate_target(&self) -> Result<()> {
        let (expected, current) = match self {
            #[cfg(windows)]
            Self::OpenCode(path, _) => (path, codex::opencode::path()),
            Self::ChatGpt(path) | Self::Custom(path, _) => (path, agent::local_codex()),
            Self::Isolated(path) => (path, agent::isolated_codex()),
            Self::Inspect | Self::Demo => return Ok(()),
        };
        if current.as_ref() != Some(expected) {
            return Err(tr(
                "Agent path changed. Reopen the project.",
                "助手路径已变化，请重开项目。",
            )
            .into());
        }
        if matches!(self, Self::Isolated(_)) && !crate::connector::available() {
            return Err(tr(
                "Isolated Codex needs FON_OPENAI_API_KEY and curl. F7 selects a mode.",
                "隔离版需要 FON_OPENAI_API_KEY 和 curl。可按 F7 另选模式。",
            )
            .into());
        }
        Ok(())
    }

    #[cfg(windows)]
    pub(super) fn supports_roles(&self) -> bool {
        matches!(
            self,
            Self::ChatGpt(_) | Self::Custom(..) | Self::OpenCode(..)
        )
    }

    pub(super) fn invoke(&self, input: Invocation<'_>, purpose: Purpose) -> Result<String> {
        let Invocation {
            task,
            prompt,
            policy,
            progress,
            stop,
        } = input;
        if stop.load(Ordering::Acquire) {
            return Err("Stopped".into());
        }
        #[cfg(windows)]
        if !matches!(purpose, Purpose::Turn { .. }) && !self.supports_roles() {
            return Err("Invalid role".into());
        }
        match self {
            Self::Demo => {
                let _ = progress.try_send(tr("Editing the demo rule", "正在修改演示规则"));
                return edit_demo(task, matches!(purpose, Purpose::Turn { price_only: true }));
            }
            Self::Inspect => {
                return Ok(tr(
                    "Checked the current copy locally. No model was used.",
                    "仅检查当前副本，没有调用模型。",
                )
                .into());
            }
            _ => (),
        }
        let Policy::Sandbox(timeout) = policy else {
            return Err("Offline checks required".into());
        };
        self.validate_target()?;
        if stop.load(Ordering::Acquire) {
            return Err("Stopped".into());
        }
        match self {
            #[cfg(windows)]
            Self::OpenCode(path, profile) => codex::opencode::run(
                task,
                (path, profile),
                prompt,
                timeout,
                progress,
                stop,
                matches!(purpose, Purpose::Inspect),
            ),
            Self::ChatGpt(path) | Self::Custom(path, _) => {
                #[cfg(windows)]
                if matches!(purpose, Purpose::Inspect) {
                    return codex::local::inspect(
                        task,
                        path,
                        self.profile(),
                        prompt,
                        timeout,
                        progress,
                        stop,
                    );
                }
                codex::local::run(task, path, self.profile(), prompt, timeout, progress, stop)
            }
            Self::Isolated(path) => codex::bridge::run(task, path, prompt, policy, progress, stop),
            Self::Demo | Self::Inspect => unreachable!("local turns handled above"),
        }
    }
}

pub(super) fn edit_demo(task: &Task, price_only: bool) -> Result<String> {
    let path = task.work().join("src/lib.rs");
    crate::directory(&task.work().join("src"))?;
    if !path.symlink_metadata()?.is_file() {
        return Err("Invalid demo file".into());
    }
    let old = fs::read_to_string(&path)?;
    let price = old.replace("6000", "5000");
    let new = price.replace(" > ", " >= ");
    let summary = if price_only {
        fs::write(path, price)?;
        tr(
            "Changed the threshold to 50. The strict comparison still excludes exactly 50.",
            "将门槛降到 50 元，保留了大于号。刚好 50 元仍需付运费。",
        )
    } else if old == new {
        if !old.contains("cents >= threshold") || old.contains("fn empty_order()") {
            return Err(tr("Demo already complete.", "演示已完成。").into());
        }
        fs::write(
            path,
            format!("{old}\n#[test]\nfn empty_order() {{ assert!(!free_shipping(0)); }}\n"),
        )?;
        tr(
            "Added a test for an empty order. The demo checks source text only.",
            "已补充零元订单测试。演示只检查源码文本，没有运行 Rust 测试。",
        )
    } else {
        fs::write(path, new)?;
        tr(
            "Changed the threshold from 60 to 50, including orders of exactly 50.",
            "已将包邮门槛从 60 元改为 50 元，刚好 50 元也包邮。",
        )
    };

    Ok(summary.into())
}
