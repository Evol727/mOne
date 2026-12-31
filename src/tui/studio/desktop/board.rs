//! Project workbench. A copy is identified by its base marker and its name,
//! never by a list index or a path accepted from the window.
mod merge;
use super::{Agent, Desk, Page, Workspace, chat::Ticket, field, room::Room, session::RunProgress};
use crate::{Result, Task, save::Save, snapshot, tr};
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(serde::Deserialize, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    #[serde(rename = "boardList")]
    List,
    #[serde(rename = "boardPulse")]
    Pulse,
    #[serde(rename = "boardTick")]
    Tick,
    #[serde(rename = "boardStop")]
    Stop,
    #[serde(rename = "boardSwitch")]
    Switch,
    #[serde(rename = "boardFolder")]
    Folder,
    #[serde(rename = "boardSave")]
    Save,
    #[serde(rename = "boardNew")]
    New,
    #[serde(rename = "boardStats")]
    Stats,
    #[serde(rename = "boardCompare")]
    Compare,
    #[serde(rename = "boardMerge")]
    Merge,
    #[serde(rename = "boardUndoMerge")]
    UndoMerge,
    #[serde(rename = "boardPreview")]
    Preview,
    #[serde(rename = "boardCheck")]
    Check,
    #[serde(rename = "boardInterrupted")]
    Interrupted,
    #[serde(rename = "boardRecover")]
    Recover,
    #[serde(rename = "boardForget")]
    Forget,
}

fn id(name: &str, base: &str, stamp: SystemTime) -> String {
    format!(
        "{name}-{base}-{}",
        stamp
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}

pub(super) fn desk_id(d: &Desk) -> String {
    id(&d.name, &d.base, d.stamp)
}

fn changed() -> &'static str {
    tr(
        "The copy changed. Refresh the workbench.",
        "副本发生了变化，请刷新工作台。",
    )
}

struct Background {
    desk: Desk,
    room: Option<Room>,
    ticket: Ticket,
}

#[derive(Default)]
pub(super) struct Board {
    workers: Vec<Background>,
    // Keep recent check logs for instant switching, without retaining old profiles.
    finished: Vec<Desk>,
    merged: Option<merge::Receipt>,
}

impl Board {
    pub(super) fn running(&self) -> usize {
        self.workers.len()
    }
    pub(super) fn require_idle(&self) -> Result<()> {
        if self.workers.is_empty() {
            return Ok(());
        }
        Err(tr(
            "Wait for other copies or stop their tasks first.",
            "还有副本在工作，请先等待完成或停止相应任务。",
        )
        .into())
    }
    pub(super) fn lock_offline(&mut self) -> Result<()> {
        // The scheduler was already stopped. Scrub parked account state too,
        // before a copy can return to the foreground.
        for w in &mut self.workers {
            w.desk.lock_offline()?;
        }
        Ok(())
    }
    fn cache(&mut self, mut d: Desk) {
        if d.outcome.is_none() && d.save.is_none() && d.error.is_empty() && d.page != Page::Applied
        {
            return;
        }
        d.select_agent(Agent::Inspect);
        d.choices.clear();
        d.prompt.clear();
        self.finished.retain(|old| old.name != d.name);
        self.finished.push(d);
        if self.finished.len() > 8 {
            self.finished.remove(0);
        }
    }
    pub(super) fn active_room(&self, id: &str) -> Option<&Room> {
        let w = self.workers.iter().find(|w| desk_id(&w.desk) == id)?;
        let job = w.desk.job.as_ref()?;
        if job.stopping() || job.done() {
            return None;
        }
        w.room.as_ref()
    }
    fn live(&self) -> Vec<Value> {
        self.workers
            .iter()
            .map(|w| {
                let d = &w.desk;
                let job = d.job.as_ref().expect("active worker");
                RunProgress::read(job).attach(json!({
                    "name":d.name,"id":desk_id(d),"last":w.ticket.card(),
                    "step":d.events.last().map(|s|s.1),
                    "paused":w.room.as_ref().is_some_and(Room::paused),
                    "room":w.room.as_ref().map(Room::controls)
                }))
            })
            .collect()
    }
}

