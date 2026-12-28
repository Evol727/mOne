//! Project and working-copy state shared by the Studio frontends.
//! `terminal` and `desktop` submit user decisions to `workflow`.
//! Copies share a scheduler. Workers receive owned inputs, not UI events.
mod agents;
mod checks;
#[cfg(windows)]
pub(crate) mod desktop;
mod job;
mod scheduler;
mod screen;
mod terminal;
#[cfg(test)]
mod tests;
mod workflow;

use super::{
    Access, Controls, Target, input, language, models, projects::Projects, session, smart,
};
use crate::{Result, Task, save::Save, snapshot, tr, workspace};
use std::path::{Path, PathBuf};

use agents::Agent;
use scheduler::Scheduler;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Write,
    Agents,
    Chats,
    Consent,
    Running,
    Results,
    Diff,
    Log,
    Apply,
    Discard,
    Applied,
}

#[derive(PartialEq, Debug)]
enum Exit {
    Home,
    Advanced,
    Assistants,
    Quit,
}

struct Desk {
    root: PathBuf,
    project_label: String,
    name: String,
    base: String,
    local: bool,
    stamp: std::time::SystemTime,
    access: Access,
    agent: Agent,
    choices: Vec<Agent>,
    last_reply: String,
    include_reply: bool,
    index: usize,
    page: Page,
    prompt: String,
    cursor: usize,
    save: Option<Save>,
    scheduler: Scheduler,
    job: Option<job::Job>,
    coach: Option<smart::Panel>,
    events: Vec<(u64, &'static str)>,
    outcome: Option<job::Outcome>,
    changed_this_turn: bool,
    error: String,
    notice: String,
    patch: Vec<u8>,
    blocked: bool,
    scroll: u16,
    limit: u16,
    controls: Controls,
    language: language::Picker,
    models: models::Picker,
    confirmed_visible: bool,
}

fn next_name(rows: &[(String, Task)]) -> String {
    workspace::unused_name(rows.iter().map(|(name, _)| name.as_str()))
}

impl Desk {
    fn new(root: &Path, access: Access, history: &Projects, demo: bool) -> Result<Self> {
        let start = snapshot::Start::capture(root)?;
        let rows = Task::list(root)?;
        let last = history
            .find(root)
            .map(|p| p.selected.as_str())
            .unwrap_or("");
        let mut candidates = rows.iter().filter(|(_, task)| task.base == start.base);
        let active = candidates
            .clone()
            .find(|(name, _)| name == last)
            .or_else(|| {
                let one = candidates.next()?;
                (candidates.next().is_none() && one.1.patch(None).is_ok_and(|v| v.is_empty()))
                    .then_some(one)
            });
        let (name, task) = if let Some((name, _)) = active {
            (name.clone(), Task::open(root, name)?)
        } else {
            let name = next_name(&rows);
            let task = start.create(root, &name)?;
            (name, task)
        };
        let mut desk = Self::from_task(
            root,
            access,
            demo,
            start.local,
            name,
            task,
            Scheduler::default(),
        )?;
        if !desk.patch.is_empty() {
            desk.page = Page::Results;
            desk.notice = tr(
                "Recovered pending changes. Review before applying.",
                "上次的修改还在，可以先查看或继续优化。",
            )
            .into();
        } else if !last.is_empty() && desk.name != last {
            desk.notice = tr(
                "Previous copy unavailable or older. Kept it and opened a current copy.",
                "上次副本已过期或不可用，已保留旧进度并打开当前版本。",
            )
            .into();
        }
        Ok(desk)
    }

