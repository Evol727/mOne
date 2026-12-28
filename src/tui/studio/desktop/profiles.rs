//! Model selection, profile persistence and cancellable model discovery.
use super::{Agent, Lookup, Workspace, field};
use crate::{
    Result,
    codex::provider::{Profile, Wire},
    tr,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Mode {
    Inspect,
    Codex,
    OpenCode,
    Isolated,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Change {
    Save,
    Lookup,
    Select,
    Delete,
}

impl Workspace {
    pub(super) fn contender(&self, choice: &Value) -> Result<Agent> {
        if choice.is_null() {
            let cli = self.cli.clone().ok_or("Codex unavailable")?;
            return Ok(Agent::ChatGpt(cli));
        }
        let profile = choice
            .as_u64()
            .and_then(|i| self.book.profiles.get(i as usize))
            .filter(|p| p.ready())
            .ok_or(tr(
                "Choose a configured model.",
                "请选择已配置好密钥的模型。",
            ))?;
        if self.mode == Mode::OpenCode || (self.mode != Mode::Codex && self.opencode.is_some()) {
            return Ok(Agent::OpenCode(
                self.opencode.clone().ok_or("OpenCode unavailable")?,
                profile.clone(),
            ));
        }
        Ok(Agent::Custom(
            self.cli.clone().ok_or("Codex unavailable")?,
            profile.clone(),
        ))
    }

    pub(super) fn agent(&self) -> Result<Agent> {
        match self.mode {
            Mode::OpenCode => Ok(match self.book.active() {
                Some(p) => Agent::OpenCode(
                    self.opencode.clone().ok_or("OpenCode unavailable")?,
                    p.clone(),
                ),
                None => Agent::Inspect,
            }),
            Mode::Codex => {
                let cli = self.cli.clone().ok_or("Codex unavailable")?;
                Ok(match self.book.active() {
                    Some(p) => Agent::Custom(cli, p.clone()),
                    None => Agent::ChatGpt(cli),
                })
            }
            Mode::Isolated => Ok(Agent::Isolated(
                self.sandbox.clone().ok_or("Isolated Codex unavailable")?,
            )),
            Mode::Inspect => Ok(Agent::Inspect),
        }
    }

    pub(super) fn set_mode(&mut self, msg: &Value) -> Result<()> {
        let unavailable = tr("Mode unavailable.", "当前模式不可用。");
        let mode = super::variant(msg, "mode").ok_or(unavailable)?;
        let available = match mode {
            Mode::Inspect => true,
            Mode::Codex => self.access.can_request_network && self.cli.is_some(),
            Mode::OpenCode => self.access.can_request_network && self.opencode.is_some(),
            Mode::Isolated => self.access.can_request_network && self.sandbox.is_some(),
        };
        if !available {
            return Err(unavailable.into());
        }
        self.mode = mode;
        self.sync_agent()
    }

    pub(super) fn lookup_poll(&mut self) -> Result<Value> {
        let mut request = self.lookup.take().ok_or("Lookup cancelled")?;
        match request.poll()? {
            Some(ids) => Ok(json!(ids)),
            None => {
                self.lookup = Some(request);
                Ok(Value::Null)
            }
        }
    }

    fn index(&self, msg: &Value) -> Result<Option<usize>> {
        if msg["index"].is_null() {
            return Ok(None);
        }
        let i = msg["index"].as_u64().ok_or("Missing profile")? as usize;
        self.book.profiles.get(i).ok_or("Unknown profile")?;
        Ok(Some(i))
    }

    pub(super) fn configure(&mut self, cmd: Change, msg: &Value) -> Result<Value> {
        if !self.access.can_request_network {
            return Err(tr("Offline lock enabled.", "已锁定离线。").into());
        }
        let index = self.index(msg)?;
        let old = index.map(|i| &self.book.profiles[i]);
        let mut next = self.book.clone();
        match cmd {
            Change::Save | Change::Lookup => {
                let base = field(msg, "base")?;
                let key = field(msg, "key")?;
                let wire: Wire =
                    serde_json::from_value(msg["wire"].clone()).map_err(|_| "Unknown protocol")?;
                if cmd == Change::Lookup {
                    self.lookup = Some(Lookup::start(base, key, old, wire)?);
                    return Ok(json!({}));
                }
                let mut p = Profile::new_with_wire(field(msg, "model")?, base, key, old, wire)?;
                p.remember(msg["remember"] == true)?;
                if let Some(i) = index.filter(|_| msg["duplicate"] != true) {
                    next.profiles[i] = p;
                    next.selected = Some(i);
                } else {
                    next.selected = Some(next.profiles.len());
                    next.profiles.push(p);
                }
            }
            Change::Select => {
                if index.is_none() && self.cli.is_none() {
                    return Err("Codex unavailable".into());
                }
                if old.is_some_and(|p| !p.ready()) {
                    return Err(tr("Enter API key.", "请先填写密钥。").into());
                }
                next.selected = index;
            }
            Change::Delete => {
                let i = index.ok_or("Select a profile")?;
                next.profiles.remove(i);
                next.selected = next
                    .selected
                    .filter(|s| *s != i)
                    .map(|s| if s > i { s - 1 } else { s });
            }
        }
        next.save(
            self.dir
                .as_deref()
                .ok_or(tr("Settings unavailable.", "无法保存设置，原文件已保留。"))?,
        )?;
        let had_model = self.book.active().is_some();
        let keep_codex = self.mode == Mode::Codex && had_model;
        self.book = next;
        if cmd != Change::Delete {
            if self.book.active().is_some() && self.opencode.is_some() && !keep_codex {
                self.mode = Mode::OpenCode;
            } else if self.cli.is_some() {
                self.mode = Mode::Codex;
            }
        } else if had_model
            && self.book.active().is_none()
            && matches!(self.mode, Mode::Codex | Mode::OpenCode)
        {
            self.mode = if self.opencode.is_some() {
                Mode::OpenCode
            } else {
                Mode::Inspect
            };
        }
        self.sync_agent()?;
        Ok(self.changed_state())
    }

    pub(super) fn sync_agent(&mut self) -> Result<()> {
        let agent = self.agent()?;
        if let Some(d) = self.desk.as_mut().filter(|d| d.agent != Agent::Demo) {
            if d.agent != agent {
                self.chats.include = false;
            }
            d.select_agent(agent);
        }
        Ok(())
    }
}
