//! One consent, a fixed sequence and a single writer. The plan is kept in
//! Rust until approved. Only the implementation checkout may be imported.
mod member;
#[cfg(test)]
mod queue_tests;
mod roster;

use super::super::{
    checks,
    job::{CopyIdentity, Outcome, changed},
    smart::Finding,
};
use super::recovery::{Journal, Step};
use super::{Agent, Desk, Page, Policy, Workspace, adapter, demo};
use crate::{Result, Task, protection, save::Save, snapshot, tr};
use member::{Member, Role};
use roster::Roster;
use serde_json::{Value, json};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::SyncSender,
};

pub(super) struct Plan {
    roster: Roster,
    request: String,
    check: &'static [&'static str],
    demo: bool,
}

struct Run {
    journal: Journal,
    room: super::room::Room,
    task: Task,
    target: CopyIdentity,
    before: Vec<u8>,
    policy: Policy,
}

fn check_label() -> &'static str {
    tr("Offline checks", "离线检查")
}

fn cancelled(stop: &AtomicBool) -> Result<()> {
    if stop.load(Ordering::Acquire) {
        return Err(tr("Stopped.", "已停止。").into());
    }
    Ok(())
}

fn clean(text: &str) -> Result<()> {
    if text.trim().is_empty() || protection::credential_literal(text) {
        return Err(tr(
            "Empty or sensitive handoff. Further sharing stopped.",
            "交接内容为空或疑似包含密钥，已停止后续传递。",
        )
        .into());
    }
    Ok(())
}

impl Run {
    fn current(&self, expected: &[u8]) -> Result<()> {
        self.target.verify(expected).map(|_| ())
    }
}

impl Plan {
    pub fn view(&self) -> Value {
        let check = if self.demo {
            tr("Demo source check", "演示源码检查").into()
        } else if self.check.is_empty() {
            tr("Whitespace only", "仅检查空白字符").into()
        } else {
            self.check.join(" ")
        };
        json!({
            "request":self.request, "demo":self.demo, "check":check,
            "repairs":self.roster.repairs, "maxCalls":self.roster.max_calls(),
            "members":self.roster.members().iter().map(Member::view).collect::<Vec<_>>(),
        })
    }

    // Validate both before saving and when the scheduled worker gets a turn.
    fn validate(&self, run: &Run) -> Result<()> {
        run.current(&run.before)?;
        if !matches!(run.policy, Policy::Sandbox(_))
            || checks::check_spec(&run.task.work(), run.policy, self.demo) != self.check
        {
            return Err(changed().into());
        }
        if !run.task.native() && !run.before.is_empty() {
            snapshot::check_edits(&run.task.work(), &run.before)?;
        }
        Ok(())
    }

