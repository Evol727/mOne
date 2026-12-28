//! Commands shared by the terminal and desktop, independent of key bindings.
//! Each view checks that the user saw the current review before approving it.
use super::{Agent, Desk, Page, Projects, job, models, next_name, scheduler::Dispatch};
use crate::{Result, Task, save::Save, tr};

impl Page {
    pub(super) fn awaiting_decision(self) -> bool {
        matches!(self, Self::Consent | Self::Apply | Self::Discard)
    }
}

impl Desk {
    pub(super) fn lock_offline(&mut self) -> Result<()> {
        self.access.lock()?;
        self.models = models::Picker::default();
        self.coach = None;
        self.stop();
        self.choices.retain(|a| !a.online());
        self.last_reply.clear();
        self.include_reply = false;
        self.agent = self.choices[0].clone();
        if matches!(self.page, Page::Consent | Page::Chats | Page::Agents) {
            self.change_page(Page::Write)
        }
        self.notice = tr("Offline until exit.", "已锁定离线，退出前有效。").into();
        Ok(())
    }

    pub(super) fn stop(&self) {
        if let Some(job) = &self.job {
            job.cancel();
        }
    }

    /// Online work stops at consent. Only the demo and local checks run immediately.
    pub(super) fn review_task(&mut self) -> Result<()> {
        if self.page != Page::Write {
            return Err("Review pending edits".into());
        }
        self.notice.clear();
        if !self.agent.online() {
            return self.start_local(None);
        }
        if self.prompt.trim().is_empty() {
            self.notice = tr("Describe your task first.", "请先输入需求。").into();
        } else if crate::protection::credential_literal(&self.request_text()) {
            self.notice = tr(
                "Possible secret. Remove it before sending.",
                "疑似粘贴了密钥，已阻止发送。请先移除密钥。",
            )
            .into();
        } else if self.agent.profile().is_some_and(|p| !p.ready()) {
            self.notice = tr(
                "F8 · Enter the API key for this session.",
                "请按 F8 补充本次使用的 API Key。",
            )
            .into();
            self.models.show();
        } else if matches!(self.agent, Agent::Isolated(_)) && !crate::connector::available() {
            self.notice = tr(
                "API key and curl needed. F7 selects another mode.",
                "缺少 API 密钥或 curl。按 F7 选择其他模式。",
            )
            .into();
        } else {
            self.change_page(Page::Consent);
        }
        Ok(())
    }

    pub(super) fn start_local(&mut self, dispatch: Dispatch) -> Result<()> {
        if self.agent.online() || !matches!(self.page, Page::Write | Page::Results) {
            return Err("Local run unavailable".into());
        }
        self.launch(dispatch)
    }

    fn launch(&mut self, dispatch: Dispatch) -> Result<()> {
        let (job, save) = job::Job::start(self, dispatch)?;
        self.begin(job, save);
        Ok(())
    }

    pub(super) fn begin(&mut self, job: job::Job, save: Save) {
        self.save = Some(save);
        self.job = Some(job);
        self.events = vec![(0, tr("Files saved", "已存档"))];
        self.error.clear();
        self.outcome = None;
        self.change_page(Page::Running);
    }

    pub(super) fn poll(&mut self) {
        self.models.poll();
        if let Some(coach) = &mut self.coach {
            coach.poll();
        }
        let Some(job) = &self.job else { return };
        // Once finished, the worker cannot enqueue another event between
        // draining the channel and switching to the results page.
        let done = job.done();
        for event in job.events.try_iter() {
            if self.events.last().is_none_or(|(_, last)| *last != event) {
                if self.events.len() >= 64 {
                    self.events.remove(0);
                }
                self.events.push((job.elapsed().as_millis() as u64, event));
            }
        }
        if !done {
            return;
        }
        let job = self.job.take().expect("active job");
        self.change_page(Page::Results);
        match job.finish() {
            Ok(result) => {
                self.outcome = Some(result);
            }
            Err(e) => self.error = e.to_string(),
        }
        let previous = std::mem::take(&mut self.patch);
        if let Err(e) = self.refresh() {
            self.error = e.to_string();
            return;
        }
        self.changed_this_turn = previous != self.patch;
        #[cfg(windows)]
        if self
            .outcome
            .as_ref()
            .and_then(|o| o.review.as_ref())
            .is_some_and(|(_, patch)| patch != &self.patch)
        {
            self.outcome = None;
            self.blocked = true;
            self.error = tr(
                "Files changed after review. Reopen the project.",
                "审查后文件已变化，请重新打开项目。",
            )
            .into();
            return;
        }
        if self.agent.online() {
            if let Some(result) = &self.outcome {
                self.last_reply = result.summary.chars().take(2000).collect();
                self.include_reply = !self.last_reply.is_empty()
                    && !crate::protection::credential_literal(&self.last_reply);
            }
        }
    }

    pub(super) fn review_apply(&mut self) -> Result<()> {
        self.require_results()?;
        if !self.blocked && !self.patch.is_empty() {
            self.change_page(Page::Apply);
        }
        Ok(())
    }

    pub(super) fn review_restore(&mut self) -> Result<()> {
        self.require_results()?;
        if self.save.is_some() {
            self.change_page(Page::Discard);
        }
        Ok(())
    }

