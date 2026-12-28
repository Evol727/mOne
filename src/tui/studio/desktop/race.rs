//! Two reviewed local agent turns from one save. The original desk remains
//! selected until the user chooses a completed candidate. No write-back here.
use super::super::{
    checks,
    job::{CopyIdentity, Job, PreparedTurn},
    scheduler::Handle,
    smart::Finding,
};
use super::{Agent, Desk, Mode, Page, Workspace, demo};
use crate::{Result, Task, protection, save::Save, snapshot, tr};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    sync::atomic::{AtomicBool, Ordering},
};

type Prepared = (Save, [(Desk, PreparedTurn); 2]);
type CheckSpec = &'static [&'static str];

enum Phase {
    Review,
    // Preparing only saves and restores files. The worker has no path to
    // dispatch a model, even if the window closes during a large checkout.
    // A late stop between completion of setup and poll must also block dispatch.
    Preparing(Handle<Prepared>, bool),
    Active(Box<[Candidate; 2]>),
    Failed(String),
}

pub(super) struct Race {
    agents: [Agent; 2],
    names: [String; 2],
    request: String,
    check: CheckSpec,
    phase: Phase,
}

struct Candidate {
    desk: Desk,
    ms: u64,
    stopped: bool,
    delta: Vec<u8>,
}

// Keep the option and copy labels aligned, even with existing A/B workspaces.
fn pair_names(copies: &[(String, Task)]) -> [String; 2] {
    let used: HashSet<_> = copies.iter().map(|(s, _)| s.to_ascii_uppercase()).collect();
    for n in 1..=used.len() + 1 {
        let pair = [format!("R{n}-A"), format!("R{n}-B")];
        if pair.iter().all(|s| !used.contains(s)) {
            return pair;
        }
    }
    unreachable!("more pairs than workspaces")
}

fn changed() -> &'static str {
    tr(
        "The copy changed. Reopen it before comparing.",
        "副本已变化，请重新打开项目后再对比。",
    )
}

#[derive(serde::Deserialize, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    #[serde(rename = "racePoll")]
    Poll,
    #[serde(rename = "raceStart")]
    Start,
    #[serde(rename = "raceStop")]
    Stop,
    #[serde(rename = "raceExit")]
    Exit,
    #[serde(rename = "raceDiff")]
    Diff,
    #[serde(rename = "racePick")]
    Pick,
}

pub(super) fn invalid() -> &'static str {
    tr("Review the current comparison first.", "请先核对当前竞赛。")
}

fn side(msg: &Value) -> Result<usize> {
    match msg["side"].as_u64() {
        Some(i @ 0..=1) => Ok(i as usize),
        _ => Err(invalid().into()),
    }
}

impl Candidate {
    fn start(
        (mut desk, turn): (Desk, PreparedTurn),
        save: &Save,
        prompt: String,
        spec: CheckSpec,
        price_only: bool,
    ) -> Self {
        match turn.submit(&desk.scheduler, prompt, Some(spec), price_only, None) {
            Ok(job) => desk.begin(job, save.clone()),
            Err(e) => desk.error = e.to_string(),
        }
        Self {
            desk,
            ms: 0,
            stopped: false,
            delta: vec![],
        }
    }

    fn cancel(&self) {
        self.desk.stop();
    }

    fn poll(&mut self, prior: bool) {
        let d = &mut self.desk;
        let Some(progress) = super::session::RunProgress::poll(d) else {
            return;
        };
        self.ms = progress.elapsed;
        self.stopped = progress.stopping;
        if d.job.is_some() || d.blocked {
            return;
        }
        if !prior {
            self.delta.clone_from(&d.patch);
            return;
        }
        let delta = (|| -> Result<Vec<u8>> {
            let task = d.current()?;
            let patch = d
                .save
                .as_ref()
                .ok_or("Missing save")?
                .changes_since(&d.root, &task)?;
            Desk::check_size(&patch)?;
            Ok(patch)
        })();
        match delta {
            Ok(patch) => self.delta = patch,
            Err(e) => {
                d.blocked = true;
                d.error = e.to_string();
            }
        }
    }

