//! The dashboard's "Switch groups" popup: the groups, the account each is
//! on and what is left, with keys for what `hashi group` does.

use crossterm::event::KeyCode;
use ratatui::Frame;
use ratatui::text::{Line, Span};
use ratatui::widgets::Cell;

use super::app::{App, Popup};
use super::forms::{FieldError, edit};
use super::panels::{fitted, list_popup, muted_line, with_errors};
use super::theme as t;
use super::ui::{form_field, form_text, form_toggle, key_hint, plain, strong};
use crate::accounts::group::{self, Group, Report};
use crate::accounts::{self as acct};
use crate::agent::AgentKind;
use crate::usage::Strategy;
use crate::util::now_ms;

/// Who the audit log says switched from here.
const BY: &str = "dashboard";

/// The add or edit form.
#[derive(Debug, Clone)]
pub struct GroupForm {
    /// The group being edited, or `None` for a new one.
    pub editing: Option<String>,
    /// Focused field: name, agent, accounts, switch at, strategy, mode.
    pub field: usize,
    /// Name.
    pub name: String,
    /// Agent.
    pub agent: String,
    /// Accounts, separated by commas.
    pub members: String,
    /// Percent used at which it moves on.
    pub at: u8,
    /// Index into [`Strategy::ALL`].
    pub strategy: usize,
    /// Switches on its own.
    pub auto: bool,
    /// The field that failed and why.
    pub error: Option<FieldError>,
}

impl GroupForm {
    /// Number of fields.
    pub const FIELDS: usize = 6;
    /// Labels, in field order.
    pub const LABELS: [&'static str; Self::FIELDS] =
        ["name", "agent", "accounts", "switch at", "strategy", "mode"];

    /// An empty form for a Claude Code group.
    #[must_use]
    pub fn new() -> Self {
        Self {
            editing: None,
            field: 0,
            name: String::new(),
            agent: "claude".to_owned(),
            members: String::new(),
            at: crate::usage::DEFAULT_ROTATE_AT,
            strategy: 0,
            auto: true,
            error: None,
        }
    }

    /// A form for changing `g`.
    #[must_use]
    pub fn edit(g: &Group) -> Self {
        Self {
            editing: Some(g.name.clone()),
            field: 2,
            name: g.name.clone(),
            agent: g.agent.as_str().to_owned(),
            members: g.members.join(","),
            at: g.switch_at,
            strategy: Strategy::ALL
                .iter()
                .position(|s| *s == g.strategy)
                .unwrap_or(0),
            auto: g.auto,
            error: None,
        }
    }

    fn text_mut(&mut self) -> Option<&mut String> {
        match self.field {
            0 if self.editing.is_none() => Some(&mut self.name),
            1 if self.editing.is_none() => Some(&mut self.agent),
            2 => Some(&mut self.members),
            _ => None,
        }
    }

    fn step(&mut self, by: isize) {
        match self.field {
            3 => {
                let next = i16::from(self.at) + if by < 0 { -5 } else { 5 };
                self.at = u8::try_from(next.clamp(
                    i16::from(crate::usage::MIN_ROTATE_AT),
                    i16::from(crate::usage::MAX_ROTATE_AT),
                ))
                .unwrap_or(crate::usage::DEFAULT_ROTATE_AT);
            }
            4 => self.strategy = super::forms::cycle(self.strategy, Strategy::ALL.len(), by),
            5 => self.auto = !self.auto,
            _ => {}
        }
    }

    fn strategy(&self) -> Strategy {
        Strategy::ALL
            .get(self.strategy)
            .copied()
            .unwrap_or_default()
    }
}

impl Default for GroupForm {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    /// The groups, or none when they cannot be read.
    fn groups(&self) -> Vec<Group> {
        self.home()
            .and_then(|h| group::load(&h).ok())
            .unwrap_or_default()
    }

    fn after_switch(&mut self, r: &Report) {
        let line = r.line(now_ms());
        if r.switched {
            self.state.bus.log(line.clone());
            self.cache.clear();
            self.forget_plain_logins();
        }
        self.notify(line);
    }

