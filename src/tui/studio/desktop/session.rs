//! Run lifecycle shared by the focused copy and parked copies.
use super::super::job::Job;
use super::recovery::Kind;
use super::{Agent, Chats, Desk, Mode, Page, Workspace, chat::Ticket, room::Room};
use crate::{Result, tr};
use serde_json::{Value, json};

/// Capture the job clock and flags before Desk::poll can consume a finished job.
pub(super) struct RunProgress {
    pub(super) elapsed: u64,
    pub(super) stopping: bool,
    queue_position: Option<usize>,
}

impl RunProgress {
    pub(super) fn read(job: &Job) -> Self {
        Self {
            elapsed: job.elapsed().as_millis() as u64,
            stopping: job.stopping(),
            queue_position: job.queue_position(),
        }
    }

    pub(super) fn attach(self, mut fields: Value) -> Value {
        fields["elapsed"] = self.elapsed.into();
        fields["stopping"] = self.stopping.into();
        fields["queued"] = self.queue_position.is_some().into();
        fields["queuePosition"] = self.queue_position.into();
        fields
    }

    pub(super) fn poll(d: &mut Desk) -> Option<Self> {
        let progress = Self::read(d.job.as_ref()?);
        d.poll();
        Some(progress)
    }

    /// A background result may reorder history. Switch tickets only while
    /// archiving it so the foreground draft and selection survive that reorder.
    pub(super) fn archive(
        self,
        d: &Desk,
        chats: &mut Chats,
        room: Option<Room>,
        parked: Option<Ticket>,
    ) {
        debug_assert!(d.job.is_none());
        let foreground = parked.map(|ticket| {
            let active = chats.suspend();
            chats.resume(ticket);
            active
        });
        if let Some(room) = room {
            chats.set_messages(room.history());
        }
        chats.finish(d, self.elapsed, self.stopping);
        if let Some(ticket) = foreground {
            chats.resume(ticket);
        }
    }
}

impl Workspace {
    pub(super) fn poll(&mut self, msg: &Value) -> Result<Value> {
        let current = self.advance_current(msg, &mut Vec::new())?;
        Ok(current.unwrap_or_else(|| self.state()))
    }

    pub(super) fn advance_current(
        &mut self,
        msg: &Value,
        done: &mut Vec<Value>,
    ) -> Result<Option<Value>> {
        if let Some(d) = &mut self.desk {
            if let Some(progress) = RunProgress::poll(d) {
                if d.job.is_some() {
                    // Avoid resending the conversation and diff on every tick.
                    let offset = msg["offset"].as_u64().unwrap_or(0) as usize;
                    return Ok(Some(progress.attach(json!({
                        "progress":d.events,
                        "room":self.room.as_ref().map(|r|r.snapshot(offset))
                    }))));
                }
                done.push(super::board::completion(d, progress.stopping));
                progress.archive(d, &mut self.chats, self.room.take(), None);
                self.sync_agent()?;
            }
        }
        Ok(None)
    }

    pub(super) fn lock_offline(&mut self) -> Result<()> {
        if let Some(d) = &self.desk {
            d.scheduler.cancel_all();
            self.chats.journal.retire(None);
        }
        self.hub = None;
        self.stop_race();
        if self.plan.take().is_some() {
            self.chats.cancel();
        }
        self.lookup = None;
        self.access.lock()?;
        self.mode = Mode::Inspect;
        self.chats.include = false;
        self.board.lock_offline()?;
        if let Some(d) = &mut self.desk {
            if d.page == Page::Consent {
                self.chats.cancel();
                d.prompt.clear();
                d.cursor = 0;
            }
            d.lock_offline()?;
        }
        Ok(())
    }

    pub(super) fn control_room(&self, msg: &Value) -> Result<Value> {
        let ended = || tr("This run has ended.", "本轮已结束。");
        if msg["revision"] != self.revision {
            return Err(ended().into());
        }
        let d = self.desk.as_ref().ok_or_else(ended)?;
        let room = match msg.get("copyId") {
            Some(key) if key != &super::board::desk_id(d) => {
                self.board.active_room(key.as_str().ok_or_else(ended)?)
            }
            _ if d.job.as_ref().is_some_and(|j| !j.stopping() && !j.done()) => self.room.as_ref(),
            _ => None,
        };
        room.ok_or_else(ended)?.control(msg)?;
        Ok(Value::Null)
    }

    pub(super) fn select_chat(&mut self, msg: &Value, delete: bool) -> Result<()> {
        if msg["revision"] != self.revision {
            return Err(tr("Refresh the conversation list.", "请重新打开会话列表。").into());
        }
        let d = self.desk.as_mut().ok_or("Select a project")?;
        let index = if msg["index"].is_null() {
            None
        } else {
            Some(msg["index"].as_u64().ok_or("Unknown conversation")? as usize)
        };
        self.chats.select(index, delete)?;
        d.last_reply.clear();
        d.include_reply = false;
        Ok(())
    }

    pub(super) fn review(&mut self, msg: &Value) -> Result<()> {
        let d = self.desk.as_mut().ok_or("Select a project")?;
        if self.mode == Mode::OpenCode && d.agent == Agent::Inspect {
            return Err(tr(
                "Connect a model in Models & API first.",
                "请先在「模型与 API」中连接模型。",
            )
            .into());
        }
        let refine = d.page == Page::Results && d.can_refine();
        if !refine && d.page != Page::Write {
            return Err("Review pending edits".into());
        }
        if d.agent.online() && d.agent.profile().is_some_and(|p| !p.ready()) {
            return Err(tr(
                "Enter the API key for this session.",
                "请先在模型设置中补充本次密钥。",
            )
            .into());
        }
        let prompt = self.chats.prepare(d, msg)?;
        if refine {
            d.refine(&mut self.history)?;
        }
        d.prompt = prompt;
        d.cursor = d.prompt.len();
        d.include_reply = false;
        let result = if d.agent.online() || d.agent == Agent::Demo {
            d.review_task()
        } else {
            self.chats
                .track(d, Kind::Check, vec![], vec![])
                .and_then(|hook| d.start_local(hook))
        };
        if !matches!(d.page, Page::Consent | Page::Running) {
            self.chats.cancel();
            d.prompt.clear();
            d.cursor = 0;
            if refine {
                d.change_page(Page::Results);
            }
        }
        result
    }

    pub(super) fn decide(&mut self, approve: bool, msg: &Value) -> Result<()> {
        if msg["revision"] != self.revision {
            return Err(tr("Review the current task first.", "请先核对当前操作。").into());
        }
        let d = self.desk.as_mut().ok_or("Select a project")?;
        let page = d.page;
        let hook = if approve && page == Page::Consent {
            self.chats.track(d, Kind::Task, vec![], vec![])?
        } else {
            None
        };
        let result = d.decide_with(approve, &mut self.history, hook);
        if page == Page::Consent {
            d.prompt.clear();
            d.cursor = 0;
            if d.job.is_none() {
                self.chats.cancel();
                if d.outcome.is_some() || !d.patch.is_empty() || !d.error.is_empty() {
                    d.change_page(Page::Results);
                }
            }
        }
        if page == Page::Discard && d.page == Page::Write {
            self.chats.focus(d);
            if !d.patch.is_empty() {
                d.change_page(Page::Results);
            }
        }
        result
    }

    pub(super) fn refine(&mut self) -> Result<()> {
        let d = self.desk.as_mut().ok_or("Select a project")?;
        d.refine(&mut self.history)?;
        if d.page == Page::Write && d.outcome.is_none() {
            self.chats.focus(d);
        }
        self.sync_agent()
    }
}