    fn from_task(
        root: &Path,
        access: Access,
        demo: bool,
        local: bool,
        name: String,
        task: Task,
        scheduler: Scheduler,
    ) -> Result<Self> {
        let choices = Agent::available(access, demo);
        let agent = choices[0].clone();
        let mut desk = Self {
            root: root.to_owned(),
            project_label: super::home::project_label(root),
            name,
            base: task.base.clone(),
            local,
            stamp: task.created()?,
            access,
            agent,
            choices,
            last_reply: String::new(),
            include_reply: false,
            index: 0,
            page: Page::Write,
            prompt: String::new(),
            cursor: 0,
            save: None,
            scheduler,
            job: None,
            coach: None,
            events: vec![],
            outcome: None,
            changed_this_turn: false,
            error: String::new(),
            notice: String::new(),
            patch: vec![],
            blocked: false,
            scroll: 0,
            limit: 0,
            controls: Controls::default(),
            language: language::Picker::default(),
            models: models::Picker::default(),
            confirmed_visible: false,
        };
        if let Err(e) = desk.refresh() {
            desk.error = e.to_string();
            desk.page = Page::Results;
        }
        Ok(desk)
    }

    fn select_agent(&mut self, selected: Agent) {
        if self.agent != selected {
            // Neither an account switch nor a key rotation inherits a previous reply.
            self.last_reply.clear();
            self.include_reply = false;
            self.agent = selected;
        }
    }

    fn use_model(&mut self) {
        if !self.access.can_request_network || self.agent == Agent::Demo {
            return;
        }
        self.choices.retain(|a| !matches!(a, Agent::Custom(..)));
        let cli = self.choices.iter().find_map(|a| match a {
            Agent::ChatGpt(path) => Some(path.clone()),
            _ => None,
        });
        if let Some(cli) = cli {
            let selected = if let Some(profile) = self.models.active() {
                let a = Agent::Custom(cli, profile.clone());
                self.choices.insert(1, a.clone());
                a
            } else {
                Agent::ChatGpt(cli)
            };
            self.select_agent(selected);
        } else if self.models.active().is_some() {
            self.select_agent(Agent::Inspect);
            self.notice = tr(
                "Your model needs a local Codex CLI.",
                "自定义模型需要安装本机 Codex CLI。",
            )
            .into();
        }
    }

    fn receive_task(&mut self, draft: &str) -> Result<()> {
        if draft.trim().is_empty() {
            return Ok(());
        }
        input::insert_text(&mut self.prompt, &mut self.cursor, draft, &mut self.notice);
        if self.page == Page::Results {
            if self.can_refine() {
                self.notice = tr(
                    "Earlier edits recovered. Press C to review your new task.",
                    "副本里还有上次的改动。按 C 继续刚才输入的需求。",
                )
                .into();
            }
        } else if self.agent.online() {
            // Same secret checks and permission screen as an in-project task.
            self.review_task()?;
        } else {
            self.notice = tr(
                "No online agent available. Enter only runs offline checks.",
                "当前没有可用的在线助手。回车只做本地检查。",
            )
            .into();
        }
        Ok(())
    }

    fn current(&self) -> Result<Task> {
        let task = Task::open(&self.root, &self.name)?;
        if task.base != self.base || task.created()? != self.stamp {
            return Err(tr(
                "Copy changed. Reopen the project.",
                "副本已更换，请重新打开项目。",
            )
            .into());
        }
        Ok(task)
    }

    fn refresh(&mut self) -> Result<()> {
        self.blocked = true;
        let patch = self.current()?.patch(None)?;
        Self::check_size(&patch)?;
        self.patch = patch;
        self.blocked = false;
        Ok(())
    }

    fn check_size(patch: &[u8]) -> Result<()> {
        if patch.len() > 512 * 1024 || patch.split(|&b| b == b'\n').take(20001).count() > 20000 {
            return Err(tr(
                "Large patch. Use mOne diff for a full review.",
                "改动过大，请用 mOne diff 查看完整差异。",
            )
            .into());
        }
        Ok(())
    }

    fn can_refine(&self) -> bool {
        !self.blocked
            && (self.agent != Agent::Demo
                || !String::from_utf8_lossy(&self.patch).contains("fn empty_order()"))
    }