    fn require_results(&mut self) -> Result<()> {
        if self.page != Page::Results {
            return Err("Review the result first".into());
        }
        self.notice.clear();
        Ok(())
    }

    /// Consume the review before doing any I/O. A failed operation needs a fresh review.
    pub(super) fn decide(&mut self, approve: bool, history: &mut Projects) -> Result<()> {
        self.decide_with(approve, history, None)
    }

    pub(super) fn decide_with(
        &mut self,
        approve: bool,
        history: &mut Projects,
        dispatch: Dispatch,
    ) -> Result<()> {
        let page = self.page;
        if !page.awaiting_decision() {
            return Err("No pending review".into());
        }
        self.notice.clear();
        self.change_page(if page == Page::Consent {
            Page::Write
        } else {
            Page::Results
        });
        if !approve {
            return Ok(());
        }
        match page {
            Page::Consent => self.launch(dispatch)?,
            Page::Apply if !self.blocked => {
                self.current()?.apply_reviewed(&self.root, &self.patch)?;
                self.change_page(Page::Applied);
            }
            Page::Discard => self.restore(history)?,
            _ => (),
        }
        Ok(())
    }

    pub(super) fn refine(&mut self, history: &mut Projects) -> Result<()> {
        if self.page == Page::Applied {
            self.notice.clear();
            if self.agent == Agent::Demo {
                return Ok(());
            }
            let mut next = Self::new(&self.root, self.access, history, false)?;
            // Other copies may still own slots when returning to an applied copy.
            next.scheduler = self.scheduler.clone();
            next.models = self.models.settings();
            next.use_model();
            if next.choices.contains(&self.agent) {
                next.agent = self.agent.clone();
            }
            history.remember(&self.root, &next.name)?;
            next.notice = tr(
                "Ready with the latest project files.",
                "已接上写回后的文件，可以开始下一项任务。",
            )
            .into();
            *self = next;
        } else {
            self.require_results()?;
            if self.can_refine() {
                if self.outcome.is_some() {
                    self.prompt.clear();
                    self.cursor = 0;
                }
                self.change_page(Page::Write);
            }
        }
        Ok(())
    }

    fn restore(&mut self, history: &mut Projects) -> Result<()> {
        let save = self.save.as_ref().ok_or("Missing save")?;
        let name = next_name(&Task::list(&self.root)?);
        let task = save.load(&self.root, &name)?;
        self.stamp = task.created()?;
        self.name = name;
        self.save = None;
        self.outcome = None;
        self.error.clear();
        self.prompt.clear();
        self.cursor = 0;
        self.change_page(Page::Write);
        self.refresh()?;
        self.last_reply.clear();
        self.include_reply = false;
        if self.agent != Agent::Demo {
            history.remember(&self.root, &self.name)?
        }
        self.notice = tr(
            "Restored files in a new copy. Previous copy kept.",
            "已从本轮前的存档恢复，原副本仍保留。",
        )
        .into();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{sandbox::Policy, tui::Access};
    use std::fs;

    #[test]
    fn approval_cannot_outlive_consent_or_switch_to_a_different_action() {
        let root = crate::demo::create_temp_project("workflow-consent").unwrap();
        let mut history = Projects::default();
        let access = Access::studio(Policy::Host).unwrap();
        let mut desk = Desk::new(&root, access, &history, false).unwrap();
        desk.select_agent(Agent::ChatGpt(root.join("mock-cli")));
        desk.prompt = "Review the draft".into();
        assert!(desk.start_local(None).is_err());
        desk.review_task().unwrap();
        assert_eq!(desk.page, Page::Consent);
        assert!(desk.review_apply().is_err());
        assert!(desk.review_restore().is_err());
        assert!(desk.refine(&mut history).is_err());
        desk.decide(false, &mut history).unwrap();
        assert!(desk.decide(true, &mut history).is_err());
        desk.review_task().unwrap();
        desk.lock_offline().unwrap();
        assert!(desk.decide(true, &mut history).is_err());
        assert!(desk.job.is_none() && desk.save.is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_apply_consumes_the_approval_even_if_files_are_reverted() {
        let root = crate::demo::create_temp_project("workflow-apply").unwrap();
        let mut history = Projects::default();
        let access = Access::studio(Policy::Host).unwrap();
        let mut desk = Desk::new(&root, access, &history, false).unwrap();
        let file = desk.current().unwrap().work().join("draft.txt");
        fs::write(&file, "reviewed").unwrap();
        desk.refresh().unwrap();
        desk.change_page(Page::Results);
        desk.review_apply().unwrap();
        assert_eq!(desk.page, Page::Apply);
        fs::write(&file, "not reviewed").unwrap();
        assert!(desk.decide(true, &mut history).is_err());
        assert_eq!(desk.page, Page::Results);
        fs::write(&file, "reviewed").unwrap();
        assert!(desk.decide(true, &mut history).is_err());
        assert!(!root.join("draft.txt").exists());
        desk.review_apply().unwrap();
        desk.decide(true, &mut history).unwrap();
        assert_eq!(
            fs::read_to_string(root.join("draft.txt")).unwrap(),
            "reviewed"
        );
        fs::remove_dir_all(root).unwrap();
    }
}