pub(super) fn completion(d: &Desk, stopped: bool) -> Value {
    let status = if stopped {
        "stopped"
    } else if d.blocked || !d.error.is_empty() || d.outcome.is_none() {
        "failed"
    } else if !d.patch.is_empty() {
        "review"
    } else {
        "complete"
    };
    json!({"id":desk_id(d), "name":d.name, "status":status})
}

impl Workspace {
    /// All finished tickets are archived before publishing a single snapshot.
    fn board_tick(&mut self, msg: &Value) -> Result<Value> {
        let mut done = self.poll_background();
        let current = self.advance_current(msg, &mut done)?;
        let state = if done.is_empty() {
            Value::Null
        } else {
            self.changed_state()
        };
        Ok(json!({"current":current, "workers":self.board.live(), "done":done, "state":state}))
    }

    fn poll_background(&mut self) -> Vec<Value> {
        let mut done = vec![];
        let mut i = 0;
        while i < self.board.workers.len() {
            let w = &mut self.board.workers[i];
            let progress = RunProgress::poll(&mut w.desk).expect("active worker");
            if w.desk.job.is_some() {
                i += 1;
                continue;
            }
            let w = self.board.workers.remove(i);
            done.push(completion(&w.desk, progress.stopping));
            progress.archive(&w.desk, &mut self.chats, w.room, Some(w.ticket));
            self.board.cache(w.desk);
        }
        done
    }

    fn copies(&self, d: &Desk) -> Result<Value> {
        let tasks = Task::list(&d.root)?;
        let next = super::super::next_name(&tasks);
        let mut rows = Vec::new();
        for (name, task) in tasks {
            let created = task.created()?;
            let key = id(&name, &task.base, created);
            let (last, check) = self.chats.cards(&key);
            let running = self.board.workers.iter().find(|w| desk_id(&w.desk) == key);
            let cached = self.board.finished.iter().find(|c| desk_id(c) == key);
            rows.push(json!({"id":key,"name":name,"base":task.base,
                "last":running.and_then(|w|w.ticket.card()).or(last), "lastCheck":check,
                "applied":cached.is_some_and(|c|c.page==Page::Applied),
                "created":created.duration_since(UNIX_EPOCH)?.as_millis()}));
        }
        let saves = Save::list(&d.root)?
            .into_iter()
            .map(|s| {
                json!({"id":s.id.to_string(),"from":s.source,"base":s.base,
                   "title":s.description(),"when":s.when()})
            })
            .collect::<Vec<_>>();
        Ok(json!({"next":next,"copies":rows,"saves":saves,"workers":self.board.live()}))
    }

    fn target(&self, msg: &Value) -> Result<(String, Task)> {
        let name = field(msg, "name")?;
        let d = self.desk.as_ref().ok_or("No project")?;
        let task = Task::open(&d.root, name)?;
        if id(name, &task.base, task.created()?) != field(msg, "copyId")? {
            return Err(changed().into());
        }
        Ok((name.to_owned(), task))
    }
    fn stable(&self, msg: &Value) -> Result<Task> {
        let (name, task) = self.target(msg)?;
        let d = self.desk.as_ref().ok_or("No project")?;
        if (name.eq_ignore_ascii_case(&d.name) && d.job.is_some())
            || self
                .board
                .workers
                .iter()
                .any(|w| w.desk.name.eq_ignore_ascii_case(&name))
        {
            return Err(tr("Copy in use.", "该副本正在运行。").into());
        }
        Ok(task)
    }

