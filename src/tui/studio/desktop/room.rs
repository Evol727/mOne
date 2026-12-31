//! Live collaboration over one approved run. The UI can address only slots
//! still waiting in this round. Never change a running prompt or add recipients.
use crate::{Result, protection, tr};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone)]
pub(super) struct Room(Arc<Mutex<State>>);

struct State {
    started: Instant,
    demo: bool,
    round: usize,
    slots: Vec<Slot>,
    messages: Vec<Value>,
    current: Option<usize>,
    checking: bool,
    sent: usize,
}
struct Slot {
    role: String,
    name: String,
    pending: bool,
    paused: bool,
    notes: Vec<String>,
}
impl State {
    fn push(&mut self, kind: &str, name: &str, role: &str, text: &str) {
        self.messages
            .push(json!({"kind":kind,"name":name,"role":role,"text":text,
           "round":self.round,"ms":self.started.elapsed().as_millis()}));
    }
}
impl Room {
    pub fn new(steps: &[(String, String)], demo: bool) -> Self {
        Self(Arc::new(Mutex::new(State {
            started: Instant::now(),
            demo,
            round: 0,
            sent: 0,
            current: None,
            checking: false,
            messages: Vec::new(),
            slots: steps
                .iter()
                .map(|(role, name)| Slot {
                    role: role.clone(),
                    name: name.clone(),
                    pending: true,
                    paused: false,
                    notes: vec![],
                })
                .collect(),
        })))
    }
    pub fn snapshot(&self, offset: usize) -> Value {
        self.view(Some(offset))
    }
    /// Parked copies expose step controls, never their conversation text.
    pub fn controls(&self) -> Value {
        self.view(None)
    }
    fn view(&self, offset: Option<usize>) -> Value {
        let Ok(s) = self.0.lock() else {
            return Value::Null;
        };
        let offset = offset.unwrap_or(s.messages.len());
        let start = if offset <= s.messages.len() {
            offset
        } else {
            0
        };
        json!({"round":s.round,"current":s.current,"checking":s.checking,"demo":s.demo,"offset":start,
            "messages":&s.messages[start..],"members":s.slots.iter().map(|p|json!({
                "name":p.name,"role":p.role,"pending":p.pending,"paused":p.paused
            })).collect::<Vec<_>>()})
    }
    pub fn history(&self) -> Vec<Value> {
        self.0
            .lock()
            .map(|s| s.messages.clone())
            .unwrap_or_default()
    }
    pub fn paused(&self) -> bool {
        self.0
            .lock()
            .is_ok_and(|s| s.current.is_some_and(|i| s.slots[i].paused))
    }
    pub fn checking(&self) {
        if let Ok(mut s) = self.0.lock() {
            s.checking = true;
        }
    }
    pub fn control(&self, msg: &Value) -> Result<()> {
        let mut s = self.0.lock().map_err(|_| "Closed")?;
        let i = msg["slot"].as_u64().ok_or("Missing recipient")? as usize;
        let expired = tr(
            "This step already started. Choose a waiting member.",
            "此步骤已开始，请选择待执行成员。",
        );
        if msg["round"] != s.round || s.slots.get(i).is_none_or(|p| !p.pending) {
            return Err(expired.into());
        }
        if msg["cmd"] == "roomPause" {
            s.slots[i].paused = msg["paused"].as_bool().ok_or("Invalid pause")?;
            return Ok(());
        }
        let text = super::field(msg, "text")?.trim();
        if s.demo
            || s.sent >= 12
            || text.is_empty()
            || text.chars().count() > 1500
            || text
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
            || protection::credential_literal(text)
        {
            return Err(tr(
                "Check for secrets or length. Limit 12 messages per run.",
                "请检查凭据和长度，每次协作最多追加 12 条消息。",
            )
            .into());
        }
        let slot = &mut s.slots[i];
        let target = format!("${} · {}", slot.name, slot.role);
        slot.notes.push(text.to_owned());
        s.sent += 1;
        s.push("user", "", &target, text);
        Ok(())
    }

    pub fn retry(&self, round: usize) {
        if let Ok(mut s) = self.0.lock() {
            s.round = round;
            for slot in s.slots.iter_mut().skip(1) {
                slot.pending = true;
                slot.paused = false
            }
            s.push(
                "system",
                "mOne",
                "",
                tr(
                    "Changes requested. Returning feedback to the builder.",
                    "审查要求修改，已将意见交回实现者。",
                ),
            );
        }
    }
    pub fn begin(&self, i: usize, stop: &AtomicBool) -> Result<Vec<String>> {
        let start = Instant::now();
        loop {
            if stop.load(Ordering::Acquire) {
                return Err("Stopped".into());
            }
            let mut s = self.0.lock().map_err(|_| "Closed")?;
            s.current = Some(i);
            let p = s.slots.get_mut(i).ok_or("Missing member")?;
            if !p.paused {
                p.pending = false;
                let notes = std::mem::take(&mut p.notes);
                let demo = s.demo;
                drop(s);
                if demo {
                    for _ in 0..9 {
                        if stop.load(Ordering::Acquire) {
                            return Err("Stopped".into());
                        }
                        thread::sleep(Duration::from_millis(70));
                    }
                }
                return Ok(notes);
            }
            drop(s);
            if start.elapsed() > Duration::from_secs(900) {
                return Err(tr("Pause expired.", "暂停已超时。").into());
            }
            thread::sleep(Duration::from_millis(80));
        }
    }
    pub fn record(&self, kind: &str, name: &str, role: &str, text: &str) {
        if let Ok(mut s) = self.0.lock() {
            s.checking = false;
            if let Some(i) = s.current.take() {
                s.slots[i].pending = false;
                s.slots[i].paused = false;
            }
            let safe = if protection::credential_literal(text) {
                tr("Sensitive content omitted.", "已略去疑似含凭据的内容。")
            } else {
                text
            };
            s.push(kind, name, role, safe);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pending_messages_are_bounded_and_consumed_once() {
        let r = Room::new(
            &[("plan".into(), "A".into()), ("build".into(), "B".into())],
            false,
        );
        let stop = AtomicBool::new(false);
        let msg = json!({"cmd":"roomPost","round":0,"slot":1,"text":"also add a test"});
        r.control(&msg).unwrap();
        let pause = json!({"cmd":"roomPause","round":0,"slot":1,"paused":true});
        r.control(&pause).unwrap();
        assert_eq!(r.snapshot(1)["members"][1]["paused"], true);
        assert!(r.begin(1, &AtomicBool::new(true)).is_err());
        r.control(&json!({"cmd":"roomPause","round":0,"slot":1,"paused":false}))
            .unwrap();
        assert!(r.begin(0, &stop).unwrap().is_empty());
        assert_eq!(r.begin(1, &stop).unwrap(), ["also add a test"]);
        assert!(r.control(&msg).is_err());
        r.retry(1);
        assert!(r.control(&msg).is_err());
        assert!(r.begin(1, &stop).unwrap().is_empty());
        assert_eq!(r.snapshot(1)["messages"].as_array().unwrap().len(), 1);
    }
}
