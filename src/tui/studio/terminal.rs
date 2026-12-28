//! Terminal-only input, mouse routing and presentation guards. All task
//! decisions use the same workflow operations as the desktop.
use super::{Agent, Desk, Exit, Page, Projects, Result, Target, input, smart, tr};
use crate::tui::actions;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use std::time::Duration;

impl Desk {
    pub(super) fn insert(&mut self, text: &str) {
        if self.models.open() {
            self.models.paste(text);
            return;
        }
        if self.language.open() {
            return;
        }
        if let Some(coach) = &mut self.coach {
            if self.access.can_request_network {
                coach.paste(text);
            }
            return;
        }
        if self.page != Page::Write || !self.agent.online() {
            return;
        }
        input::insert_text(&mut self.prompt, &mut self.cursor, text, &mut self.notice);
    }

    pub(super) fn key(&mut self, key: KeyCode, history: &mut Projects) -> Result<Option<Exit>> {
        use KeyCode::*;
        if self.models.open() && key != F(3) {
            if self.models.handle(key) {
                self.use_model();
                let consent = self.page == Page::Consent;
                self.change_page(Page::Write);
                if consent && self.agent.online() {
                    self.review_task()?;
                }
            }
            return Ok(None);
        }
        if self.language.handle(key, &mut self.notice) {
            return Ok(None);
        }
        self.notice.clear();
        if key == F(3) {
            self.lock_offline()?;
            return Ok(None);
        }
        if let Some(coach) = &mut self.coach {
            if key == F(10) || coach.key(key, &self.root, self.access)? {
                self.coach = None;
            }
            return Ok(None);
        }
        if key == F(8)
            && self.agent != Agent::Demo
            && self.access.can_request_network
            && matches!(self.page, Page::Write | Page::Agents | Page::Consent)
        {
            self.confirmed_visible = false;
            self.models.show();
            return Ok(None);
        }
        if key == F(10)
            && self.agent != Agent::Demo
            && matches!(self.page, Page::Write | Page::Results)
        {
            let task = self.current()?;
            if self.blocked || task.patch(None)? != self.patch {
                return Err(tr(
                    "Copy changed. Reopen to inspect changes.",
                    "副本已变化，请重开项目检查。",
                )
                .into());
            }
            let finding = self
                .outcome
                .as_ref()
                .map_or(smart::Finding::Untested, |r| r.finding);
            self.coach = Some(smart::Panel::for_copy(
                &self.name,
                &task,
                &self.patch,
                finding,
            )?);
            return Ok(None);
        }
        if key == F(1) && matches!(self.page, Page::Write | Page::Results | Page::Applied) {
            return Ok(Some(Exit::Advanced));
        }
        match self.page {
            Page::Write => match key {
                Esc => return Ok(Some(Exit::Home)),
                F(7) | Tab if self.agent != Agent::Demo => {
                    self.index = self
                        .choices
                        .iter()
                        .position(|c| c == &self.agent)
                        .unwrap_or(0);
                    self.change_page(Page::Agents)
                }
                F(6) if self.agent.online() => {
                    self.index = usize::from(!self.include_reply && !self.last_reply.is_empty());
                    self.change_page(Page::Chats)
                }
                Enter => self.review_task()?,
                _ if self.agent.online() => {
                    input::edit_text(&mut self.prompt, &mut self.cursor, key, &mut self.notice);
                }
                _ => (),
            },
            Page::Agents | Page::Chats => {
                let agents = self.page == Page::Agents;
                let count = if agents {
                    self.choices.len() + 1
                } else {
                    usize::from(!self.last_reply.is_empty()) + 1
                };
                match key {
                    Esc => self.change_page(Page::Write),
                    Char('n' | 'N') if !agents => self.index = count - 1,
                    Enter => {
                        if agents {
                            if self.index == self.choices.len() {
                                return Ok(Some(Exit::Assistants));
                            }
                            self.select_agent(self.choices[self.index].clone());
                        } else {
                            self.include_reply = self.index == 0 && !self.last_reply.is_empty();
                        }
                        self.change_page(Page::Write)
                    }
                    _ => actions::cycle(&mut self.index, count, key),
                }
            }
            Page::Consent | Page::Apply | Page::Discard => match key {
                Esc | Char('n' | 'N') => self.decide(false, history)?,
                Char('y' | 'Y') if self.confirmed_visible => self.decide(true, history)?,
                _ => self.scroll(key),
            },
            Page::Running => {
                if key == Esc {
                    self.stop();
                }
            }
            Page::Results => match key {
                Esc => return Ok(Some(Exit::Home)),
                Enter => self.review_apply()?,
                Char('v' | 'V') if !self.blocked => self.change_page(Page::Diff),
                Char('l' | 'L') => self.change_page(Page::Log),
                Char('c' | 'C') => self.refine(history)?,
                Char('d' | 'D') => self.review_restore()?,
                _ => self.scroll(key),
            },
            Page::Diff | Page::Log => match key {
                Enter | Esc => self.change_page(Page::Results),
                _ => self.scroll(key),
            },
            Page::Applied => match key {
                Char('c' | 'C') => self.refine(history)?,
                Enter | Esc => return Ok(Some(Exit::Home)),
                _ => (),
            },
        }
        Ok(None)
    }

