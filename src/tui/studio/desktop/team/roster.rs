//! Freeze the execution order, permissions and repair budget before consent.
use super::{
    Desk, Workspace,
    member::{Member, Role},
};
use crate::{Result, tr};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    Team,
    Direct,
    ReviewOnly,
}

impl Layout {
    fn role(self, slot: usize) -> Role {
        match (self, slot) {
            (Self::Team, 0) => Role::Plan,
            (Self::Team, 1) | (Self::Direct, _) => Role::Build,
            (Self::Team, _) | (Self::ReviewOnly, _) => Role::Review,
        }
    }

    fn validate(self, msg: &Value) -> Result<usize> {
        let members = msg["members"].as_array().ok_or("Missing members")?;
        let count = members.len();
        if count == 0 || (self == Self::Direct && count != 1) || (self == Self::Team && count < 3) {
            return Err("Incomplete team".into());
        }
        let mut reviewers = std::collections::HashSet::new();
        let mut used = std::collections::HashSet::new();
        for (i, m) in members.iter().enumerate() {
            let model = m.get("model").ok_or("Select a model")?.to_string();
            if self.role(i) == Role::Review && !reviewers.insert(model.clone()) {
                return Err(tr("Duplicate reviewer.", "请勿重复指定同一审查成员。").into());
            }
            used.insert(model);
        }
        if let Some(expected) = msg.get("participants") {
            let selected = expected.as_array().ok_or("Missing participants")?;
            if used.len() != selected.len()
                || !selected.iter().all(|key| used.remove(&key.to_string()))
            {
                return Err(tr(
                    "Check member assignments.",
                    "角色分配与勾选的成员不一致，请重新分配。",
                )
                .into());
            }
        }

        Ok(count)
    }
}

pub(super) struct Roster {
    members: Vec<Member>,
    pub(super) repairs: usize,
}

impl Roster {
    pub(super) fn prepare(ui: &Workspace, desk: &Desk, msg: &Value, demo: bool) -> Result<Self> {
        let layout = if !demo && msg["reviewOnly"] == true {
            Layout::ReviewOnly
        } else if !demo && msg["direct"] == true {
            Layout::Direct
        } else {
            Layout::Team
        };
        let repairs = if demo {
            1
        } else {
            let n = msg
                .get("repairs")
                .map_or(Some(0), Value::as_u64)
                .ok_or("Invalid repair count")?;
            if n > 2 || (n > 0 && layout != Layout::Team) {
                return Err("Invalid repair count".into());
            }
            n as usize
        };
        let count = if demo { 3 } else { layout.validate(msg)? };
        let members = (0..count)
            .map(|slot| {
                let item = (!demo).then(|| &msg["members"][slot]);
                Member::prepare(ui, desk, slot, layout.role(slot), item)
            })
            .collect::<Result<_>>()?;
        Ok(Self { members, repairs })
    }

    pub(super) fn members(&self) -> &[Member] {
        &self.members
    }

    pub(super) fn planner(&self) -> Option<&Member> {
        self.members.iter().find(|m| m.role == Role::Plan)
    }

    pub(super) fn builder(&self) -> Option<&Member> {
        self.members.iter().find(|m| m.role == Role::Build)
    }

    pub(super) fn reviewers(&self) -> impl Iterator<Item = &Member> {
        self.members.iter().filter(|m| m.role == Role::Review)
    }

    pub(super) fn max_calls(&self) -> usize {
        // Only full teams can repair. The planner runs once.
        self.members.len() + self.repairs * (self.members.len() - 1)
    }

    pub(super) fn slots(&self) -> Vec<(String, String)> {
        self.members
            .iter()
            .map(|m| (m.role.label().to_owned(), m.name().to_owned()))
            .collect()
    }

    pub(super) fn timeline(&self, mut slots: Vec<(String, String)>) -> Vec<(String, String)> {
        let check = self
            .members
            .iter()
            .position(|m| m.role == Role::Review)
            .unwrap_or(slots.len());
        slots.insert(check, (super::check_label().to_owned(), "mOne".to_owned()));
        slots
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn untrusted_role_fields_cannot_grant_builder_privileges() {
        let request = json!({"members":[{"model":"test","role":"build"}]});
        assert_eq!(Layout::ReviewOnly.validate(&request).unwrap(), 1);
        assert_eq!(Layout::ReviewOnly.role(0), Role::Review);
        assert!(Layout::Team.validate(&request).is_err());
        assert_eq!(Layout::Direct.role(0), Role::Build);
        let request = json!({"members":[{"model":1},{"model":1},{"model":1},{"model":2}]});
        assert!(Layout::Direct.validate(&request).is_err());
        let slots = Layout::Team.validate(&request).unwrap();
        let roles: Vec<_> = (0..slots).map(|slot| Layout::Team.role(slot)).collect();
        assert_eq!(roles, [Role::Plan, Role::Build, Role::Review, Role::Review]);
    }
}
