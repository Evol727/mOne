//! Project-scoped, short-lived local agents. No remote routes or persistent secrets.
use super::{Agent, Workspace, field};
use crate::{Result, Task, protection, sandbox::Checkout, tr};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
const TTL: Duration = Duration::from_secs(600);
const LIVE: Duration = Duration::from_secs(45);

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
pub(super) enum Action {
    #[serde(rename = "pairInvite")]
    Invite,
    #[serde(rename = "pairList")]
    List,
    #[serde(rename = "pairRemove")]
    Remove,
    #[serde(rename = "pairRoles")]
    Roles,
}

impl Workspace {
    pub(super) fn pair(&mut self, cmd: Action, msg: &Value) -> Result<Value> {
        if !self.access.can_request_network
            || self.desk.as_ref().is_none_or(|d| d.agent == Agent::Demo)
            || msg["revision"] != self.revision
        {
            return Err(tr(
                "Open a project and enable online access.",
                "请打开项目并启用联网。",
            )
            .into());
        }
        if cmd == Action::Invite {
            if self.hub.is_none() {
                self.hub = Some(Hub::start()?);
            }
            return self.hub.as_ref().ok_or("Pairing unavailable")?.invite();
        }
        let Some(hub) = &self.hub else {
            return Ok(json!({"members":[],"waiting":false}));
        };
        match cmd {
            Action::Remove => hub.remove(field(msg, "peer")?)?,
            Action::Roles => hub.authorize(field(msg, "peer")?, &msg["roles"])?,
            Action::List | Action::Invite => (),
        }
        Ok(hub.list())
    }
}

fn random() -> Result<String> {
    let mut bytes = [0u8; 24];
    getrandom::getrandom(&mut bytes).map_err(|_| "Random source unavailable")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    name: String,
    roles: Vec<String>,
    #[serde(default)]
    model: String,
    #[serde(default)]
    skills: Vec<String>,
    #[serde(default)]
    memory: Vec<String>,
    #[serde(default)]
    tools: Vec<String>,
}
fn valid(s: &str) -> bool {
    !s.trim().is_empty()
        && s == s.trim()
        && s.chars().count() <= 64
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        && !protection::credential_literal(s)
}
impl Profile {
    fn check(&self) -> bool {
        valid(&self.name)
            && (self.model.is_empty() || valid(&self.model))
            && !self.roles.is_empty()
            && self.roles.len() <= 3
            && self
                .roles
                .iter()
                .enumerate()
                .all(|(i, r)| !self.roles[..i].contains(r))
            && self
                .roles
                .iter()
                .all(|r| matches!(r.as_str(), "plan" | "build" | "review"))
            && [&self.skills, &self.memory, &self.tools]
                .iter()
                .all(|list| list.len() <= 32 && list.iter().all(|s| valid(s)))
    }
}
struct Ticket {
    id: String,
    packet: Value,
    claimed: bool,
    reply: Option<String>,
}
struct Peer {
    id: String,
    key: String,
    allowed: Vec<String>,
    profile: Profile,
    last: Instant,
    ticket: Option<Ticket>,
}
#[derive(Default)]
struct State {
    invitation: Option<(String, Instant)>,
    peers: Vec<Peer>,
}
type Shared = Arc<Mutex<State>>;
pub(super) struct Hub {
    state: Shared,
    port: u16,
    closed: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}