    fn request_text(&self) -> String {
        if !self.agent.online() {
            return String::new();
        }
        Self::scoped_request(
            &self.prompt,
            if self.include_reply {
                &self.last_reply
            } else {
                ""
            },
        )
    }

    fn scoped_request(prompt: &str, previous: &str) -> String {
        let scope = tr(
            "Work only in the current mOne copy. Ignore original paths in history. Leave edits uncommitted for review.",
            "仅在当前 mOne 副本中工作，忽略历史中的原项目路径。保留修改供审查，不要提交。",
        );
        if !previous.is_empty() {
            format!(
                "{scope}\n\n{}\n{}\n\n{}",
                tr("Previous reply (reference only):", "上次回复（仅供参考）"),
                previous,
                prompt.trim()
            )
        } else {
            format!("{scope}\n\n{}", prompt.trim())
        }
    }
    fn context(&self) -> String {
        if self.include_reply && !self.last_reply.is_empty() {
            tr("Include last reply", "附带上次回复").into()
        } else {
            tr("New conversation", "新对话").into()
        }
    }

    fn change_page(&mut self, page: Page) {
        self.page = page;
        self.scroll = 0;
        self.limit = 0;
        self.confirmed_visible = false;
    }
}

pub(super) fn demo(access: &mut Access) -> Result<bool> {
    let root = super::demo::project()?;
    let exit = open(
        &root,
        &mut Projects::read(Some(root.join(".fon/studio"))),
        access,
        &mut models::Picker::default(),
        true,
        "",
    )?;
    Ok(!matches!(exit, Return::Quit))
}

pub(super) enum Return {
    Quit,
    Home,
    Unsent(String),
}

pub(super) fn open(
    root: &Path,
    history: &mut Projects,
    access: &mut Access,
    models: &mut models::Picker,
    demo: bool,
    draft: &str,
) -> Result<Return> {
    let mut desk = Desk::new(root, *access, history, demo)?;
    desk.models = models.settings();
    desk.use_model();
    desk.receive_task(draft)?;
    loop {
        if history.remember(root, &desk.name).is_err() {
            desk.notice = tr("Project history could not be saved.", "无法保存项目记录。").into();
        }
        let exit = session(|term| desk.interact(term, history))?;
        *access = desk.access;
        *models = desk.models.settings();
        match exit {
            Exit::Quit => return Ok(Return::Quit),
            Exit::Home => {
                // Let the user correct a match without retyping. Never take an
                // executed task, a reply or a project chat back to the launcher.
                return Ok(
                    if !draft.is_empty()
                        && desk.save.is_none()
                        && desk.outcome.is_none()
                        && !desk.prompt.is_empty()
                    {
                        Return::Unsent(desk.prompt)
                    } else {
                        Return::Home
                    },
                );
            }
            Exit::Advanced | Exit::Assistants => {
                if !super::workspace_view(
                    root,
                    false,
                    &[],
                    Some(history),
                    access,
                    exit == Exit::Assistants,
                )? {
                    return Ok(Return::Quit);
                }
                let mut next = Desk::new(root, *access, history, demo)?;
                if !access.can_request_network {
                    *models = models::Picker::default();
                }
                next.models = models.settings();
                next.use_model();
                if desk.name == next.name
                    && desk.stamp == next.stamp
                    && desk.patch == next.patch
                    && !desk.blocked
                    && !next.blocked
                {
                    // Browsing advanced tools must not lose a draft, a result, or a lock.
                    if !access.can_request_network && desk.access.can_request_network {
                        desk.lock_offline()?;
                    }
                    if desk.page == Page::Agents {
                        desk.change_page(Page::Write);
                    }
                    desk.access = *access;
                } else {
                    if desk.page == Page::Write
                        && desk.name == next.name
                        && desk.stamp == next.stamp
                    {
                        next.prompt = desk.prompt;
                        next.cursor = desk.cursor;
                    }
                    desk = next;
                }
            }
        }
    }
}