    fn execute(
        self,
        run: Run,
        tx: &SyncSender<&'static str>,
        stop: &AtomicBool,
    ) -> Result<Outcome> {
        cancelled(stop)?;
        self.validate(&run)?;
        cancelled(stop)?;
        let planner = self.roster.planner();
        let builder = self.roster.builder();
        let direct = planner.is_none() && builder.is_some();
        let mut plan = String::new();
        let mut extra = Value::Null;
        if let Some(planner) = planner {
            run.journal.step(&run.target.name, Step::Plan, 0);
            plan = planner.invoke(&run, &run.before, &self.request, &Value::Null, tx, stop)?;
            run.room
                .record("plan", planner.name(), Role::Plan.label(), &plan);
            run.current(&run.before)?;
            extra = json!({"plan":plan});
        }
        let mut previous = run.before.clone();
        for round in 0..=self.roster.repairs {
            cancelled(stop)?;
            let mut report = String::new();
            let mut implementation = String::new();
            if round > 0 {
                run.room.retry(round)
            }
            if let Some(builder) = builder {
                run.journal.step(&run.target.name, Step::Build, round);
                run.current(&previous)?;
                implementation =
                    builder.invoke(&run, &previous, &self.request, &extra, tx, stop)?;
                run.room.record(
                    "build",
                    builder.name(),
                    Role::Build.label(),
                    &implementation,
                );
                if let Some(planner) = planner {
                    report = format!(
                        "\n\n## {} · {}\n{}\n\n## {} · {}\n{}",
                        Role::Build.label(),
                        builder.name(),
                        implementation,
                        Role::Plan.label(),
                        planner.name(),
                        plan
                    );
                }
            }
            cancelled(stop)?;
            let patch = run.task.patch(None)?;
            let no_edits = planner.is_some() && patch == previous;
            if builder.is_none() && patch != previous {
                return Err(changed().into());
            }
            Desk::check_size(&patch)?;
            run.current(&patch)?;
            cancelled(stop)?;
            run.room.checking();
            run.journal.step(&run.target.name, Step::Check, round);
            let _ = tx.try_send(check_label());
            let (check, finding, log) = if self.demo {
                // First launch must work even on a machine without a shell or Rust.
                demo_source_check(&run.task)
            } else {
                checks::verify(
                    &run.task,
                    &run.target.name,
                    run.policy,
                    false,
                    self.check,
                    stop,
                )
            }
            .unwrap_or_else(|e| {
                (
                    tr("Check unavailable", "未能完成检查").into(),
                    Finding::Blocked,
                    e.to_string(),
                )
            });
            cancelled(stop)?;
            run.current(&patch)?;
            run.room.record(
                "check",
                "mOne",
                check_label(),
                &if check == finding.label() {
                    check.clone()
                } else {
                    format!("{} · {}", check, finding.label())
                },
            );
            if direct {
                return Ok(Outcome {
                    summary: implementation,
                    check,
                    finding,
                    log,
                    review: None,
                });
            }
            // Reviews in a pass see the same files, never another reviewer's reply.
            let handoff = review_data(&patch).map(|diff| {
                json!({
                    "plan": plan,
                    "implementation": implementation,
                    "check": check,
                    "result": finding.label(),
                    "implementation_changed_files": planner.is_some() && !no_edits,
                    "diff": diff,
                })
            });
            let mut verdict = Verdict::Accept;
            let mut summary = String::new();
            let mut feedback = Vec::new();
            let mut complete = true;
            run.journal.step(&run.target.name, Step::Review, round);
            for (index, reviewer) in self.roster.reviewers().enumerate() {
                cancelled(stop)?;
                if index > 0 {
                    let _ = tx.try_send(tr("Next reviewer", "下一位审查者"));
                }
                let outcome = match &handoff {
                    Ok(data) => reviewer.invoke(&run, &patch, &self.request, data, tx, stop),
                    Err(e) => Err(e.to_string().into()),
                };
                cancelled(stop)?;
                run.current(&patch)?;
                let (decision, details) = match outcome {
                    Ok(text) => review_result(&text),
                    Err(e) => (Verdict::Incomplete, e.to_string()),
                };
                verdict = verdict.max(decision);
                if decision == Verdict::Changes {
                    feedback.push(json!({"reviewer":reviewer.name(),"request":details}));
                }
                if matches!(decision, Verdict::Incomplete | Verdict::Unclear) {
                    complete = false;
                }
                run.room
                    .record(decision.kind(), reviewer.name(), decision.label(), &details);
                summary.push_str(&format!(
                    "## {} · {}\n{}\n\n",
                    decision.label(),
                    reviewer.name(),
                    details
                ));
            }
            let stalled = round > 0 && no_edits;
            if round < self.roster.repairs && complete && !feedback.is_empty() && !stalled {
                extra = json!({"plan":plan,"previous_implementation":implementation,"changes_requested":feedback,
                    "check":finding.label(),"repair_round":round+1});
                clean(&extra.to_string())?;
                previous = patch;
                continue;
            }
            if verdict == Verdict::Changes && self.roster.repairs > 0 {
                let reason = if !complete {
                    tr(
                        "Review incomplete. Automatic repair stopped.",
                        "部分审查未完成或结论不明确，已停止返工。",
                    )
                } else if stalled {
                    tr(
                        "No new edits. Automatic repair stopped.",
                        "返工未产生新改动，已停止重试。",
                    )
                } else {
                    tr(
                        "Repair limit reached. Review manually.",
                        "已达到返工上限，请人工核对。",
                    )
                };
                run.room.record("system", "mOne", "", reason);
                summary.push_str(reason);
                summary.push_str("\n\n");
            }
            summary.push_str(&format!(
                "**{}** · {}{}",
                check_label(),
                finding.label(),
                report
            ));
            if no_edits {
                let notice = tr(
                    "No edits this pass. Checks reflect the starting files.",
                    "本轮没有新增改动，检查结果仅反映原有文件。",
                );
                summary.insert_str(0, &format!("**{notice}**\n\n"));
                run.room.record("system", "mOne", "", notice);
            }
            return Ok(Outcome {
                review: Some((verdict.label(), patch)),
                summary,
                check,
                finding,
                log,
            });
        }
        Err("Invalid repair count".into())
    }
}

fn demo_source_check(task: &Task) -> Result<(String, Finding, String)> {
    let src = task.work().join("src");
    crate::directory(&src)?;
    let path = src.join("lib.rs");
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() > 65536 {
        return Err("Invalid demo file".into());
    }
    let code = std::fs::read_to_string(path)?;
    let ok = code.contains("let threshold = 5000;") && code.contains("cents >= threshold");
    Ok((
        tr("Demo source check", "演示源码检查").into(),
        if ok { Finding::Passed } else { Finding::Failed },
        tr("Looked for `let threshold = 5000;` and `cents >= threshold` in src/lib.rs. No tests executed.",
           "检查 src/lib.rs 是否包含 `let threshold = 5000;` 和 `cents >= threshold`。未执行测试。").into()
    ))
}

