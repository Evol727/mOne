//! Route a single wire command by its allowed workspace state. Only the
//! command name is decoded here. Large prompts and attachments stay borrowed.
use super::{Agent, Workspace, board, chat, discovery, field, pair, profiles, race};
use crate::{Result, settings, tr};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    env,
    path::{Path, PathBuf},
};

// All names use the existing flat camelCase protocol. Grouping them here
// lets each domain exhaustively match just its own actions.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Action {
    Init,
    Preferences,
    Lock,
    RoomPost,
    RoomPause,
    TeamStart,
    TeamCancel,
    Find,
    TeamInfo,
    DiscoverAgents,
    ReadChat,
    CheckFiles,
    LookupCancel,
    LookupPoll,
    Poll,
    Stop,
    Approve,
    Cancel,
    #[serde(untagged)]
    Race(race::Action),
    #[serde(untagged)]
    Board(board::Action),
    #[serde(untagged)]
    Idle(Idle),
}

// These commands must never run through a pending review or a foreground job.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Idle {
    RaceReview,
    TeamEdit,
    PluginAccess,
    TeamReview,
    Mode,
    Lang,
    Favorite,
    Home,
    Chat,
    DeleteChat,
    Open,
    Review,
    Refine,
    Apply,
    Restore,
    #[serde(untagged)]
    Profile(profiles::Change),
    #[serde(untagged)]
    Pair(pair::Action),
}

impl Workspace {
    pub(super) fn handle(&mut self, msg: &Value) -> Result<Value> {
        use Action::*;
        let action = super::variant(msg, "cmd").ok_or("Invalid action")?;
        match action {
            Init => {
                let mut state = self.state();
                state["initial"] = json!(env::var("MONE_START_FOLDER").ok());
                Ok(state)
            }
            Preferences => {
                self.prefs.update(self.dir.as_deref(), msg)?;
                Ok(json!(self.prefs))
            }
            RoomPost | RoomPause => self.control_room(msg),
            Lock => {
                self.lock_offline()?;
                Ok(self.changed_state())
            }
            Race(action) => self.handle_race(action, msg),
            _ if self.race.is_some() => Err(race::invalid().into()),
            TeamStart | TeamCancel => {
                if self.plan.is_none() || msg["revision"] != self.revision {
                    return Err("Expired team plan".into());
                }
                if matches!(action, TeamStart) {
                    self.start_team()?;
                } else {
                    self.plan = None;
                    self.chats.cancel();
                }
                Ok(self.changed_state())
            }
            _ if self.plan.is_some() => {
                Err(tr("Review the team first.", "请先核对本轮协作。").into())
            }
            Find => Ok(self.find(field(msg, "text")?)),
            TeamInfo | DiscoverAgents | ReadChat
                if self
                    .desk
                    .as_ref()
                    .is_some_and(|d| d.page.awaiting_decision()) =>
            {
                Err(tr("Review the current task first.", "请先核对当前操作。").into())
            }
            TeamInfo => self.team_info(),
            DiscoverAgents => Ok(discovery::catalog(
                self.desk.as_ref().map(|d| d.root.as_path()),
            )),
            ReadChat if msg["revision"] == self.revision => self.chats.read_thread(msg),
            ReadChat => Err("Refresh conversations".into()),
            CheckFiles => {
                chat::attachments(msg)?;
                Ok(Value::Null)
            }
            LookupCancel => {
                self.lookup = None;
                Ok(Value::Null)
            }
            LookupPoll => self.lookup_poll(),
            Poll => self.poll(msg),
            // Copy-specific checks allow switching away from a running copy.
            Board(action) => self.handle_board(action, msg),
            Stop => {
                let d = self
                    .desk
                    .as_ref()
                    .filter(|d| d.job.is_some())
                    .ok_or("No active job")?;
                if let Some(key) = msg.get("copyId") {
                    if key != &board::desk_id(d) || msg["revision"] != self.revision {
                        return Err("Task selection changed".into());
                    }
                }
                d.stop();
                self.chats.journal.retire(Some(&board::desk_id(d)));
                Ok(self.state())
            }
            _ if self.desk.as_ref().is_some_and(|d| d.job.is_some()) => {
                Err(tr("Task running.", "任务进行中。").into())
            }
            Approve | Cancel => {
                self.decide(matches!(action, Approve), msg)?;
                Ok(self.changed_state())
            }
            Idle(_)
                if self
                    .desk
                    .as_ref()
                    .is_some_and(|d| d.page.awaiting_decision()) =>
            {
                Err(tr("Review the current task first.", "请先核对当前操作。").into())
            }
            Idle(cmd) => self.idle(cmd, msg),
        }
    }

    fn idle(&mut self, cmd: Idle, msg: &Value) -> Result<Value> {
        use Idle::*;
        self.lookup = None;
        if matches!(cmd, Home | Apply | RaceReview) {
            self.board.require_idle()?;
        }
        match cmd {
            Profile(action) => return self.configure(action, msg),
            Pair(action) => return self.pair(action, msg),
            RaceReview => self.plan_race(false, msg)?,
            PluginAccess => {
                let d = self
                    .desk
                    .as_ref()
                    .filter(|d| d.agent != Agent::Demo)
                    .ok_or("Select a project")?;
                if msg["revision"] != self.revision {
                    return Err("Refresh Agent manager".into());
                }
                super::adapter::configure(
                    self.dir.as_deref().ok_or("Missing settings")?,
                    &d.root,
                    msg,
                )?;
                self.revision += 1;
                return self.team_info();
            }
            TeamEdit => {
                if msg["revision"] != self.revision
                    || self.desk.as_ref().is_none_or(|d| d.agent == Agent::Demo)
                {
                    return Err(tr("Reopen your project library.", "请重新打开项目资料库。").into());
                }
                self.library.change(msg)?;
                self.revision += 1;
                return self.team_info();
            }
            TeamReview => self.review_team(msg, false)?,
            Mode => self.set_mode(msg)?,
            Lang => settings::set_language(field(msg, "lang")?)?,
            Favorite => self.favorite(Path::new(field(msg, "path")?))?,
            Home => self.close_project(),
            Chat | DeleteChat => self.select_chat(msg, cmd == DeleteChat)?,
            Open => self.open(PathBuf::from(field(msg, "path")?), false)?,
            Review => self.review(msg)?,
            Refine => self.refine()?,
            Apply => self
                .desk
                .as_mut()
                .ok_or("Select a project")?
                .review_apply()?,
            Restore => self
                .desk
                .as_mut()
                .ok_or("Select a project")?
                .review_restore()?,
        }
        Ok(self.changed_state())
    }
}