    fn selectable(&self) -> bool {
        let d = &self.desk;
        d.job.is_none() && d.outcome.is_some() && !d.blocked && d.error.is_empty() && !self.stopped
    }

    fn reviewed_task(&self) -> Result<Task> {
        let t = self.desk.current()?;
        if self.desk.blocked || t.patch(None)? != self.desk.patch {
            return Err(changed().into());
        }
        Ok(t)
    }

    fn view(&self, complete: bool) -> Value {
        let d = &self.desk;
        let result = d.outcome.as_ref();
        let summary = result.map(|o| {
            if protection::credential_literal(&o.summary) {
                tr(
                    "Possible secret. Reply hidden.",
                    "回复疑似包含密钥，已隐藏。",
                )
            } else {
                o.summary.as_str()
            }
        });
        let mut view = json!({
            "running":d.job.is_some(),"stopping":d.job.as_ref().is_some_and(Job::stopping),
            "queued":d.job.as_ref().is_some_and(Job::queued),
            "stopped":self.stopped,"events":d.events,"ms":self.ms,"error":d.error,
            "finding":result.map(|o|o.finding.label()),"passed":result.is_some_and(|o|o.finding==Finding::Passed),
            "check":result.map(|o|&o.check),"selectable":self.selectable(),"blocked":d.blocked,
        });
        if complete {
            view["summary"] = json!(summary);
            view["log"] = json!(result.map(|o| &o.log));
            view["delta"] = json!(String::from_utf8_lossy(&self.delta));
        }
        view
    }
}

impl Race {
    fn demo(&self) -> bool {
        self.agents[0] == Agent::Demo
    }

    fn running(&self) -> bool {
        match &self.phase {
            Phase::Preparing(..) => true,
            Phase::Active(rows) => rows.iter().any(|r| r.desk.job.is_some()),
            _ => false,
        }
    }