fn review_data(patch: &[u8]) -> Result<&str> {
    if patch.len() > 48 * 1024
        || patch.split(|b| *b == b'\n').any(|s| {
            s == b"GIT binary patch"
                || s.starts_with(b"Binary or large file: ")
                || s.starts_with(b"Binary files ")
        })
    {
        return Err(tr(
            "Binary or large change. Inspect the full diff manually.",
            "改动含二进制文件或超过 48 KiB，请人工审查完整差异。",
        )
        .into());
    }
    let diff = std::str::from_utf8(patch).map_err(|_| "Non-UTF-8 diff")?;
    if !diff.is_empty() {
        clean(diff)?;
    }
    Ok(diff)
}

// Only unanimous, well-formed approvals count as acceptance.
#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd, Debug)]
enum Verdict {
    Accept,
    Unclear,
    Incomplete,
    Changes,
}

impl Verdict {
    fn kind(self) -> &'static str {
        match self {
            Self::Accept => "accept",
            Self::Changes => "changes",
            Self::Unclear => "unclear",
            Self::Incomplete => "incomplete",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Accept => tr("Reviewer recommends acceptance", "审查建议采纳"),
            Self::Unclear => tr("Review needs confirmation", "审查结论待确认"),
            Self::Incomplete => tr("Review incomplete", "审查未完成"),
            Self::Changes => tr("Reviewer requests changes", "审查建议修改"),
        }
    }
}

fn review_result(text: &str) -> (Verdict, String) {
    let mut lines = text.lines();
    let first = lines.next().unwrap_or_default().trim();
    let details = lines.collect::<Vec<_>>().join("\n");
    if !details.trim().is_empty() {
        match first {
            "APPROVE" => return (Verdict::Accept, details),
            "CHANGES_REQUESTED" => return (Verdict::Changes, details),
            _ => (),
        }
    }
    (Verdict::Unclear, text.to_owned())
}

impl Workspace {
    pub(super) fn team_info(&self) -> Result<Value> {
        let d = self.desk.as_ref().ok_or("Open a project")?;
        let mut library = self.library.view()?;
        library["adapters"] = adapter::catalog(self.dir.as_deref(), &d.root);
        library["detected"] = super::discovery::catalog(Some(&d.root));
        library["peers"] = self
            .hub
            .as_ref()
            .map(|h| h.list()["members"].clone())
            .unwrap_or_else(|| json!([]));
        library["resources"] = super::resources::list(&d.root);
        library["revision"] = json!(self.revision);
        Ok(library)
    }

    pub(super) fn review_team(&mut self, msg: &Value, is_demo: bool) -> Result<()> {
        if msg["revision"] != self.revision {
            return Err(changed().into());
        }
        if is_demo {
            self.open(demo::project()?, true)?;
        } else if !self.access.can_request_network {
            return Err(tr("Offline lock enabled.", "已锁定离线。").into());
        }
        let d = self.desk.as_ref().ok_or("Open a project")?;
        if d.blocked
            || !matches!(d.page, Page::Write | Page::Results)
            || (d.agent == Agent::Demo) != is_demo
        {
            return Err(changed().into());
        }
        let task = d.current()?;
        let roster = Roster::prepare(self, d, msg, is_demo)?;
        let memory = if is_demo {
            String::new()
        } else {
            self.library.memory(msg)?
        };
        let check = checks::check_spec(&task.work(), d.access.commands, is_demo);
        let prompt = if is_demo {
            self.chats.prepare_for(d, &json!({"prompt":""}), true)?
        } else {
            self.chats.prepare_for(d, msg, true)?
        };
        let request = format!("{prompt}{memory}");
        self.chats.include = false;
        self.plan = Some(Plan {
            roster,
            request,
            check,
            demo: is_demo,
        });
        Ok(())
    }

    pub(super) fn start_team(&mut self) -> Result<()> {
        let plan = self.plan.as_ref().ok_or("Missing plan")?;
        let d = self.desk.as_mut().ok_or("Select project")?;
        if !plan.demo && !self.access.can_request_network {
            return Err("Offline".into());
        }
        let slots = plan.roster.slots();
        let room = super::room::Room::new(&slots, plan.demo);
        let task = d.current()?;
        let run = Run {
            journal: self.chats.journal.clone(),
            room: room.clone(),
            target: CopyIdentity::of(d),
            before: d.patch.clone(),
            policy: d.access.commands,
            task,
        };
        plan.validate(&run)?;
        let save = Save::create(
            &run.target.root,
            &run.target.name,
            tr("Before team", "团队协作前"),
        )?;
        // A standalone review must not replace the last edit's undo point.
        let previous = if plan.roster.builder().is_none() {
            Some(d.save.clone())
        } else {
            None
        };
        let hook = self.chats.track(
            d,
            super::recovery::Kind::Team,
            slots.iter().map(|(_, name)| name.clone()).collect(),
            vec![],
        )?;
        let plan = self.plan.take().unwrap();
        let steps = plan.roster.timeline(slots);
        let job = d
            .scheduler
            .spawn_after(hook, move |tx, stop| plan.execute(run, tx, stop))
            .inspect_err(|_| self.chats.cancel())?;
        self.room = Some(room);
        self.chats.set_team(steps);
        d.notice.clear();
        d.begin(job, save);
        if let Some(restore) = previous {
            d.save = restore;
        }
        Ok(())
    }
}