    /// Keys in the "Switch groups" popup.
    pub(crate) fn groups_key(&mut self, mut selected: usize, code: KeyCode) -> Option<Popup> {
        let groups = self.groups();
        if super::manage::closes(code) {
            return None;
        }
        if super::manage::list_nav(&mut selected, groups.len(), code) {
            return Some(Popup::Groups { selected });
        }
        if code == KeyCode::Char('a') {
            return Some(Popup::GroupForm(Box::default()));
        }
        let (Some(home), Some(g)) = (self.home(), groups.get(selected).cloned()) else {
            return Some(Popup::Groups { selected });
        };
        let store = std::sync::Arc::clone(&self.state.store);
        match code {
            KeyCode::Enter | KeyCode::Char('w') => {
                match group::switch_to(&store, &home, &g.name, None, BY) {
                    Ok(r) => self.after_switch(&r),
                    Err(e) => self.notify(format!("{e:#}")),
                }
            }
            KeyCode::Char('n') => match group::next(&store, &home, &g.name, false, BY) {
                Ok(r) => self.after_switch(&r),
                Err(e) => self.notify(format!("{e:#}")),
            },
            KeyCode::Char('c') => match group::check(&store, &home, &g.name, BY, false) {
                Ok(r) => self.after_switch(&r),
                Err(e) => self.notify(format!("{e:#}")),
            },
            KeyCode::Char('e') => return Some(Popup::GroupForm(Box::new(GroupForm::edit(&g)))),
            KeyCode::Char('m') => {
                let mut all = groups;
                let mut changed = g.clone();
                changed.auto = !g.auto;
                match group::validate(&store, &all, &changed) {
                    Ok(()) => {
                        all[selected] = changed;
                        match group::save(&home, &all) {
                            Ok(()) => {
                                self.audit(
                                    "group.update",
                                    &g.name,
                                    if g.auto { "manual" } else { "auto" },
                                );
                                self.notify(if g.auto {
                                    format!("{} now switches only when asked", g.name)
                                } else {
                                    format!("{} now switches on its own", g.name)
                                });
                            }
                            Err(e) => self.notify(format!("{e:#}")),
                        }
                    }
                    Err(e) => self.notify(format!("{e:#}")),
                }
            }
            KeyCode::Char('l') => {
                let mut all = groups;
                all[selected].locked = !g.locked;
                match group::save(&home, &all) {
                    Ok(()) => {
                        let action = if g.locked {
                            "group.unlock"
                        } else {
                            "group.lock"
                        };
                        self.audit(action, &g.name, "");
                        self.notify(if g.locked {
                            format!("{} is unlocked", g.name)
                        } else {
                            format!(
                                "{} is locked: agents and scripts can switch {} only between {}",
                                g.name,
                                g.agent,
                                g.members.join(", ")
                            )
                        });
                    }
                    Err(e) => self.notify(format!("{e:#}")),
                }
            }
            KeyCode::Char('p') => {
                let cmd = format!("claude mcp add hashi-{0} -- hashi group mcp {0}", g.name);
                self.copy(&cmd, "MCP setup command copied");
            }
            KeyCode::Char('x') => {
                return Some(Popup::ConfirmRemoveGroup {
                    name: g.name,
                    selected,
                });
            }
            _ => {}
        }
        Some(Popup::Groups { selected })
    }

    /// Keys in the remove confirmation.
    pub(crate) fn confirm_remove_group_key(
        &mut self,
        name: String,
        selected: usize,
        code: KeyCode,
    ) -> Option<Popup> {
        match code {
            KeyCode::Char('y' | 'Y') => {
                if let Some(home) = self.home() {
                    let result = group::load(&home).and_then(|mut all| {
                        all.retain(|g| g.name != name);
                        group::save(&home, &all)
                    });
                    match result {
                        Ok(()) => {
                            self.audit("group.remove", &name, "");
                            self.notify(format!("removed switch group {name}"));
                        }
                        Err(e) => self.notify(format!("{e:#}")),
                    }
                }
                Some(Popup::Groups { selected: 0 })
            }
            KeyCode::Char('n' | 'N') | KeyCode::Esc => Some(Popup::Groups { selected }),
            _ => Some(Popup::ConfirmRemoveGroup { name, selected }),
        }
    }

    /// Keys in the add or edit form.
    pub(crate) fn group_form_key(
        &mut self,
        mut form: Box<GroupForm>,
        code: KeyCode,
    ) -> Option<Popup> {
        let editing = form.editing.is_some();
        match code {
            KeyCode::Esc => return Some(Popup::Groups { selected: 0 }),
            KeyCode::Enter => return self.save_group(form),
            _ if super::manage::nav(&mut form.field, GroupForm::FIELDS, code, |i| {
                editing && i < 2
            }) => {}
            KeyCode::Left if form.field >= 3 => form.step(-1),
            KeyCode::Right | KeyCode::Char(' ') if form.field >= 3 => form.step(1),
            _ => {
                if let Some(text) = form.text_mut()
                    && edit(text, code, 200)
                {
                    form.error = None;
                }
            }
        }
        Some(Popup::GroupForm(form))
    }