    fn scroll(&mut self, key: KeyCode) {
        use KeyCode::*;
        self.scroll = match key {
            Up | Left => self.scroll.saturating_sub(1),
            Down | Right => self.scroll.saturating_add(1),
            PageUp => self.scroll.saturating_sub(8),
            PageDown => self.scroll.saturating_add(8),
            Home => 0,
            End => self.limit,
            _ => self.scroll,
        }
        .min(self.limit);
    }

    pub(super) fn interact(
        &mut self,
        terminal: &mut ratatui::DefaultTerminal,
        history: &mut Projects,
    ) -> Result<Exit> {
        loop {
            self.poll();
            let area = terminal.draw(|f| self.draw(f))?.area;
            let small = area.width < 60 || area.height < 16;
            if (self.job.is_some()
                || self.models.waiting()
                || self.coach.as_ref().is_some_and(|p| p.waiting()))
                && !event::poll(Duration::from_millis(100))?
            {
                continue;
            }
            let key = match event::read()? {
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') {
                        return Ok(Exit::Quit);
                    }
                    if small {
                        if k.code == KeyCode::Esc {
                            if self.job.is_some() {
                                self.stop();
                            } else {
                                return Ok(Exit::Home);
                            }
                        }
                        continue;
                    }
                    if k.modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER)
                        || (k.kind == KeyEventKind::Repeat
                            && !matches!(
                                k.code,
                                KeyCode::Backspace
                                    | KeyCode::Left
                                    | KeyCode::Right
                                    | KeyCode::Down
                                    | KeyCode::Up
                            ))
                    {
                        continue;
                    }
                    if k.code == KeyCode::Enter
                        && k.modifiers.contains(KeyModifiers::SHIFT)
                        && !self.language.open()
                    {
                        self.insert("\n");
                        continue;
                    }
                    k.code
                }
                Event::Mouse(m) if !small => {
                    let Some(hit) = self.controls.hit(m) else {
                        continue;
                    };
                    if self.models.open() {
                        let Some(code) = self.models.mouse(hit) else {
                            continue;
                        };
                        code
                    } else if self.language.open() {
                        let Some(code) = self.language.mouse(hit) else {
                            continue;
                        };
                        code
                    } else {
                        match hit {
                            Target::Key(key) => key,
                            Target::Row(i) => {
                                self.index = i;
                                KeyCode::Enter
                            }
                            _ => continue,
                        }
                    }
                }
                Event::Paste(text) if !small && !self.language.open() => {
                    self.insert(&text);
                    continue;
                }
                _ => continue,
            };
            match self.key(key, history) {
                Ok(Some(exit)) => return Ok(exit),
                Err(err) => self.notice = err.to_string(),
                _ => (),
            }
        }
    }
}