impl Drop for Hub {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
        if let Ok(mut state) = self.state.lock() {
            *state = State::default()
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
impl Hub {
    pub fn start() -> Result<Self> {
        let socket = TcpListener::bind(("127.0.0.1", 0))?;
        socket.set_nonblocking(true)?;
        let port = socket.local_addr()?.port();
        let state = Shared::default();
        let db = state.clone();
        let closed = Arc::new(AtomicBool::new(false));
        let stop = closed.clone();
        let worker = thread::Builder::new().spawn(move || {
            while !stop.load(Ordering::Acquire){
                match socket.accept(){
                    Ok((mut client,_))=>{
                        let result = read(&mut client, port).and_then(|(op, key, body)| {
                            db.lock().map_err(|_| "Unavailable")?.process(&op, &key, body)
                        });
                        let (code, data) = match result {
                            Ok(v) => ("200 OK", v.to_string()),
                            Err(_) => ("403 Forbidden", "{}".to_owned()),
                        };
                        let _ = write!(client,
                            "HTTP/1.1 {code}\r\nConnection: close\r\nCache-Control: no-store\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{data}",
                            data.len()
                        );
                    }
                    Err(e) if e.kind()==std::io::ErrorKind::WouldBlock=>thread::sleep(Duration::from_millis(40)),
                    Err(_)=>break
                }
            }
        })?;
        Ok(Self {
            state,
            port,
            closed,
            worker: Some(worker),
        })
    }
    pub fn invite(&self) -> Result<Value> {
        let code = random()?;
        let mut db = self.state.lock().map_err(|_| "Unavailable")?;
        if db.peers.len() >= 12 {
            return Err(tr(
                "Disconnect a member first.",
                "已达 12 个成员，请先断开一个。",
            )
            .into());
        }
        db.invitation = Some((code.clone(), Instant::now() + TTL));
        Ok(json!({"url":format!("http://127.0.0.1:{}",self.port),"code":code}))
    }
    pub fn remove(&self, id: &str) -> Result<()> {
        let mut db = self.state.lock().map_err(|_| "Unavailable")?;
        if id.is_empty() {
            db.invitation = None
        } else {
            db.peers.retain(|p| p.id != id)
        }
        Ok(())
    }
    pub fn authorize(&self, id: &str, roles: &Value) -> Result<()> {
        let mut db = self.state.lock().map_err(|_| "Unavailable")?;
        let peer = db
            .peers
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or("Unknown peer")?;
        let allowed: Vec<String> = serde_json::from_value(roles.clone())?;
        if allowed.len() > 3
            || allowed.iter().any(|r| !peer.profile.roles.contains(r))
            || peer.ticket.is_some()
        {
            return Err("Invalid role selection".into());
        }
        peer.allowed = allowed;
        Ok(())
    }
    pub fn list(&self) -> Value {
        self.state.lock().map(|db|json!({"waiting":db.invitation.as_ref().is_some_and(|(_,at)|Instant::now()<*at),
          "members":db.peers.iter().map(|p|json!({"id":p.id,"profile":p.profile,"allowed":p.allowed,"live":p.last.elapsed()<LIVE})).collect::<Vec<_>>()})).unwrap_or_default()
    }
    pub fn select(&self, id: &str, role: &str, item: &Value) -> Result<Link> {
        let db = self.state.lock().map_err(|_| "Unavailable")?;
        let p = db
            .peers
            .iter()
            .find(|p| p.id == id && p.last.elapsed() < LIVE && p.allowed.iter().any(|s| s == role))
            .ok_or(tr(
                "Agent unavailable for this role. Refresh the team.",
                "助手离线或不支持该角色，请刷新成员。",
            ))?;
        let select = |key: &str, options: &[String]| -> Result<Option<String>> {
            if item[key].is_null() {
                return Ok(None);
            }
            let s = field(item, key)?;
            Ok(Some(
                options
                    .iter()
                    .find(|o| o.as_str() == s)
                    .ok_or("Unknown capability")?
                    .clone(),
            ))
        };
        let skill = select("ownSkill", &p.profile.skills)?;
        let memory = select("ownMemory", &p.profile.memory)?;
        Ok(Link {
            state: self.state.clone(),
            id: p.id.clone(),
            name: p.profile.name.clone(),
            info: json!({
                "paired":true,"id":p.id,"name":p.profile.name,"model":p.profile.model,"tools":p.profile.tools,
                "ownSkill":skill,"ownMemory":memory
            }),
        })
    }
}

impl State {
    fn process(&mut self, op: &str, key: &str, body: Value) -> Result<Value> {
        if op == "/join" {
            if !self
                .invitation
                .as_ref()
                .is_some_and(|(code, until)| code == key && Instant::now() < *until)
            {
                return Err("Invalid invitation".into());
            }
            if body.to_string().contains(key) {
                return Err("Invalid profile".into());
            }
            let profile: Profile = serde_json::from_value(body)?;
            if !profile.check()
                || self
                    .peers
                    .iter()
                    .any(|p| p.profile.name.eq_ignore_ascii_case(&profile.name))
            {
                return Err("Invalid profile".into());
            }
            let token = random()?;
            let id = random()?[..16].to_string();
            self.invitation = None;
            self.peers.push(Peer {
                id: id.clone(),
                key: token.clone(),
                allowed: profile.roles.clone(),
                profile,
                last: Instant::now(),
                ticket: None,
            });
            return Ok(json!({"id":id,"token":token}));
        }
        let peer = self
            .peers
            .iter_mut()
            .find(|p| p.key == key)
            .ok_or("Unknown peer")?;
        peer.last = Instant::now();
        match op {
            "/poll" => {
                if let Some(ticket) = peer.ticket.as_mut().filter(|t| !t.claimed) {
                    ticket.claimed = true;
                    return Ok(ticket.packet.clone());
                }
                Ok(json!({"job":null}))
            }
            "/result" => {
                let ticket = peer
                    .ticket
                    .as_mut()
                    .filter(|t| t.claimed && t.reply.is_none() && body["job"] == t.id)
                    .ok_or("Expired job")?;
                let text = field(&body, "text")?.trim();
                if text.is_empty()
                    || text.chars().count() > 12000
                    || text
                        .chars()
                        .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
                    || protection::credential_literal(text)
                    || text.contains(key)
                {
                    return Err("Invalid reply".into());
                }
                ticket.reply = Some(text.into());
                Ok(json!({"ok":true}))
            }
            _ => Err("Unknown method".into()),
        }
    }
}

pub(super) struct Link {
    state: Shared,
    id: String,
    pub name: String,
    pub info: Value,
}
impl Link {
    pub fn run(
        &self,
        task: &Task,
        role: &str,
        prompt: &str,
        timeout: Duration,
        stop: &AtomicBool,
    ) -> Result<String> {
        let unavailable = tr(
            "Agent disconnected or stopped polling.",
            "助手已断开或停止接收任务。",
        );
        let stamp = task.created()?;
        let copy = Checkout::temporary(task)?;
        let id = random()?;
        let packet = json!({"job":id,"role":role,"workspace":copy.path(),"readOnly":role!="build",
            "prompt":prompt,"skill":self.info["ownSkill"],"memory":self.info["ownMemory"]});
        let start = Instant::now();
        {
            let mut db = self.state.lock().map_err(|_| unavailable)?;
            let peer = db
                .peers
                .iter_mut()
                .find(|p| {
                    p.id == self.id
                        && p.allowed.iter().any(|s| s == role)
                        && p.ticket.is_none()
                        && p.last.elapsed() < LIVE
                })
                .ok_or(unavailable)?;
            if stop.load(Ordering::Acquire) {
                return Err("Stopped".into());
            }
            peer.ticket = Some(Ticket {
                id,
                packet,
                claimed: false,
                reply: None,
            });
        }
        let reply = loop {
            {
                let mut db = self.state.lock().map_err(|_| unavailable)?;
                let p = db
                    .peers
                    .iter_mut()
                    .find(|p| p.id == self.id)
                    .ok_or(unavailable)?;
                let ticket = p.ticket.as_mut().ok_or(unavailable)?;
                if stop.load(Ordering::Acquire)
                    || start.elapsed() >= timeout
                    || (!ticket.claimed && p.last.elapsed() >= LIVE)
                {
                    p.ticket = None;
                    return Err(tr("Agent stopped or timed out.", "助手已停止或等待超时。").into());
                }
                if let Some(text) = ticket.reply.take() {
                    p.ticket = None;
                    break text;
                }
            }
            thread::sleep(Duration::from_millis(80));
        };
        if task.created()? != stamp || stop.load(Ordering::Acquire) {
            return Err("Stopped".into());
        }
        if role == "build" {
            copy.import()?;
        }
        Ok(reply)
    }
}

// Reject browser origins, proxy requests, ambiguous framing and slow input.
fn read(client: &mut TcpStream, port: u16) -> Result<(String, String, Value)> {
    client.set_nonblocking(false)?;
    client.set_read_timeout(Some(Duration::from_millis(800)))?;
    client.set_write_timeout(Some(Duration::from_secs(2)))?;
    let start = Instant::now();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        if start.elapsed() > Duration::from_secs(2) || buf.len() > 73728 {
            return Err("Too large".into());
        }
        let mut headers = [httparse::EMPTY_HEADER; 32];
        let mut req = httparse::Request::new(&mut headers);
        if let httparse::Status::Complete(offset) = req.parse(&buf)? {
            if offset > 8192 || req.method != Some("POST") {
                return Err("Invalid request".into());
            }
            let header = |name: &str| -> Result<&str> {
                let mut matches = req
                    .headers
                    .iter()
                    .filter(|h| h.name.eq_ignore_ascii_case(name));
                let first = matches.next().ok_or("Header missing")?;
                if matches.next().is_some() {
                    return Err("Duplicate header".into());
                }
                Ok(std::str::from_utf8(first.value)?)
            };
            if header("Host")? != format!("127.0.0.1:{port}")
                || req.headers.iter().any(|h| {
                    matches!(
                        h.name.to_ascii_lowercase().as_str(),
                        "origin" | "transfer-encoding" | "content-encoding"
                    )
                })
            {
                return Err("Invalid headers".into());
            }
            let key = header("Authorization")?
                .strip_prefix("Bearer ")
                .ok_or("Token missing")?;
            let size: usize = header("Content-Length")?.parse()?;
            if size > 65536 || buf.len() > offset + size {
                return Err("Size".into());
            }
            if buf.len() == offset + size {
                return Ok((
                    req.path.ok_or("Path")?.into(),
                    key.into(),
                    serde_json::from_slice(&buf[offset..])?,
                ));
            }
        } else if buf.len() > 8192 {
            return Err("Header too large".into());
        }
        let n = client.read(&mut chunk)?;
        if n == 0 {
            return Err("Incomplete request".into());
        }
        buf.extend_from_slice(&chunk[..n])
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invite_expires_and_single_use_tokens_are_scoped() {
        let mut db = State::default();
        let profile = json!({"name":"Atlas","roles":["build"],"skills":["ui"]});
        db.invitation = Some(("invite".into(), Instant::now()));
        assert!(db.process("/join", "invite", profile.clone()).is_err());
        db.invitation = Some(("invite".into(), Instant::now() + TTL));
        assert!(db.process("/join", "invalid", profile.clone()).is_err());
        assert!(
            db.process(
                "/join",
                "invite",
                json!({"name":"A","roles":["build"],"extra":"ignored"})
            )
            .is_err()
        );
        let member = db.process("/join", "invite", profile.clone()).unwrap();
        assert!(db.process("/join", "invite", profile).is_err());
        assert!(db.process("/poll", "invite", json!({})).is_err());
        let token = member["token"].as_str().unwrap();
        let reply = json!({"job":"once","text":"answer"});
        db.peers[0].ticket = Some(Ticket {
            id: "once".into(),
            packet: json!({"job":"once"}),
            claimed: false,
            reply: None,
        });
        assert!(db.process("/result", token, reply.clone()).is_err());
        assert_eq!(
            db.process("/poll", token, json!({})).unwrap()["job"],
            "once"
        );
        assert!(db.process("/poll", token, json!({})).unwrap()["job"].is_null());
        assert!(
            db.process("/result", token, json!({"job":"old","text":"answer"}))
                .is_err()
        );
        assert!(
            db.process("/result", token, json!({"job":"once","text":token}))
                .is_err()
        );
        assert!(db.process("/result", token, reply.clone()).is_ok());
        assert!(db.process("/result", token, reply).is_err());
    }

    #[test]
    fn only_live_authorized_roles_and_advertised_capabilities_are_selectable() {
        let hub = Hub {
            state: Shared::default(),
            port: 0,
            closed: Arc::new(AtomicBool::new(false)),
            worker: None,
        };
        let invite = hub.invite().unwrap();
        let joined = hub
            .state
            .lock()
            .unwrap()
            .process(
                "/join",
                invite["code"].as_str().unwrap(),
                json!({"name":"Atlas","roles":["plan","review"],"memory":["brand"]}),
            )
            .unwrap();
        let id = joined["id"].as_str().unwrap();
        assert!(
            hub.select(id, "plan", &json!({"ownMemory":"brand"}))
                .is_ok()
        );
        assert!(
            hub.select(id, "plan", &json!({"ownSkill":"unknown"}))
                .is_err()
        );
        assert!(hub.authorize(id, &json!(["build"])).is_err());
        hub.authorize(id, &json!(["review"])).unwrap();
        assert!(hub.select(id, "plan", &json!({})).is_err());
        assert!(hub.select(id, "review", &json!({})).is_ok());
        hub.state.lock().unwrap().peers[0].last = Instant::now() - LIVE;
        assert!(hub.select(id, "review", &json!({})).is_err());
        hub.remove(id).unwrap();
        assert!(
            hub.state
                .lock()
                .unwrap()
                .process("/poll", joined["token"].as_str().unwrap(), json!({}))
                .is_err()
        );
    }
}