    fn save_group(&mut self, mut form: Box<GroupForm>) -> Option<Popup> {
        let Some(home) = self.home() else {
            return Some(Popup::GroupForm(form));
        };
        let agent = match form.agent.trim().parse::<AgentKind>() {
            Ok(a) => a,
            Err(e) => {
                form.error = Some((1, e.to_string()));
                return Some(Popup::GroupForm(form));
            }
        };
        let mut all = match group::load(&home) {
            Ok(g) => g,
            Err(e) => {
                form.error = Some((0, format!("{e:#}")));
                return Some(Popup::GroupForm(form));
            }
        };
        let name = form.name.trim().to_owned();
        let members = group::parse_members(&[form.members.clone()]);
        let mut g = match &form.editing {
            Some(old) => match all.iter().find(|g| g.name == *old) {
                Some(g) => g.clone(),
                None => {
                    form.error = Some((0, format!("switch group {old} is gone")));
                    return Some(Popup::GroupForm(form));
                }
            },
            None => {
                if all.iter().any(|g| g.name == name) {
                    form.error = Some((0, format!("a switch group named {name} already exists")));
                    return Some(Popup::GroupForm(form));
                }
                Group::new(&name, agent, Vec::new())
            }
        };
        g.held.retain(|k, _| members.contains(k));
        g.members = members;
        g.switch_at = form.at;
        g.strategy = form.strategy();
        g.auto = form.auto;
        if let Err(e) = group::validate(&self.state.store, &all, &g) {
            let text = format!("{e:#}");
            let field = if text.contains("group name") {
                0
            } else if text.contains("cannot be switched")
                || text.contains("switch") && text.contains("agent")
            {
                1
            } else if text.contains("on its own") {
                5
            } else {
                2
            };
            form.error = Some((field, text));
            return Some(Popup::GroupForm(form));
        }
        let detail = format!("{}: {}", g.agent, g.members.join(","));
        let action = if form.editing.is_some() {
            match all.iter_mut().find(|x| x.name == g.name) {
                Some(slot) => *slot = g.clone(),
                None => all.push(g.clone()),
            }
            "group.update"
        } else {
            all.push(g.clone());
            "group.add"
        };
        if let Err(e) = group::save(&home, &all) {
            form.error = Some((0, format!("{e:#}")));
            return Some(Popup::GroupForm(form));
        }
        self.audit(action, &g.name, &detail);
        let active = acct::switch::active(&home, g.agent);
        self.notify(if g.has(&active) {
            format!("saved {}; plain {} is on {active}", g.name, g.agent)
        } else {
            format!(
                "saved {}; press enter to start plain {} on it",
                g.name, g.agent
            )
        });
        let selected = all.iter().position(|x| x.name == g.name).unwrap_or(0);
        Some(Popup::Groups { selected })
    }
}

/// Draws the "Switch groups" popup.
pub(crate) fn render_list(app: &App, frame: &mut Frame, selected: usize) {
    let home = app.home();
    let groups = app.groups();
    let now = now_ms();
    let statuses: Vec<Option<group::Status>> = groups
        .iter()
        .map(|g| {
            home.as_ref()
                .and_then(|h| group::status(&app.state.store, h, &g.name).ok())
        })
        .collect();
    let rows: Vec<Vec<Cell<'static>>> = groups
        .iter()
        .zip(&statuses)
        .map(|(g, s)| {
            let on = s
                .as_ref()
                .and_then(|s| s.member_status.iter().find(|m| m.active))
                .map_or_else(
                    || "outside".to_owned(),
                    |m| match m.summary.headroom_pct() {
                        Some(h) => format!("{} ({h}% left)", m.name),
                        None => m.name.clone(),
                    },
                );
            let mut mode = if g.auto { "auto" } else { "manual" }.to_owned();
            if g.locked {
                mode.push_str(", locked");
            }
            vec![
                Cell::from(Span::styled(g.name.clone(), strong())),
                Cell::from(Span::styled(g.agent.as_str().to_owned(), plain())),
                Cell::from(Span::styled(g.members.join(", "), plain())),
                Cell::from(Span::styled(on, plain())),
                Cell::from(Span::styled(format!("{}%", g.switch_at), plain())),
                Cell::from(Span::styled(mode, t::muted())),
            ]
        })
        .collect();
    let mut foot = Vec::new();
    match statuses.get(selected).and_then(Option::as_ref) {
        Some(s) => {
            for line in group::member_lines(s, now) {
                foot.push(Line::from(Span::styled(format!("  {line}"), plain())));
            }
            let r = Report {
                group: s.group.name.clone(),
                agent: s.group.agent,
                decision: s.now.clone(),
                switched: false,
                error: None,
            };
            foot.push(muted_line(format!("  now: {}", r.line(now))));
            if let Some(last) = &s.group.last {
                foot.push(muted_line(format!(
                    "  last switch {} ago: {} to {} by {}",
                    crate::util::human_age(last.at),
                    last.from,
                    last.to,
                    last.by
                )));
            }
        }
        None => foot.push(muted_line(
            "No switch groups yet. Press a to put two or more of your logins in one: the plain \
             command moves to the next when the one in use reaches the threshold.",
        )),
    }
    foot.push(Line::raw(""));
    list_popup(
        frame,
        "switch groups",
        &[
            ("name", 12),
            ("agent", 8),
            ("accounts", 0),
            ("on", 22),
            ("at", 4),
            ("mode", 14),
        ],
        &[2, 5],
        rows,
        selected,
        foot,
        &[
            ("enter", "switch to best"),
            ("n", "next"),
            ("c", "check"),
            ("a", "add"),
            ("e", "edit"),
            ("m", "auto/manual"),
            ("l", "lock"),
            ("p", "copy MCP command"),
            ("x", "remove"),
            ("esc", "close"),
        ],
    );
}

/// Draws the add or edit form.
pub(crate) fn render_form(frame: &mut Frame, form: &GroupForm, tick: u64) {
    const W: usize = 10;
    let f = |i: usize| form.field == i;
    let label = |i: usize| GroupForm::LABELS[i];
    let fixed = |s: &str| vec![Span::styled(s.to_owned(), t::muted())];
    let fields = vec![
        form_field(
            f(0),
            label(0),
            W,
            if form.editing.is_some() {
                fixed(&form.name)
            } else {
                form_text(&form.name, f(0), "pair", tick)
            },
        ),
        form_field(
            f(1),
            label(1),
            W,
            if form.editing.is_some() {
                fixed(&form.agent)
            } else {
                form_text(&form.agent, f(1), "claude", tick)
            },
        ),
        form_field(
            f(2),
            label(2),
            W,
            form_text(&form.members, f(2), "work,personal", tick),
        ),
        form_field(
            f(3),
            label(3),
            W,
            form_toggle(&format!("{}% used", form.at), f(3)),
        ),
        form_field(
            f(4),
            label(4),
            W,
            form_toggle(form.strategy().as_str(), f(4)),
        ),
        form_field(
            f(5),
            label(5),
            W,
            form_toggle(
                if form.auto {
                    "switch on its own"
                } else {
                    "only when asked"
                },
                f(5),
            ),
        ),
    ];
    let mut lines = with_errors(fields, form.error.as_ref(), W + 2);
    lines.push(Line::raw(""));
    lines.push(muted_line(
        "  Login accounts in order, and `default` for your own login.",
    ));
    lines.push(Line::raw(""));
    lines.push(key_hint(&[
        ("↑↓", "field"),
        ("←→", "change"),
        ("enter", "save"),
        ("esc", "back"),
    ]));
    let title = if form.editing.is_some() {
        "edit switch group"
    } else {
        "new switch group"
    };
    fitted(frame, 76, title, lines);
}

/// Draws the remove confirmation.
pub(crate) fn render_confirm_remove(frame: &mut Frame, name: &str) {
    fitted(
        frame,
        64,
        "remove switch group",
        vec![
            Line::from(vec![
                Span::styled("Remove switch group ", plain()),
                Span::styled(name.to_owned(), t::bold(t::PINK)),
                Span::styled("?", plain()),
            ]),
            muted_line("The plain command stays on the account it is on."),
            Line::raw(""),
            key_hint(&[("y", "remove"), ("n", "keep")]),
        ],
    );
}