    pub(super) fn view(&self) -> Value {
        let stage = match self.phase {
            Phase::Review => "review",
            Phase::Preparing(..) => "preparing",
            Phase::Failed(_) => "failed",
            Phase::Active(_) if self.running() => "running",
            Phase::Active(_) => "results",
        };
        let cards: Vec<_> = self
            .agents
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let p = a.profile();
                json!({"path":a.path(),"model":a.title(),"endpoint":p.map(|p|p.endpoint()),
                   "wire":p.map(|p|p.wire.label()),"name":self.names[i]})
            })
            .collect();
        let check = if self.demo() {
            tr("Demo source check", "演示源码检查").into()
        } else if self.check.is_empty() {
            tr("Whitespace only", "仅检查空白字符").into()
        } else {
            self.check.join(" ")
        };
        let mut view = json!({"stage":stage,"demo":self.demo(),"cards":cards,"check":check});
        match &self.phase {
            Phase::Review => view["request"] = json!(self.request),
            Phase::Preparing(handle, cancelled) => {
                view["stopping"] = json!(*cancelled || handle.stopping())
            }
            Phase::Failed(e) => view["error"] = json!(e),
            Phase::Active(rows) => {
                let done = stage == "results";
                view["rows"] = json!(rows.each_ref().map(|r| r.view(done)));
                view["save"] = json!(rows.iter().find_map(|r| r.desk.save.as_ref().map(|s| s.id)));
                if done && rows.iter().all(|r| r.selectable()) {
                    view["identical"] = json!(rows[0].desk.patch == rows[1].desk.patch);
                }
            }
        }
        view
    }

    fn start(&mut self, source: &Desk, hook: super::super::scheduler::Dispatch) -> Result<()> {
        let origin = CopyIdentity::of(source);
        let expected = source.patch.clone();
        let access = source.access;
        let local = source.local;
        let demo = self.demo();
        let [left, right] = self.names.clone();
        let [a, b] = self.agents.clone();
        let scheduler = source.scheduler.clone();
        let check = self.check;
        let handle = source.scheduler.spawn_after(
            hook,
            move |_, signal: &AtomicBool| -> Result<Prepared> {
                let verify_parent = || -> Result<()> {
                    if signal.load(Ordering::Acquire) {
                        return Err("Stopped".into());
                    }
                    let parent = origin.verify(&expected)?;
                    if checks::check_spec(&parent.work(), access.commands, demo) != check {
                        return Err(changed().into());
                    }
                    Ok(())
                };
                verify_parent()?;
                let root = &origin.root;
                let save =
                    Save::create(root, &origin.name, tr("Before comparison", "双方案竞赛前"))?;
                let fork = |target: &str, agent: Agent| -> Result<Desk> {
                    if signal.load(Ordering::Acquire) {
                        return Err("Stopped".into());
                    }
                    let task = save.load(root, target)?;
                    let mut d = Desk::from_task(
                        root,
                        access,
                        demo,
                        local,
                        target.into(),
                        task,
                        scheduler.clone(),
                    )?;
                    if d.blocked || d.base != origin.base || d.patch != expected {
                        return Err(changed().into());
                    }
                    d.select_agent(agent);
                    Ok(d)
                };
                // Task::build uses a common staging path. Finish both restores and
                // preflight checks before either model can consume a turn.
                let [a, b] = [fork(&left, a)?, fork(&right, b)?];
                verify_parent()?;
                let turns = [PreparedTurn::prepare(&a)?, PreparedTurn::prepare(&b)?];
                let [left, right] = turns;
                Ok((save, [(a, left), (b, right)]))
            },
        )?;
        self.phase = Phase::Preparing(handle, false);
        Ok(())
    }

    fn poll(&mut self, source: &Desk) {
        match &mut self.phase {
            Phase::Preparing(handle, _) if handle.done() => {
                let Phase::Preparing(handle, stopped) =
                    std::mem::replace(&mut self.phase, Phase::Review)
                else {
                    unreachable!()
                };
                let prepared = handle.finish();
                let request = std::mem::take(&mut self.request);
                self.phase = match prepared {
                    _ if stopped || (!self.demo() && !source.access.can_request_network) => {
                        Phase::Failed(
                            tr("Stopped before model execution.", "已在模型启动前停止。").into(),
                        )
                    }
                    Err(e) => Phase::Failed(e.to_string()),
                    Ok((save, [left, right])) => Phase::Active(Box::new([
                        Candidate::start(left, &save, request.clone(), self.check, self.demo()),
                        Candidate::start(right, &save, request, self.check, false),
                    ])),
                };
            }
            Phase::Active(rows) => {
                for row in rows.iter_mut() {
                    row.poll(!source.patch.is_empty());
                }
            }
            _ => (),
        }
    }

    fn stop(&mut self, side: Option<usize>) {
        match &mut self.phase {
            Phase::Preparing(handle, cancelled) => {
                *cancelled = true;
                handle.cancel();
            }
            Phase::Active(rows) => {
                for (i, row) in rows.iter().enumerate() {
                    if side.is_none_or(|s| s == i) {
                        row.cancel();
                    }
                }
            }
            _ => (),
        }
    }
}

impl Drop for Race {
    fn drop(&mut self) {
        // Signal both jobs before waiting for either one on window close.
        self.stop(None);
    }
}

