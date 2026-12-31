//! Compare immutable patch bytes and publish a selection into a third copy.
//! The desktop supplies only choices, never file paths or patch text.
use super::{
    Board, Desk, Page, Result, Task, Value, Workspace, changed, desk_id, field, json, snapshot, tr,
};
use crate::{git, native::Tree};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

type Edits = BTreeMap<String, Vec<u8>>;

pub(super) struct Receipt {
    id: String,
    patch: Vec<u8>,
    left: Value,
}

impl Board {
    pub(in super::super) fn can_undo_merge(&self, d: &Desk) -> bool {
        d.job.is_none()
            && !d.blocked
            && matches!(d.page, Page::Write | Page::Results)
            && self
                .merged
                .as_ref()
                .is_some_and(|r| r.id == desk_id(d) && r.patch == d.patch)
    }
}

// Get filenames from the storage engine, not a display string. Git paths
// can contain spaces, quotes, non-ASCII characters and even " b/".
fn edits(task: &Task, patch: &[u8]) -> Result<Edits> {
    Desk::check_size(patch)?;
    if patch.is_empty() {
        return Ok(Edits::new());
    }
    let paths: Vec<String> = if task.native() {
        let (base, tree) = task.trees()?;
        base.changed(&tree).into_iter().map(str::to_owned).collect()
    } else {
        snapshot::check_edits(&task.work(), patch)?;
        let stats = git::input(
            git::command(&task.work()).args(["apply", "--numstat", "-z"]),
            patch,
        )?;
        stats
            .split(|b| *b == 0)
            .filter(|r| !r.is_empty())
            .map(|row| -> Result<_> {
                let name = row.splitn(3, |b| *b == b'\t').nth(2).ok_or(changed())?;
                Ok(std::str::from_utf8(name)?.to_owned())
            })
            .collect::<Result<_>>()?
    };
    let mut chunks: Vec<Vec<u8>> = vec![];
    for line in patch.split_inclusive(|b| *b == b'\n') {
        if line.starts_with(b"diff --git ") {
            chunks.push(vec![]);
        }
        chunks.last_mut().ok_or(changed())?.extend_from_slice(line);
    }
    let count = paths.len();
    if chunks.len() != count {
        return Err(changed().into());
    }
    let files: Edits = paths.into_iter().zip(chunks).collect();
    if files.len() != count {
        return Err(changed().into());
    }
    Ok(files)
}

struct Pair {
    tasks: [Task; 2],
    patches: [Vec<u8>; 2],
    edits: [Edits; 2],
    paths: Vec<String>,
    token: String,
}
impl Pair {
    fn unchanged(&self) -> Result<()> {
        for (task, patch) in self.tasks.iter().zip(&self.patches) {
            if task.patch(None)? != *patch {
                return Err(changed().into());
            }
        }
        Ok(())
    }
    fn selection(&self, msg: &Value) -> Result<BTreeMap<String, usize>> {
        if msg["token"] != self.token {
            return Err(tr("Files changed. Compare again.", "文件已变化，请重新对比。").into());
        }
        let choices = msg["choices"]
            .as_array()
            .filter(|x| x.len() == self.paths.len())
            .ok_or(changed())?;
        let mut picks = BTreeMap::new();
        for (path, value) in self.paths.iter().zip(choices) {
            let side = match value.as_str() {
                Some("base") => continue,
                Some("left") => 0,
                Some("right") => 1,
                _ => return Err(tr("Resolve all conflicts first.", "请先处理所有冲突。").into()),
            };
            if !self.edits[side].contains_key(path) {
                return Err(changed().into());
            }
            picks.insert(path.clone(), side);
        }
        if picks.is_empty() {
            return Err(tr("Select a change.", "至少选择一项改动。").into());
        }
        Ok(picks)
    }
    fn write(&self, root: &Path, dest: &Path, picks: &BTreeMap<String, usize>) -> Result<()> {
        let [a, b] = &self.tasks;
        let expected: Edits = picks
            .iter()
            .map(|(path, &side)| (path.clone(), self.edits[side][path].clone()))
            .collect();
        if a.native() {
            let (mut base, left) = a.trees()?;
            let right = Tree::scan(&b.work(), false, Some(&base))?;
            for (path, &side) in picks {
                base.take_change(if side == 0 { &left } else { &right }, path);
            }
            base.export(dest)?;
        } else {
            git::checkout_saved(&snapshot::source(root, &a.base)?, dest, &a.base)?;
            let patch: Vec<u8> = expected.values().flatten().copied().collect();
            Desk::check_size(&patch)?;
            snapshot::check_edits(dest, &patch)?;
            git::apply(dest, &patch, true)?;
            git::apply(dest, &patch, false)?;
        }
        // Reject mixed ignore rules, file/directory collisions and any implicit
        // changes before Task::build makes this directory visible.
        let actual = if a.native() {
            let original = Tree::load(root, &a.base)?;
            original.diff(&Tree::scan(dest, false, Some(&original))?)?.0
        } else {
            git::patch(dest, &a.base, None)?
        };
        Desk::check_size(&actual)?;
        let expected: Vec<u8> = expected.into_values().flatten().collect();
        if actual != expected {
            return Err(tr(
                "The selected files cannot be combined exactly.",
                "所选文件无法完整合并，请检查文件名和忽略规则。",
            )
            .into());
        }
        self.unchanged()
    }
}