    fn activate(&mut self, name: String, task: Task) -> Result<()> {
        let d = self.desk.as_ref().ok_or("No project")?;
        let root = d.root.clone();
        let key = id(&name, &task.base, task.created()?);
        if desk_id(d) == key {
            if d.job.is_none() {
                let d = self.desk.as_mut().unwrap();
                let old = std::mem::take(&mut d.patch);
                if let Err(e) = d.refresh() {
                    d.error = e.to_string();
                    d.outcome = None;
                    d.change_page(Page::Results);
                } else if old != d.patch || !d.error.is_empty() {
                    d.outcome = None;
                    d.error.clear();
                    d.notice.clear();
                    d.change_page(if d.patch.is_empty() {
                        Page::Write
                    } else {
                        Page::Results
                    });
                }
            }
            return Ok(());
        }
        let pending = self
            .board
            .workers
            .iter()
            .position(|w| desk_id(&w.desk) == key);
        let (next, room, ticket) = if let Some(i) = pending {
            self.history.remember(&root, &name)?;
            let w = self.board.workers.remove(i);
            (w.desk, w.room, Some(w.ticket))
        } else {
            let mut next = Desk::from_task(
                &root,
                self.access,
                false,
                d.local,
                name,
                task,
                d.scheduler.clone(),
            )?;
            if !next.patch.is_empty() {
                next.change_page(Page::Results)
            }
            next.select_agent(self.agent()?);
            self.history.remember(&root, &next.name)?;
            if let Some(i) = self.board.finished.iter().position(|f| desk_id(f) == key) {
                let cached = self.board.finished.remove(i);
                if !next.blocked && cached.patch == next.patch && !cached.blocked {
                    next.outcome = cached.outcome;
                    next.events = cached.events;
                    next.error = cached.error;
                    next.save = cached.save;
                    next.change_page(cached.page);
                }
            }
            (next, None, None)
        };
        let old = self.desk.replace(next).unwrap();
        let prior = std::mem::replace(&mut self.room, room);
        let active = self.chats.suspend();
        if old.job.is_some() {
            self.board.workers.push(Background {
                desk: old,
                room: prior,
                ticket: active,
            });
        } else {
            self.board.cache(old)
        }
        if let Some(t) = ticket {
            self.chats.resume(t);
            self.chats.include &= self.access.can_request_network;
        } else {
            self.chats.focus(self.desk.as_ref().unwrap())
        }
        self.catalog = None;
        Ok(())
    }

