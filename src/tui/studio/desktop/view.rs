//! Project just the fields the desktop needs. Never serialize the settings
//! book, keys or sealed credentials. The large values below move into place.
use super::{Agent, Desk, Page, Workspace, board, race, session::RunProgress, team};
use crate::{settings, tui::smart::Finding};
use serde_json::{Value, json};

impl Workspace {
    pub(super) fn state(&self) -> Value {
        let mut state = json!({
            "version": env!("CARGO_PKG_VERSION"),
            "lang": settings::current_language().code,
            "online": self.access.can_request_network,
            "cli": self.cli,
            "opencode": self.opencode,
            "sandbox": self.sandbox,
            "isolatedReady": crate::connector::available(),
            "mode": self.mode,
            "config": self.dir.is_some(),
            "selected": self.book.selected,
            "revision": self.revision,
            "background": self.board.running(),
            "prefs": self.prefs,
        });
        state["projects"] = self
            .history
            .items
            .iter()
            .filter(|p| !super::projects::legacy_sample(&p.path))
            .map(|p| {
                json!({
                    "label": p.label, "path": p.path, "favorite": p.favorite, "copy": p.selected,
                })
            })
            .collect();
        state["models"] = self
            .book
            .profiles
            .iter()
            .map(|p| {
                json!({
                    "model": p.model, "base": p.base, "wire": p.wire,
                    "ready": p.ready(), "hasKey": p.has_key(), "temporary": p.session_only(),
                })
            })
            .collect();
        state["task"] = self
            .desk
            .as_ref()
            .map_or(Value::Null, |d| self.task_view(d));
        state["room"] = self.room.as_ref().map_or(Value::Null, |r| r.snapshot(0));
        state["team"] = self.plan.as_ref().map_or(Value::Null, team::Plan::view);
        state["race"] = self.race.as_ref().map_or(Value::Null, race::Race::view);
        state
    }

    fn task_view(&self, d: &Desk) -> Value {
        let profile = d.agent.profile();
        let outcome = d.outcome.as_ref();
        let mut task = json!({
            "page": format!("{:?}", d.page),
            "root": d.root,
            "label": d.project_label,
            "copy": d.name,
            "copyId": board::desk_id(d),
            "base": d.base,
            "work": d.root.join(".fon/tasks").join(&d.name).join("work"),
            "agent": d.agent.title(),
            "demo": d.agent == Agent::Demo,
            "notice": d.notice,
            "error": d.error,
            "cli": d.agent.path(),
            "wire": profile.map(|p| p.wire.label()),
            "endpoint": profile.map(|p| p.endpoint()),
            "events": d.events,
            "review": outcome.and_then(|o| o.review.as_ref().map(|r| r.0)),
            "check": outcome.map(|o| &o.check),
            "finding": outcome.map(|o| o.finding.label()),
            "passed": outcome.is_some_and(|o| o.finding == Finding::Passed),
            "log": outcome.map(|o| &o.log),
            "blocked": d.blocked,
            "canRestore": d.save.is_some(),
            "canUndoMerge": self.board.can_undo_merge(d),
            "canRefine": d.can_refine(),
        });
        if let Some(job) = &d.job {
            task = RunProgress::read(job).attach(task);
        } else {
            task["elapsed"] = Value::Null;
            task["stopping"] = Value::Bool(false);
            task["queued"] = Value::Bool(false);
        }
        task["request"] = Value::String(if d.page == Page::Consent {
            d.request_text()
        } else {
            String::new()
        });
        task["patch"] = Value::String(if d.blocked {
            String::new()
        } else {
            String::from_utf8_lossy(&d.patch).into_owned()
        });
        task["chat"] = self.chats.view();
        task["recovery"] = self.chats.journal.view();
        task
    }
}