impl Workspace {
    fn pair_for_merge(&self, msg: &Value) -> Result<Pair> {
        let a = self.stable(&msg["left"])?;
        let b = self.stable(&msg["right"])?;
        if a.dir == b.dir || a.base != b.base {
            return Err(tr(
                "Choose two different copies with the same base.",
                "请选择两个起点相同的不同副本。",
            )
            .into());
        }
        let left = a.patch(None)?;
        let right = b.patch(None)?;
        let edits = [edits(&a, &left)?, edits(&b, &right)?];
        let paths = edits
            .iter()
            .flat_map(|e| e.keys().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut hash = Sha256::new();
        for (key, patch) in [("left", &left), ("right", &right)] {
            hash.update(field(&msg[key], "copyId")?.as_bytes());
            hash.update(Sha256::digest(patch));
        }
        Ok(Pair {
            tasks: [a, b],
            patches: [left, right],
            edits,
            paths,
            token: format!("{:x}", hash.finalize()),
        })
    }

    pub(super) fn compare_for_merge(&self, msg: &Value) -> Result<Value> {
        let pair = self.pair_for_merge(msg)?;
        let delta = pair.tasks[0].patch(Some(&pair.tasks[1]))?;
        Desk::check_size(&delta)?;
        pair.unchanged()?;
        let info = |side: usize, key: &str| {
            let d = self.desk.iter().chain(&self.board.finished).find(|d| {
                msg[key]["copyId"] == desk_id(d) && !d.blocked && d.patch == pair.patches[side]
            })?;
            let o = d.outcome.as_ref()?;
            Some(
                json!({"check":o.check,"finding":o.finding.label(),"log":o.log,
                "passed":o.finding==crate::tui::smart::Finding::Passed}),
            )
        };
        let files: Vec<_> = pair
            .paths
            .iter()
            .map(|p| {
                let a = pair.edits[0].get(p);
                let b = pair.edits[1].get(p);
                let kind = |bytes: Option<&Vec<u8>>| {
                    bytes.map(|patch| {
                        let header = patch.split(|c| *c == b'\n').nth(1).unwrap_or_default();
                        if header.starts_with(b"deleted file mode") {
                            "delete"
                        } else if header.starts_with(b"new file mode") {
                            "add"
                        } else {
                            "edit"
                        }
                    })
                };
                json!({"path":p,"left":kind(a),"right":kind(b),"same":a==b})
            })
            .collect();
        // Use the same path order as the picker, even with a custom Git orderfile.
        let display = |side: usize| {
            pair.edits[side]
                .values()
                .map(|bytes| String::from_utf8_lossy(bytes))
                .collect::<String>()
        };
        Ok(json!({"left":display(0),"right":display(1),
            "delta":String::from_utf8_lossy(&delta),"token":pair.token,"files":files,"checks":[info(0,"left"),info(1,"right")]}))
    }

    pub(super) fn merge_copies(&mut self, msg: &Value) -> Result<()> {
        let pair = self.pair_for_merge(msg)?;
        let picks = pair.selection(msg)?;
        let name = field(msg, "name")?;
        let root = &self.desk.as_ref().ok_or(changed())?.root;
        let task = Task::build(root, name, &pair.tasks[0].base, |dest| {
            pair.write(root, dest, &picks)
        })?;
        self.activate(name.to_owned(), task)?;
        let d = self.desk.as_ref().ok_or(changed())?;
        self.board.merged = Some(Receipt {
            id: desk_id(d),
            patch: d.patch.clone(),
            left: json!({"name":msg["left"]["name"],"copyId":msg["left"]["copyId"]}),
        });
        Ok(())
    }

    pub(super) fn undo_merge(&mut self, msg: &Value) -> Result<()> {
        let d = self.desk.as_ref().ok_or(changed())?;
        if !self.board.can_undo_merge(d) || msg["copyId"] != desk_id(d) {
            return Err(changed().into());
        }
        let merged = d.current()?;
        if merged.patch(None)? != d.patch {
            return Err(changed().into());
        }
        let left = &self.board.merged.as_ref().ok_or(changed())?.left;
        let task = self.stable(left)?;
        let name = field(left, "name")?.to_owned();
        let old = d.name.clone();
        let root = d.root.clone();
        self.activate(name, task)?;
        if let Err(err) = merged.archive(&root, &old) {
            self.activate(old.clone(), Task::open(&root, &old)?)?;
            return Err(err);
        }
        self.board.merged = None;
        Ok(())
    }
}
