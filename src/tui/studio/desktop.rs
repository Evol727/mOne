//! Private line-delimited messages between the bundled Windows view and Studio.
//! The desktop shares the terminal's review, copy, cancel and apply boundaries.
mod adapter;
mod board;
mod chat;
mod discovery;
mod library;
mod pair;
mod preferences;
mod preview;
mod profiles;
mod projects;
mod race;
mod recovery;
mod resources;
mod room;
mod router;
mod session;
mod team;
mod transport;
mod view;

use super::{Access, Agent, Desk, Page, Projects};
use crate::{
    Result, agent,
    codex::provider::{Book, Lookup},
    sandbox::Policy,
    settings,
    tui::{demo, home::lookup::Catalog},
};
use chat::Chats;
use profiles::Mode;
use serde::de::{
    DeserializeOwned,
    value::{Error as DecodeError, StrDeserializer},
};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub use transport::{launch, serve};

struct Workspace {
    board: board::Board,
    cwd: PathBuf,
    access: Access,
    history: Projects,
    catalog: Option<Catalog>,
    dir: Option<PathBuf>,
    book: Book,
    cli: Option<PathBuf>,
    opencode: Option<PathBuf>,
    sandbox: Option<PathBuf>,
    mode: Mode,
    lookup: Option<Lookup>,
    desk: Option<Desk>,
    chats: Chats,
    race: Option<race::Race>,
    library: library::Library,
    hub: Option<pair::Hub>,
    plan: Option<team::Plan>,
    room: Option<room::Room>,
    prefs: preferences::Prefs,
    revision: u64,
}

impl Drop for Workspace {
    fn drop(&mut self) {
        // Signal every copy before the first job handle waits for its worker.
        if let Some(d) = &self.desk {
            d.scheduler.cancel_all();
        }
    }
}

fn field<'a>(msg: &'a Value, key: &str) -> Result<&'a str> {
    msg[key].as_str().ok_or_else(|| "Missing field".into())
}

// Wire enums must be bare strings. Reject object-shaped variants and avoid
// deserializing the entire message for each supported command family.
fn variant<T: DeserializeOwned>(msg: &Value, key: &str) -> Option<T> {
    let text = msg[key].as_str()?;
    T::deserialize(StrDeserializer::<DecodeError>::new(text)).ok()
}

impl Workspace {
    fn new(root: &Path, access: Access) -> Self {
        let mut dir = settings::state_dir();
        let history = Projects::read(dir.clone());
        let book = dir
            .as_deref()
            .and_then(|d| Book::read(d).ok())
            .unwrap_or_else(|| {
                dir = None;
                Book::default()
            });
        let cli = agent::local_codex();
        let opencode = crate::codex::opencode::path();
        let mode = if access.can_request_network
            && opencode.is_some()
            && (cli.is_none() || book.active().is_some())
        {
            Mode::OpenCode
        } else if access.can_request_network && cli.is_some() {
            Mode::Codex
        } else {
            Mode::Inspect
        };
        let prefs = preferences::Prefs::read(dir.as_deref());
        Self {
            board: board::Board::default(),
            cwd: root.to_owned(),
            access,
            history,
            catalog: None,
            dir,
            book,
            cli,
            opencode,
            sandbox: agent::isolated_codex(),
            mode,
            lookup: None,
            desk: None,
            chats: Chats::default(),
            race: None,
            library: library::Library::default(),
            hub: None,
            plan: None,
            room: None,
            prefs,
            revision: 0,
        }
    }

    /// Only successful changes publish a new revision to the window.
    fn changed_state(&mut self) -> Value {
        self.revision += 1;
        self.state()
    }
}

#[cfg(test)]
use serde_json::json;
#[cfg(test)]
mod race_tests;

#[cfg(test)]
mod board_tests;

#[cfg(test)]
mod team_tests;

#[cfg(test)]
mod tests;
