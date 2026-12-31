//! Project discovery, selection and project-scoped resources.
use super::{Chats, Desk, Workspace, board, library};
use crate::{
    Result, tr,
    tui::home::{
        self,
        lookup::{self, Catalog, Reason},
    },
};
use serde_json::{Value, json};
use std::{
    env,
    path::{Path, PathBuf},
};

// Earlier builds registered temporary Field Notes folders as ordinary projects.
// Hide only that generated path layout. Leave history and files intact.
pub(super) fn legacy_sample(path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    if parent.parent() != Some(env::temp_dir().as_path())
        || !matches!(
            path.file_name().and_then(|s| s.to_str()),
            Some("示例 · 山野手记" | "Sample · Field Notes")
        )
    {
        return false;
    }
    let Some(id) = parent
        .file_name()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix("mOne-workbench-"))
    else {
        return false;
    };
    let (timestamp, suffix) = id.split_once('.').unwrap_or((id, "0"));
    timestamp.parse::<u128>().is_ok() && suffix.parse::<u8>().is_ok()
}

impl Workspace {
    pub(super) fn find(&mut self, text: &str) -> Value {
        let catalog = self.catalog.get_or_insert_with(|| {
            let home = env::var_os("USERPROFILE").map(PathBuf::from);
            Catalog::discover(&self.cwd, &self.history, home.as_deref())
        });
        let mut hits = catalog.rank(text);
        hits.retain(|h| !legacy_sample(&h.path));
        if !text.is_empty() && hits.first().is_some_and(|h| h.reason != Reason::Other) {
            hits.retain(|h| h.reason != Reason::Other);
        }
        let unique = hits.first().is_some_and(|a| {
            a.reason != Reason::Other && hits.get(1).is_none_or(|b| a.reason != b.reason)
        });
        let choices: Vec<_> = hits
            .iter()
            .enumerate()
            .map(|(i, h)| {
                json!({
                    "path":h.path,"label":home::project_label(&h.path),"best":i==0 && unique,
                    "nameOnly":lookup::name_only(text,&h.path,h.title.as_deref())
                })
            })
            .collect();
        json!(choices)
    }

    pub(super) fn open(&mut self, root: PathBuf, demo: bool) -> Result<()> {
        self.board.require_idle()?;
        if !root.is_absolute() || !home::can_open(&root, true) {
            return Err(tr("Select a project root.", "请打开项目根目录。").into());
        }
        let mut d = Desk::new(&root, self.access, &self.history, demo)?;
        if !demo {
            // The desktop board already displays each pending change.
            if !d.patch.is_empty() && !d.blocked {
                d.notice.clear();
            }
            d.select_agent(self.agent()?);
            self.history.remember(&root, &d.name)?;
            self.catalog = None;
        }
        // Release the old journal lease before reopening this same project.
        self.chats = Chats::default();
        if !demo {
            self.chats = Chats::load(self.dir.as_deref(), &root);
        }
        self.library = if demo {
            library::Library::default()
        } else {
            library::Library::load(self.dir.as_deref(), &root)
        };
        if self
            .desk
            .as_ref()
            .is_none_or(|old| old.root != d.root || demo)
        {
            self.hub = None;
        }
        self.board = board::Board::default();
        if !demo {
            self.chats.focus(&d);
        }
        self.desk = Some(d);
        Ok(())
    }

    pub(super) fn favorite(&mut self, path: &Path) -> Result<()> {
        let p = self
            .history
            .items
            .iter_mut()
            .find(|p| p.path == path)
            .ok_or("Unknown project")?;
        p.favorite = !p.favorite;
        self.history.write()
    }

    pub(super) fn close_project(&mut self) {
        self.board = board::Board::default();
        self.hub = None;
        self.desk = None;
        self.chats = Chats::default();
        self.library = library::Library::default();
    }
}
