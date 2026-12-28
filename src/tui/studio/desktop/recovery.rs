//! Project-scoped crash journal. Never persist executable requests or approvals.
//! A worker must record dispatch before it can call an agent. An interrupted
//! dispatch may have reached a provider, even if no reply was archived.
use super::super::scheduler::Dispatch;
#[cfg(test)]
mod tests;
use super::{Desk, board, chat::Store};
use crate::{Result, tr};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    path::Path,
    sync::{Arc, Mutex},
};

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(super) enum Kind {
    Check,
    Task,
    Team,
    Race,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Record {
    pub id: String,
    pub copy: String,
    pub copy_id: String,
    pub kind: Kind,
    pub prompt: String,
    pub files: usize,
    pub at: i64,
    pub agents: Vec<String>,
    pub sides: Vec<String>,
    patch: String,
    started: bool,
    #[serde(default)]
    step: Option<(Step, usize)>,
    #[serde(skip)]
    live: bool,
    #[serde(skip)]
    restored: bool,
}

impl Record {
    pub(super) fn new(d: &Desk, kind: Kind, prompt: &str, files: usize, at: i64) -> Result<Self> {
        let mut random = [0u8; 16];
        getrandom::getrandom(&mut random).map_err(|_| "Cannot identify task")?;
        Ok(Self {
            id: format!("{:032x}", u128::from_ne_bytes(random)),
            copy: d.name.clone(),
            copy_id: board::desk_id(d),
            kind,
            prompt: prompt.into(),
            files,
            at,
            agents: vec![],
            sides: vec![],
            patch: format!("{:x}", Sha256::digest(&d.patch)),
            started: false,
            step: None,
            live: true,
            restored: false,
        })
    }

    pub(super) fn changed(&self, patch: &[u8]) -> bool {
        self.patch != format!("{:x}", Sha256::digest(patch))
    }
}

struct Ledger {
    store: Store,
    _guard: File,
    rows: Vec<Record>,
    failed: bool,
}

fn unavailable() -> &'static str {
    tr(
        "Could not save recovery data. Reopen the project.",
        "任务恢复记录保存失败，请重新打开项目。",
    )
}
fn stale() -> &'static str {
    tr("Refresh interrupted tasks.", "请刷新中断任务列表。")
}