    pub(super) fn handle_board(&mut self, cmd: Action, msg: &Value) -> Result<Value> {
        if msg["revision"] != self.revision {
            return Err(changed().into());
        }
        let d = self.desk.as_ref().ok_or("No project")?;
        if d.agent == Agent::Demo
            || !matches!(
                d.page,
                Page::Write | Page::Running | Page::Results | Page::Applied
            )
        {
            return Err(changed().into());
        }
        match cmd {
            Action::Interrupted => {
                let row = self.chats.journal.get(field(msg, "runId")?)?;
                return Ok(json!({"prompt":row.prompt}));
            }
            Action::Forget => self.chats.journal.forget(field(msg, "runId")?)?,
            Action::Recover => {
                let row = self.chats.journal.get(field(msg, "runId")?)?;
                let task = self.stable(&json!({"name":row.copy,"copyId":row.copy_id}))?;
                snapshot::verify(&d.root, &task.base)?;
                let patch = task.patch(None)?;
                Desk::check_size(&patch)?;
                self.activate(row.copy.clone(), task)?;
                let d = self.desk.as_ref().unwrap();
                if d.blocked
                    || d.page == Page::Applied
                    || desk_id(d) != row.copy_id
                    || d.patch != patch
                {
                    return Err(changed().into());
                }
                self.chats.include = false;
                self.chats.journal.restored(&row.id);
                return Ok(
                    json!({"state":self.changed_state(),"prompt":row.prompt,"changed":row.changed(&patch)}),
                );
            }
            Action::List => return self.copies(d),
            Action::Tick => return self.board_tick(msg),
            Action::Pulse => {
                let done: Vec<_> = self
                    .poll_background()
                    .into_iter()
                    .map(|d| d["name"].clone())
                    .collect();
                let state = if done.is_empty() {
                    Value::Null
                } else {
                    self.changed_state()
                };
                let mut reply = json!({"workers":self.board.live(),"done":done});
                reply["state"] = state;
                return Ok(reply);
            }
            Action::Stop => {
                let key = field(msg, "copyId")?;
                let w = self
                    .board
                    .workers
                    .iter()
                    .find(|w| desk_id(&w.desk) == key)
                    .ok_or(changed())?;
                w.desk.stop();
                self.chats.journal.retire(Some(key));
                return Ok(Value::Null);
            }
            Action::Switch => {
                let (name, task) = self.target(msg)?;
                self.activate(name, task)?;
            }
            Action::Folder => {
                // Only the verified current working directory can be revealed.
                let folder = d.current()?.work();
                let windows = std::path::PathBuf::from(
                    std::env::var_os("SystemRoot").ok_or("Missing Windows directory")?,
                );
                if !windows.is_absolute() || !folder.is_absolute() || msg["copyId"] != desk_id(d) {
                    return Err(changed().into());
                }
                std::process::Command::new(windows.join("explorer.exe"))
                    .arg(folder)
                    .spawn()?;
                return Ok(Value::Null);
            }
            Action::Save if d.job.is_none() => {
                if msg["copyId"] != desk_id(d) || d.blocked || d.current()?.patch(None)? != d.patch
                {
                    return Err(changed().into());
                }
                let name = field(msg, "title")?.trim();
                if name.is_empty() {
                    Save::quick(&d.root, &d.name)?;
                } else {
                    Save::create(&d.root, &d.name, name)?;
                }
            }
            Action::New => {
                let name = field(msg, "name")?;
                let task = match field(msg, "from")? {
                    "main" => snapshot::Start::capture(&d.root)?.create(&d.root, name)?,
                    "fork" if d.job.is_none() && !d.blocked && msg["copyId"] == desk_id(d) => {
                        let source = d.current()?;
                        if source.patch(None)? != d.patch {
                            return Err(changed().into());
                        }
                        snapshot::Start::capture(&d.root)?.fork(&d.root, name, Some(&source))?
                    }
                    "save" => {
                        let key = field(msg, "save")?.parse::<u64>()?;
                        let save = Save::list(&d.root)?
                            .into_iter()
                            .find(|s| s.id == key)
                            .ok_or(changed())?;
                        save.load(&d.root, name)?
                    }
                    _ => return Err(changed().into()),
                };
                self.activate(name.into(), task)?;
            }
            Action::Stats => {
                let task = self.stable(msg)?;
                let patch = task.patch(None)?;
                let mut files = 0;
                let mut add = 0;
                let mut del = 0;
                for l in patch.split(|b| *b == b'\n') {
                    if l.starts_with(b"diff --git ") {
                        files += 1
                    } else if l.starts_with(b"+") && !l.starts_with(b"+++ ") {
                        add += 1
                    } else if l.starts_with(b"-") && !l.starts_with(b"--- ") {
                        del += 1
                    }
                }
                return Ok(json!({"files":files,"add":add,"del":del,"changed":!patch.is_empty()}));
            }
            Action::Compare => return self.compare_for_merge(msg),
            Action::Merge => self.merge_copies(msg)?,
            Action::UndoMerge => self.undo_merge(msg)?,
            Action::Preview => return super::preview::page(&self.stable(msg)?, msg),
            Action::Check
                if d.job.is_none()
                    && !d.blocked
                    && matches!(d.page, Page::Write | Page::Results) =>
            {
                let d = self.desk.as_mut().unwrap();
                let saved = d.agent.clone();
                d.select_agent(Agent::Inspect);
                let result = self
                    .chats
                    .prepare(d, &json!({"prompt":""}))
                    .and_then(|_| {
                        self.chats
                            .track(d, super::recovery::Kind::Check, vec![], vec![])
                    })
                    .and_then(|hook| d.start_local(hook));
                d.select_agent(saved);
                if result.is_err() {
                    self.chats.cancel()
                }
                result?;
            }
            Action::Check | Action::Save => return Err(changed().into()),
        }
        Ok(self.changed_state())
    }
}
