//! An approved turn captures the selected agent and copy at submission.
//! A queued turn must still match this snapshot when its worker starts.
use super::{
    Agent, Desk,
    agents::{Invocation, Purpose},
    checks,
    scheduler::{Dispatch, Handle},
    smart::Finding,
};
use crate::{Result, Task, sandbox::Policy, save::Save, snapshot, tr};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::SyncSender,
    },
    time::SystemTime,
};

pub(super) type Job = Handle<Outcome>;

pub(super) struct Outcome {
    #[cfg(windows)]
    pub review: Option<(&'static str, Vec<u8>)>,
    pub summary: String,
    pub check: String,
    pub finding: Finding,
    pub log: String,
}

/// Identity is tied to this incarnation of a copy. A matching name alone is
/// insufficient after a copy is replaced or rebased while waiting.
pub(super) struct CopyIdentity {
    pub(super) root: PathBuf,
    pub(super) name: String,
    stamp: SystemTime,
    pub(super) base: String,
}

pub(super) fn changed() -> &'static str {
    tr(
        "Files changed. Reopen the project and review.",
        "文件已变化，请重开项目核对。",
    )
}

impl CopyIdentity {
    pub(super) fn of(desk: &Desk) -> Self {
        Self {
            root: desk.root.clone(),
            name: desk.name.clone(),
            base: desk.base.clone(),
            stamp: desk.stamp,
        }
    }

    pub(super) fn verify(&self, expected: &[u8]) -> Result<Task> {
        let task = Task::open(&self.root, &self.name)?;
        if task.base != self.base || task.created()? != self.stamp || task.patch(None)? != expected
        {
            return Err(changed().into());
        }
        snapshot::verify(&self.root, &self.base)?;
        Ok(task)
    }
}

/// Built only after preflight. A comparison prepares both sides before
/// submitting either and consumes each prepared turn exactly once.
pub(super) struct PreparedTurn {
    target: CopyIdentity,
    agent: Agent,
    expected: Vec<u8>,
    policy: Policy,
}

impl Job {
    pub(super) fn start(desk: &Desk, dispatch: Dispatch) -> Result<(Self, Save)> {
        let turn = PreparedTurn::prepare(desk)?;
        let save = desk.agent.checkpoint(&desk.root, &desk.name)?;
        let job = turn.submit(&desk.scheduler, desk.request_text(), None, false, dispatch)?;
        Ok((job, save))
    }
}

impl PreparedTurn {
    pub(super) fn prepare(desk: &Desk) -> Result<Self> {
        if desk.blocked {
            return Err(changed().into());
        }
        let target = CopyIdentity::of(desk);
        let task = target.verify(&desk.patch)?;
        if desk.agent.online() {
            if !task.native() && !desk.patch.is_empty() {
                snapshot::check_edits(&task.work(), &desk.patch)?;
            }
            if !desk.access.can_request_network
                || !matches!(desk.access.commands, Policy::Sandbox(_))
            {
                return Err(tr("Offline lock enabled.", "已锁定离线。").into());
            }
            desk.agent.validate_target()?;
        }

        Ok(Self {
            target,
            agent: desk.agent.clone(),
            expected: desk.patch.clone(),
            policy: desk.access.commands,
        })
    }

    pub(super) fn submit(
        self,
        scheduler: &super::Scheduler,
        prompt: String,
        fixed_check: Option<&'static [&'static str]>,
        price_only: bool,
        dispatch: Dispatch,
    ) -> Result<Job> {
        scheduler.spawn_after(dispatch, move |tx, stop| {
            self.execute(prompt, fixed_check, price_only, tx, stop)
        })
    }

    fn execute(
        self,
        prompt: String,
        fixed_check: Option<&'static [&'static str]>,
        price_only: bool,
        tx: &SyncSender<&'static str>,
        stop: &AtomicBool,
    ) -> Result<Outcome> {
        let task = self.target.verify(&self.expected)?;
        let demo = self.agent == Agent::Demo;
        if fixed_check
            .is_some_and(|spec| spec != checks::check_spec(&task.work(), self.policy, demo))
        {
            return Err(changed().into());
        }
        let summary = self.agent.invoke(
            Invocation {
                task: &task,
                prompt,
                policy: self.policy,
                progress: tx,
                stop,
            },
            Purpose::Turn { price_only },
        )?;
        if stop.load(Ordering::Acquire) {
            return Err("Stopped".into());
        }
        let _ = tx.try_send(tr("Checking the copy offline", "正在离线检查副本"));
        let spec =
            fixed_check.unwrap_or_else(|| checks::check_spec(&task.work(), self.policy, demo));
        let (check, finding, log) =
            checks::verify(&task, &self.target.name, self.policy, demo, spec, stop).unwrap_or_else(
                |e| {
                    (
                        tr("Check unavailable", "未能完成检查").into(),
                        Finding::Blocked,
                        e.to_string(),
                    )
                },
            );
        Ok(Outcome {
            #[cfg(windows)]
            review: None,
            summary,
            check,
            finding,
            log,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Access, Projects, Scheduler};
    use super::*;
    use crate::tui::demo;
    use std::{fs, sync::mpsc, time::Duration};

    #[test]
    fn queued_demo_cannot_edit_files_that_changed_after_approval() {
        let root = demo::project().unwrap();
        let mut d = Desk::new(
            &root,
            Access::studio(Policy::Host).unwrap(),
            &Projects::default(),
            true,
        )
        .unwrap();
        d.scheduler = Scheduler::new(1);
        let (release, gate) = mpsc::channel();
        let hold = d
            .scheduler
            .spawn(move |_, _| Ok(gate.recv_timeout(Duration::from_secs(10))?))
            .unwrap();
        let source = root.join("src/lib.rs");
        let initial = fs::read_to_string(&source).unwrap();
        let file = d.current().unwrap().work().join("src/lib.rs");
        let (job, _) = Job::start(&d, None).unwrap();
        assert!(job.queued());
        let edited = format!("{initial}\n// edited during the wait\n");
        fs::write(&file, &edited).unwrap();
        release.send(()).unwrap();
        hold.finish().unwrap();
        assert_eq!(job.finish().err().unwrap().to_string(), changed());
        assert_eq!(fs::read_to_string(&file).unwrap(), edited);
        assert_eq!(fs::read_to_string(&source).unwrap(), initial);
        fs::remove_dir_all(root).unwrap();
    }
}