impl Ledger {
    fn save(&mut self) -> Result<()> {
        let bytes = serde_json::to_vec(&self.rows)?;
        if self.rows.len() > 64 || bytes.len() > 2 * 1024 * 1024 {
            return Err(tr(
                "Clear old interrupted tasks first.",
                "请先清理旧的中断任务记录。",
            )
            .into());
        }
        self.failed = self.store.save(&bytes).is_err();
        if self.failed {
            return Err(unavailable().into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Step {
    Plan,
    Build,
    Check,
    Review,
}

#[derive(Clone, Default)]
pub(super) struct Journal(Option<Arc<Mutex<Ledger>>>);

impl Journal {
    pub(super) fn open(dir: &Path, root: &Path, archived: &[&str]) -> Result<Self> {
        // A restricted Windows profile can read an empty store yet be unable
        // to seal its first record. Fall back to visibly temporary operation.
        mone_appcontainer::credentials::seal(b"[]", b"mOne recovery probe")?;
        let (store, rows) = Store::open::<Vec<Record>>(dir, root, "runs", "mone-runs")?;
        let guard = store.exclusive()?;
        if rows.len() > 64
            || rows
                .iter()
                .any(|r| r.id.len() != 32 || r.prompt.chars().count() > 8000)
        {
            return Err("Invalid task journal".into());
        }
        let mut ledger = Ledger {
            store,
            rows,
            _guard: guard,
            failed: false,
        };
        // A crash may occur between publishing history and retiring its marker.
        let count = ledger.rows.len();
        ledger.rows.retain(|r| !archived.contains(&r.id.as_str()));
        if count != ledger.rows.len() {
            ledger.save()?;
        }
        Ok(Self(Some(Arc::new(Mutex::new(ledger)))))
    }

    pub(super) fn view(&self) -> Value {
        let Some(inner) = &self.0 else {
            return json!({"available":false,"items":[]});
        };
        let ledger = inner.lock().expect("journal");
        let items=ledger.rows.iter().filter(|r| !r.live).map(|r| json!({
            "id":r.id, "copy":r.copy, "copyId":r.copy_id, "kind":r.kind,
            "title":r.prompt.chars().take(96).collect::<String>(),
            "files":r.files, "agents":r.agents, "sides":r.sides,"at":r.at, "started":r.started, "step":r.step,
        })).collect::<Vec<_>>();
        json!({"available":!ledger.failed,"items":items})
    }

    pub(super) fn submit(&self, mut row: Record) -> Result<Dispatch> {
        let Some(inner) = self.0.clone() else {
            return Ok(None);
        };
        row.agents
            .retain(|s| !crate::protection::credential_literal(s));
        let id = row.id.clone();
        {
            let mut ledger = inner.lock().expect("journal");
            // Keep a restored draft recoverable until the user actually resubmits.
            let old = ledger.rows.iter().position(|r| {
                !r.live && r.restored && r.copy_id == row.copy_id && r.prompt == row.prompt
            });
            let replaced = old.map(|i| (i, ledger.rows.remove(i)));
            ledger.rows.push(row);
            if let Err(e) = ledger.save() {
                ledger.rows.pop();
                if let Some((i, old)) = replaced {
                    ledger.rows.insert(i, old);
                }
                return Err(e);
            }
        }
        Ok(Some(Box::new(move || {
            let mut ledger = inner.lock().expect("journal");
            let row = ledger
                .rows
                .iter_mut()
                .find(|r| r.live && r.id == id)
                .ok_or(stale())?;
            row.started = true;
            ledger.save()
        })))
    }

    pub(super) fn get(&self, id: &str) -> Result<Record> {
        let ledger = self.0.as_ref().ok_or(stale())?.lock().expect("journal");
        Ok(ledger
            .rows
            .iter()
            .find(|r| !r.live && r.id == id)
            .ok_or(stale())?
            .clone())
    }

    // Track stage boundaries, never progress text or role instructions.
    pub(super) fn step(&self, copy: &str, phase: Step, round: usize) {
        if let Some(inner) = &self.0 {
            let mut ledger = inner.lock().expect("journal");
            if let Some(row) = ledger
                .rows
                .iter_mut()
                .find(|r| r.live && r.copy == copy && r.started)
            {
                row.step = Some((phase, round));
                let _ = ledger.save();
            }
        }
    }

    pub(super) fn restored(&self, id: &str) {
        if let Some(inner) = &self.0 {
            let mut ledger = inner.lock().expect("journal");
            for r in &mut ledger.rows {
                if !r.live && r.id == id {
                    r.restored = true;
                }
            }
        }
    }

    pub(super) fn forget(&self, id: &str) -> Result<()> {
        let mut ledger = self.0.as_ref().ok_or(stale())?.lock().expect("journal");
        let index = ledger
            .rows
            .iter()
            .position(|r| !r.live && r.id == id)
            .ok_or(stale())?;
        let old = ledger.rows.remove(index);
        if let Err(e) = ledger.save() {
            ledger.rows.insert(index, old);
            return Err(e);
        }
        Ok(())
    }

    // Explicit stops retire their markers even if no further UI poll arrives.
    // Window shutdown only signals the scheduler and leaves live markers intact.
    pub(super) fn retire(&self, copy_id: Option<&str>) {
        if let Some(inner) = &self.0 {
            let mut ledger = inner.lock().expect("journal");
            let count = ledger.rows.len();
            ledger
                .rows
                .retain(|r| !r.live || copy_id.is_some_and(|key| key != r.copy_id));
            if ledger.rows.len() != count {
                let _ = ledger.save();
            }
        }
    }
}