impl Workspace {
    pub(super) fn plan_race(&mut self, is_demo: bool, msg: &Value) -> Result<()> {
        if msg["revision"] != self.revision {
            return Err(invalid().into());
        }
        let agents = if is_demo {
            self.open(demo::project()?, true)?;
            [Agent::Demo, Agent::Demo]
        } else {
            if !self.access.can_request_network
                || !matches!(self.mode, Mode::Codex | Mode::OpenCode)
            {
                return Err(tr("Choose an agent first.", "请在运行方式中选择助手。").into());
            }
            let Some([a, b]) = msg["models"].as_array().map(Vec::as_slice) else {
                return Err(invalid().into());
            };
            let pair = [self.contender(a)?, self.contender(b)?];
            let same = match (pair[0].profile(), pair[1].profile()) {
                (None, None) => true,
                (Some(a), Some(b)) => a.model == b.model && a.base == b.base,
                _ => false,
            };
            if same {
                return Err(tr(
                    "Choose two different models.",
                    "请选择两个不同的模型或服务。",
                )
                .into());
            }
            pair
        };
        let d = self.desk.as_ref().ok_or(invalid())?;
        if d.blocked
            || !matches!(d.page, Page::Write | Page::Results)
            || (!is_demo && !d.agent.supports_roles())
        {
            return Err(invalid().into());
        }
        let names = pair_names(&Task::list(&d.root)?);
        let check = checks::check_spec(&d.current()?.work(), d.access.commands, is_demo);
        let prompt = if is_demo {
            self.chats.prepare(d, &json!({"prompt":""}))?
        } else {
            self.chats.prepare(d, msg)?
        };
        let request = if is_demo {
            prompt
        } else {
            Desk::scoped_request(&prompt, "")
        };
        self.race = Some(Race {
            agents,
            names,
            check,
            request,
            phase: Phase::Review,
        });
        Ok(())
    }

    pub(super) fn stop_race(&mut self) {
        if let Some(race) = &mut self.race {
            race.stop(None);
            if matches!(race.phase, Phase::Review) {
                self.chats.cancel();
                self.race = None;
            }
        }
    }

    pub(super) fn handle_race(&mut self, cmd: Action, msg: &Value) -> Result<Value> {
        let race = self.race.as_mut().ok_or(invalid())?;
        let d = self.desk.as_mut().ok_or(invalid())?;
        if cmd == Action::Poll {
            race.poll(d);
            return Ok(race.view());
        }
        if msg["revision"] != self.revision {
            return Err(invalid().into());
        }
        match cmd {
            Action::Start if matches!(race.phase, Phase::Review) => {
                if !race.demo() && !self.access.can_request_network {
                    return Err(invalid().into());
                }
                let hook = self.chats.track(
                    d,
                    super::recovery::Kind::Race,
                    race.agents.iter().map(|a| a.title().into()).collect(),
                    race.names.to_vec(),
                )?;
                if let Err(e) = race.start(d, hook) {
                    self.chats.journal.retire(Some(&super::board::desk_id(d)));
                    return Err(e);
                }
            }
            Action::Stop if race.running() => {
                let target = if msg["side"].is_null() {
                    None
                } else {
                    Some(side(msg)?)
                };
                race.stop(target);
                if target.is_none() {
                    self.chats.journal.retire(Some(&super::board::desk_id(d)));
                }
            }
            Action::Exit if !race.running() => {
                self.chats.cancel();
                self.chats.include = false;
                self.race = None;
            }
            Action::Diff if !race.running() => {
                let Phase::Active(rows) = &race.phase else {
                    return Err(invalid().into());
                };
                let left = rows[0].reviewed_task()?;
                let right = rows[1].reviewed_task()?;
                let patch = left.patch(Some(&right))?;
                Desk::check_size(&patch)?;
                return Ok(json!({"patch":String::from_utf8_lossy(&patch)}));
            }
            Action::Pick if !race.running() => {
                let i = side(msg)?;
                let Phase::Active(rows) = &mut race.phase else {
                    return Err(invalid().into());
                };
                if !rows[i].selectable() {
                    return Err(invalid().into());
                }
                rows[i].reviewed_task()?;
                snapshot::verify(&d.root, &d.base)?;
                if d.current()?.patch(None)? != d.patch {
                    return Err(changed().into());
                }
                let chosen = &mut rows[i];
                if chosen.desk.agent != Agent::Demo {
                    self.history.remember(&d.root, &chosen.desk.name)?;
                }
                self.chats.choose(&chosen.desk, chosen.ms);
                std::mem::swap(d, &mut chosen.desk);
                d.access = self.access;
                d.notice = tr(
                    "Selected this copy. Both copies are kept. Review before applying.",
                    "已选用此副本，两个方案都已保留。请核对完整差异后再写回。",
                )
                .into();
                self.race = None;
                self.sync_agent()?;
            }
            _ => return Err(invalid().into()),
        }
        Ok(self.changed_state())
    }
}
