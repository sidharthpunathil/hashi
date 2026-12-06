//! The dashboard's "Switch groups" popup: the groups, the account each is
//! on and what is left, with keys for what `hashi group` does.

use crossterm::event::KeyCode;
use ratatui::Frame;
use ratatui::text::{Line, Span};
use ratatui::widgets::Cell;

use super::app::{App, Popup};
use super::forms::{FieldError, edit};
use super::panels::{fitted, list_popup, muted_line};
use super::theme as t;
use super::ui::{form_field, form_text, form_toggle, key_hint, plain, strong};
use crate::accounts::group::{self, Group, Report};
use crate::accounts::{self as acct};
use crate::agent::AgentKind;
use crate::usage::Strategy;
use crate::util::{now_ms, truncate};

/// Who the audit log says switched from here.
const BY: &str = "dashboard";

/// One account the form can put in the group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    /// Account name.
    pub name: String,
    /// What to show next to it: usage, in use, disabled.
    pub note: String,
}

/// The add or edit form.
#[derive(Debug, Clone)]
pub struct GroupForm {
    /// The group being edited (its name before any rename), or `None` for
    /// a new one.
    pub editing: Option<String>,
    /// Focused field: name, agent, accounts, switch at, strategy, mode.
    pub field: usize,
    /// Name.
    pub name: String,
    /// The agent whose plain command it switches.
    pub agent: AgentKind,
    /// The accounts it can hold, for the agent.
    pub choices: Vec<Pick>,
    /// The highlighted account while the accounts field is focused.
    pub cursor: usize,
    /// The accounts in the group, in order.
    pub picked: Vec<String>,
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
    /// The accounts field.
    pub const ACCOUNTS: usize = 2;
    /// Labels, in field order.
    pub const LABELS: [&'static str; Self::FIELDS] =
        ["name", "agent", "accounts", "switch at", "strategy", "mode"];

    /// An empty form for a Claude Code group. Its choices are filled by
    /// the dashboard, which knows the accounts.
    #[must_use]
    pub fn new() -> Self {
        Self {
            editing: None,
            field: 0,
            name: String::new(),
            agent: AgentKind::Claude,
            choices: Vec::new(),
            cursor: 0,
            picked: Vec::new(),
            at: crate::usage::DEFAULT_ROTATE_AT,
            strategy: 0,
            auto: true,
            error: None,
        }
    }

    /// A form for changing `g`, on its accounts.
    #[must_use]
    pub fn edit(g: &Group) -> Self {
        Self {
            editing: Some(g.name.clone()),
            field: Self::ACCOUNTS,
            name: g.name.clone(),
            agent: g.agent,
            choices: Vec::new(),
            cursor: 0,
            picked: g.members.clone(),
            at: g.switch_at,
            strategy: Strategy::ALL
                .iter()
                .position(|s| *s == g.strategy)
                .unwrap_or(0),
            auto: g.auto,
            error: None,
        }
    }

    /// The account under the cursor.
    fn current(&self) -> Option<&str> {
        self.choices.get(self.cursor).map(|c| c.name.as_str())
    }

    /// Puts the account under the cursor in the group, last, or takes it
    /// out.
    pub fn toggle(&mut self) {
        let Some(name) = self.current().map(str::to_owned) else {
            return;
        };
        if let Some(i) = self.picked.iter().position(|p| *p == name) {
            self.picked.remove(i);
        } else {
            self.picked.push(name);
        }
    }

    /// Moves the account under the cursor earlier (`by` < 0) or later in
    /// the group's order.
    pub fn reorder(&mut self, by: isize) {
        let Some(name) = self.current() else {
            return;
        };
        let Some(i) = self.picked.iter().position(|p| p == name) else {
            return;
        };
        let j = i.saturating_add_signed(by);
        if j < self.picked.len() && j != i {
            self.picked.swap(i, j);
        }
    }

    /// Changes the focused choice by `by`. Returns whether the agent
    /// changed, which empties the accounts.
    fn step(&mut self, by: isize) -> bool {
        match self.field {
            1 => {
                let agents = acct::switch::agents();
                let i = agents.iter().position(|a| *a == self.agent).unwrap_or(0);
                let next = agents
                    .get(super::forms::cycle(i, agents.len(), by))
                    .copied()
                    .unwrap_or(self.agent);
                let changed = next != self.agent;
                self.agent = next;
                if changed {
                    self.picked.clear();
                    self.cursor = 0;
                }
                return changed;
            }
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
        false
    }

    /// Moves to the next or previous field, or through the accounts while
    /// that field is focused.
    fn move_by(&mut self, by: isize, through_accounts: bool) {
        if through_accounts && self.field == Self::ACCOUNTS {
            let j = self.cursor.checked_add_signed(by);
            if let Some(j) = j.filter(|j| *j < self.choices.len()) {
                self.cursor = j;
                return;
            }
        }
        self.field = super::forms::cycle(self.field, Self::FIELDS, by);
        if self.field == Self::ACCOUNTS {
            self.cursor = if by < 0 {
                self.choices.len().saturating_sub(1)
            } else {
                0
            };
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
            return self.group_form(GroupForm::new());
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
            KeyCode::Char('e') => return self.group_form(GroupForm::edit(&g)),
            KeyCode::Char('m') => {
                let mut all = groups;
                let mut changed = g.clone();
                changed.auto = !g.auto;
                let others: Vec<Group> = all.iter().filter(|x| x.name != g.name).cloned().collect();
                match group::validate(&store, &others, &changed) {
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

    /// Fills the form's choices with the agent's login accounts and
    /// `default`, each with what is left of it.
    pub(crate) fn fill_picks(&self, form: &mut GroupForm) {
        let store = &self.state.store;
        let home = self.home();
        let active = home
            .as_ref()
            .map(|h| acct::switch::active(h, form.agent))
            .unwrap_or_default();
        let mut names = group::candidates(store, form.agent).unwrap_or_default();
        for p in &form.picked {
            if !names.contains(p) {
                names.push(p.clone());
            }
        }
        let now = now_ms();
        form.choices = names
            .into_iter()
            .map(|name| {
                let mut notes = Vec::new();
                if name == acct::DEFAULT {
                    notes.push("your own login".to_owned());
                }
                match store.get_account(form.agent, &name) {
                    Ok(Some(a)) if a.disabled => notes.push("disabled".to_owned()),
                    Ok(None) if name != acct::DEFAULT => notes.push("removed".to_owned()),
                    _ => {}
                }
                if name == active {
                    notes.push("in use".to_owned());
                }
                // `default` shows someone else's figures while switched away.
                if (name != acct::DEFAULT || name == active)
                    && let Ok(s) = store.account_summary(form.agent, &name, form.at, now)
                    && let Some(h) = s.headroom_pct()
                {
                    notes.push(format!("{h}% left"));
                }
                Pick {
                    name,
                    note: notes.join(", "),
                }
            })
            .collect();
        form.cursor = form.cursor.min(form.choices.len().saturating_sub(1));
    }

    /// A form with its choices filled.
    fn group_form(&self, mut form: GroupForm) -> Option<Popup> {
        self.fill_picks(&mut form);
        Some(Popup::GroupForm(Box::new(form)))
    }

    /// Keys in the add or edit form.
    pub(crate) fn group_form_key(
        &mut self,
        mut form: Box<GroupForm>,
        code: KeyCode,
    ) -> Option<Popup> {
        let on_accounts = form.field == GroupForm::ACCOUNTS;
        let choice = matches!(form.field, 1 | 3..=5);
        match code {
            KeyCode::Esc => return Some(Popup::Groups { selected: 0 }),
            KeyCode::Enter => return self.save_group(form),
            KeyCode::Down => form.move_by(1, true),
            KeyCode::Up => form.move_by(-1, true),
            KeyCode::Tab => form.move_by(1, false),
            KeyCode::BackTab => form.move_by(-1, false),
            KeyCode::Char(' ') if on_accounts => form.toggle(),
            KeyCode::Char('[' | '-') if on_accounts => form.reorder(-1),
            KeyCode::Char(']' | '+') if on_accounts => form.reorder(1),
            KeyCode::Left if choice => {
                if form.step(-1) {
                    self.fill_picks(&mut form);
                }
            }
            KeyCode::Right | KeyCode::Char(' ') if choice => {
                if form.step(1) {
                    self.fill_picks(&mut form);
                }
            }
            _ if form.field == 0 => {
                edit(&mut form.name, code, 32);
            }
            _ => return Some(Popup::GroupForm(form)),
        }
        form.error = None;
        Some(Popup::GroupForm(form))
    }

    fn save_group(&mut self, mut form: Box<GroupForm>) -> Option<Popup> {
        let Some(home) = self.home() else {
            return Some(Popup::GroupForm(form));
        };
        let mut all = match group::load(&home) {
            Ok(g) => g,
            Err(e) => {
                form.error = Some((0, format!("{e:#}")));
                return Some(Popup::GroupForm(form));
            }
        };
        let name = form.name.trim().to_owned();
        let old = form.editing.clone();
        let others: Vec<Group> = all
            .iter()
            .filter(|g| Some(&g.name) != old.as_ref())
            .cloned()
            .collect();
        if others.iter().any(|g| g.name == name) {
            form.error = Some((0, format!("a switch group named {name} already exists")));
            return Some(Popup::GroupForm(form));
        }
        let mut g = match &old {
            Some(o) => match all.iter().find(|g| g.name == *o) {
                Some(g) => g.clone(),
                None => {
                    form.error = Some((0, format!("switch group {o} is gone")));
                    return Some(Popup::GroupForm(form));
                }
            },
            None => Group::new(&name, form.agent, Vec::new()),
        };
        if g.agent != form.agent {
            g.held.clear();
            g.last = None;
        }
        g.name.clone_from(&name);
        g.agent = form.agent;
        g.held.retain(|k, _| form.picked.contains(k));
        g.members.clone_from(&form.picked);
        g.switch_at = form.at;
        g.strategy = form.strategy();
        g.auto = form.auto;
        if let Err(e) = group::validate(&self.state.store, &others, &g) {
            let text = format!("{e:#}");
            let field = if text.contains("group name") {
                0
            } else if text.contains("on its own") {
                5
            } else if text.contains("percent") {
                3
            } else if text.contains("cannot be switched") || text.contains("cannot switch") {
                1
            } else {
                GroupForm::ACCOUNTS
            };
            form.error = Some((field, text));
            return Some(Popup::GroupForm(form));
        }
        let detail = match &old {
            Some(o) if *o != g.name => format!(
                "renamed to {}; {}: {}",
                g.name,
                g.agent,
                g.members.join(",")
            ),
            _ => format!("{}: {}", g.agent, g.members.join(",")),
        };
        let action = match &old {
            Some(o) => {
                match all.iter_mut().find(|x| x.name == *o) {
                    Some(slot) => *slot = g.clone(),
                    None => all.push(g.clone()),
                }
                "group.update"
            }
            None => {
                all.push(g.clone());
                "group.add"
            }
        };
        if let Err(e) = group::save(&home, &all) {
            form.error = Some((0, format!("{e:#}")));
            return Some(Popup::GroupForm(form));
        }
        self.audit(action, old.as_deref().unwrap_or(&g.name), &detail);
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
    // Each field's lines, so an error goes under the field's last one.
    let mut fields: Vec<Vec<Line<'static>>> = vec![
        vec![form_field(
            f(0),
            label(0),
            W,
            form_text(&form.name, f(0), "pair", tick),
        )],
        vec![form_field(
            f(1),
            label(1),
            W,
            form_toggle(form.agent.as_str(), f(1)),
        )],
    ];
    let focused = f(GroupForm::ACCOUNTS);
    let mut accounts = Vec::new();
    for (i, c) in form.choices.iter().enumerate() {
        let at = form.picked.iter().position(|p| *p == c.name);
        let here = focused && i == form.cursor;
        let mark = match at {
            Some(n) => format!("[x] {} ", n + 1),
            None => "[ ]   ".to_owned(),
        };
        let name_style = if here {
            t::bold(t::ORCHID)
        } else if at.is_some() {
            plain()
        } else {
            t::muted()
        };
        let value = vec![
            Span::styled(
                mark,
                if at.is_some() {
                    t::fg(t::MINT)
                } else {
                    t::muted()
                },
            ),
            Span::styled(format!("{:<14}", truncate(&c.name, 14)), name_style),
            Span::styled(truncate(&c.note, 34), t::muted()),
        ];
        if i == 0 {
            accounts.push(form_field(focused, label(2), W, value));
        } else {
            let mut spans = vec![Span::raw(" ".repeat(W + 2))];
            spans.extend(value);
            accounts.push(Line::from(spans));
        }
    }
    if accounts.is_empty() {
        accounts.push(form_field(
            focused,
            label(2),
            W,
            vec![Span::styled(
                "no accounts for this agent".to_owned(),
                t::muted(),
            )],
        ));
    }
    fields.push(accounts);
    fields.push(vec![form_field(
        f(3),
        label(3),
        W,
        form_toggle(&format!("{}% used", form.at), f(3)),
    )]);
    fields.push(vec![form_field(
        f(4),
        label(4),
        W,
        form_toggle(form.strategy().as_str(), f(4)),
    )]);
    fields.push(vec![form_field(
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
    )]);
    let mut lines = Vec::new();
    for (i, block) in fields.into_iter().enumerate() {
        lines.extend(block);
        if let Some((_, e)) = form.error.as_ref().filter(|(field, _)| *field == i) {
            lines.push(Line::from(vec![
                Span::raw(" ".repeat(W + 2)),
                Span::styled(format!("✗ {e}"), t::fg(t::ROSE)),
            ]));
        }
    }
    lines.push(Line::raw(""));
    lines.push(muted_line(if focused {
        "  space selects or clears an account; [ and ] move it up or down."
    } else {
        "  The plain command starts on account 1 and moves down the list."
    }));
    lines.push(Line::raw(""));
    lines.push(key_hint(if focused {
        &[
            ("↑↓", "account"),
            ("space", "select"),
            ("[ ]", "order"),
            ("enter", "save"),
            ("esc", "back"),
        ][..]
    } else {
        &[
            ("↑↓", "field"),
            ("←→", "change"),
            ("enter", "save"),
            ("esc", "back"),
        ][..]
    }));
    let title = if form.editing.is_some() {
        "edit switch group"
    } else {
        "new switch group"
    };
    fitted(frame, 84, title, lines);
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
