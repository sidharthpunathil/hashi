//! Switch groups: moving the plain command between a few chosen logins
//! when the one in use is nearly used up.
//!
//! A [`Group`] is a name, one agent [`super::switch`] can switch and an
//! ordered list of its members: login accounts of this machine, or
//! `default` (the owner's original login). When the plain command is on a
//! member that has used `switch_at` percent of a window (or is limited or
//! disabled), [`decide`] picks another member with [`usage::choose`] and
//! [`check`] switches to it. Leaving a member over the threshold holds it
//! until the window that was over resets, so two nearly used logins do not
//! trade places.
//!
//! The rule runs in the server for groups with `auto` on, and on demand
//! from `hashi group check`, `hashi group watch` and the group's MCP server
//! ([`super::group_mcp`]). Those entry points only ever switch between a
//! group's members, which is what an AI agent is given.
//!
//! A locked group keeps callers without a terminal (agents, scripts) off
//! the agent's other accounts: [`guard`] refuses a switch to a non-member,
//! and the CLI refuses changes to that agent's groups. It is a guard
//! against mistakes, not a security boundary: anything running as the
//! owner can read the owner's files.
//!
//! Groups are kept in `<home>/accounts/groups.json`, next to the switch's
//! own `active.json`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::accounts::{self as acct, AccountKind};
use crate::agent::AgentKind;
use crate::store::Store;
use crate::usage::{self, Candidate, Strategy, Summary, UsageState};

/// The file groups are kept in, under `<home>/accounts/`.
pub const FILE: &str = "groups.json";

/// The fewest members a group has.
pub const MIN_MEMBERS: usize = 2;

/// The most members a group has.
pub const MAX_MEMBERS: usize = 16;

/// After switching on its own, a group waits this long before it does
/// again, in milliseconds.
pub const MIN_GAP_MS: i64 = 60_000;

/// How long a member is held when the window that was over has no known
/// reset time, in milliseconds.
pub const HOLD_MS: i64 = 60 * 60_000;

/// The last switch a group made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastSwitch {
    /// When, Unix ms.
    pub at: i64,
    /// The member it left.
    pub from: String,
    /// The member it moved to.
    pub to: String,
    /// Why, in words.
    pub why: String,
    /// Who asked: `auto`, `cli`, `agent` or `dashboard`.
    pub by: String,
}

/// A switch group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    /// Name, 1 to 32 characters from a-z, 0-9 and -.
    pub name: String,
    /// The agent whose plain command it switches.
    pub agent: AgentKind,
    /// Members in order of preference.
    pub members: Vec<String>,
    /// The percent used at which the plain command moves on.
    pub switch_at: u8,
    /// How the next member is chosen.
    #[serde(default)]
    pub strategy: Strategy,
    /// Whether the server and `hashi group watch` act on it.
    pub auto: bool,
    /// Whether callers without a terminal are kept off the agent's other
    /// accounts.
    #[serde(default)]
    pub locked: bool,
    /// Members not to move back to before a time, Unix ms.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub held: BTreeMap<String, i64>,
    /// The last switch it made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<LastSwitch>,
}

impl Group {
    /// A new group with the defaults: switch at 90%, in order, automatic,
    /// unlocked.
    #[must_use]
    pub fn new(name: &str, agent: AgentKind, members: Vec<String>) -> Self {
        Self {
            name: name.to_owned(),
            agent,
            members,
            switch_at: usage::DEFAULT_ROTATE_AT,
            strategy: Strategy::InOrder,
            auto: true,
            locked: false,
            held: BTreeMap::new(),
            last: None,
        }
    }

    /// Whether `name` is a member.
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.members.iter().any(|m| m == name)
    }

    /// When `name` is held until, if it still is at `now`.
    #[must_use]
    pub fn held_until(&self, name: &str, now: i64) -> Option<i64> {
        self.held.get(name).copied().filter(|t| *t > now)
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    groups: Vec<Group>,
}

fn path(home: &Path) -> PathBuf {
    acct::root(home).join(FILE)
}

/// Every group, in the order they were made.
///
/// # Errors
///
/// When the file exists but cannot be read or understood.
pub fn load(home: &Path) -> Result<Vec<Group>> {
    let p = path(home);
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => bail!("cannot read {}: {e}", p.display()),
    };
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let saved: Saved = serde_json::from_str(&text)
        .map_err(|e| anyhow::anyhow!("{} is not valid: {e}", p.display()))?;
    Ok(saved.groups)
}

/// Saves every group, readable only by the owner.
///
/// # Errors
///
/// When the file cannot be written.
pub fn save(home: &Path, groups: &[Group]) -> Result<()> {
    let text = serde_json::to_string_pretty(&serde_json::json!({ "groups": groups }))?;
    super::switch::write_private(&path(home), &format!("{text}\n"))
        .map_err(|e| anyhow::anyhow!("cannot save {}: {e}", path(home).display()))
}

/// The group named `name`.
///
/// # Errors
///
/// When there is none, or the file cannot be read.
pub fn get(home: &Path, name: &str) -> Result<Group> {
    load(home)?
        .into_iter()
        .find(|g| g.name == name)
        .ok_or_else(|| anyhow::anyhow!("no switch group named {}", crate::util::truncate(name, 40)))
}

/// Loads the groups, lets `f` change the one named `name`, and saves them.
fn update<T>(home: &Path, name: &str, f: impl FnOnce(&mut Group) -> T) -> Result<T> {
    let mut groups = load(home)?;
    let Some(g) = groups.iter_mut().find(|g| g.name == name) else {
        bail!("no switch group named {}", crate::util::truncate(name, 40));
    };
    let out = f(g);
    save(home, &groups)?;
    Ok(out)
}

/// Checks a group name: 1 to 32 characters from a-z, 0-9 and -.
///
/// # Errors
///
/// A message saying what is wrong.
pub fn check_name(name: &str) -> Result<(), String> {
    let ok = (1..=32).contains(&name.len())
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if ok {
        Ok(())
    } else {
        Err(format!(
            "group name `{}` must be 1 to 32 characters from a-z, 0-9 and -",
            crate::util::truncate(name, 40)
        ))
    }
}

/// Checks `g` against the accounts in `store` and `others`, every group
/// but the one being checked (before a rename, that is its old name).
///
/// # Errors
///
/// A message saying what is wrong: a bad name or threshold, an agent that
/// cannot be switched, too few or repeated members, a member that is not a
/// login of this machine, or a second automatic group for the agent.
pub fn validate(store: &Store, others: &[Group], g: &Group) -> Result<()> {
    check_name(&g.name).map_err(anyhow::Error::msg)?;
    if !super::switch::supports(g.agent) {
        bail!("{}", super::switch::why_not(g.agent));
    }
    usage::check_rotate_at(g.switch_at).map_err(anyhow::Error::msg)?;
    if g.members.len() < MIN_MEMBERS {
        bail!("a switch group needs at least {MIN_MEMBERS} accounts to switch between");
    }
    if g.members.len() > MAX_MEMBERS {
        bail!("a switch group has at most {MAX_MEMBERS} accounts");
    }
    let mut seen = BTreeSet::new();
    for m in &g.members {
        acct::check_name(m, true).map_err(anyhow::Error::msg)?;
        if !seen.insert(m.as_str()) {
            bail!("{m} is listed twice");
        }
        if m == acct::DEFAULT {
            continue;
        }
        match store.get_account(g.agent, m)? {
            Some(a) if a.kind == AccountKind::Login && a.shared_by.is_none() => {}
            Some(a) => bail!(
                "{}:{m} is a {} account; a switch group holds only login accounts and `default`",
                g.agent,
                a.kind
            ),
            None => bail!(
                "no {} account named {m}; add it with `hashi account add {} {m}`",
                g.agent,
                g.agent
            ),
        }
    }
    if g.auto
        && let Some(other) = others.iter().find(|o| o.agent == g.agent && o.auto)
    {
        bail!(
            "switch group {} already switches {} on its own; make one of them manual with --manual",
            other.name,
            g.agent
        );
    }
    Ok(())
}

/// The accounts a group of `agent` can hold: its login accounts of this
/// machine, as `hashi account list` orders them, then `default` (the
/// owner's own login).
///
/// # Errors
///
/// Fails on database errors.
pub fn candidates(store: &Store, agent: AgentKind) -> Result<Vec<String>> {
    let mut out: Vec<String> = store
        .list_accounts()?
        .into_iter()
        .filter(|a| a.agent == agent && a.kind == AccountKind::Login && a.shared_by.is_none())
        .map(|a| a.name)
        .collect();
    out.push(acct::DEFAULT.to_owned());
    Ok(out)
}

/// Parses a member list: `work,personal` or `work personal`.
#[must_use]
pub fn parse_members(raw: &[String]) -> Vec<String> {
    raw.iter()
        .flat_map(|s| s.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

// ── the lock ────────────────────────────────────────────────────────────────

/// The locked groups of `agent`, and every member they allow.
#[must_use]
pub fn lock_of(groups: &[Group], agent: AgentKind) -> Option<(Vec<String>, BTreeSet<String>)> {
    let locked: Vec<&Group> = groups
        .iter()
        .filter(|g| g.agent == agent && g.locked)
        .collect();
    if locked.is_empty() {
        return None;
    }
    let names = locked.iter().map(|g| g.name.clone()).collect();
    let allowed = locked
        .iter()
        .flat_map(|g| g.members.iter().cloned())
        .collect();
    Some((names, allowed))
}

/// Whether the plain `agent` command may be switched to `target` by a
/// caller without a terminal.
///
/// # Errors
///
/// A message naming the locked groups when `target` is outside them, or
/// when the groups cannot be read (a lock that cannot be read is treated as
/// locked).
pub fn guard(home: &Path, agent: AgentKind, target: &str) -> Result<(), String> {
    let groups = load(home).map_err(|e| format!("{e}; switching is locked until it is fixed"))?;
    match lock_of(&groups, agent) {
        Some((names, allowed)) if !allowed.contains(target) => Err(format!(
            "{agent} is locked to switch group {} ({}), and {target} is not in it",
            names.join(", "),
            allowed.into_iter().collect::<Vec<_>>().join(", ")
        )),
        _ => Ok(()),
    }
}

/// Whether `agent` has a locked group, so changes to its groups need a
/// terminal.
#[must_use]
pub fn agent_locked(home: &Path, agent: AgentKind) -> bool {
    load(home).map_or(true, |g| lock_of(&g, agent).is_some())
}

/// Takes an account out of every group it is in, after it was removed.
/// Returns the groups it was taken out of.
///
/// # Errors
///
/// When the groups cannot be read or saved.
pub fn forget_account(home: &Path, agent: AgentKind, name: &str) -> Result<Vec<String>> {
    let mut groups = load(home)?;
    let mut out = Vec::new();
    for g in groups
        .iter_mut()
        .filter(|g| g.agent == agent && g.has(name))
    {
        g.members.retain(|m| m != name);
        g.held.remove(name);
        out.push(g.name.clone());
    }
    if !out.is_empty() {
        save(home, &groups)?;
    }
    Ok(out)
}

// ── the rule ────────────────────────────────────────────────────────────────

/// One member as the rule sees it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    /// Account name.
    pub name: String,
    /// Whether the plain command is on it now.
    pub active: bool,
    /// Why it cannot be switched to (removed, disabled), if so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<String>,
    /// Not to be moved back to before this time, Unix ms.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held_until: Option<i64>,
    /// Its usage. Unknown for `default` while another member is switched
    /// in, whose readings it would otherwise show.
    pub summary: Summary,
}

impl Member {
    /// Whether the rule may move to it at `now`.
    #[must_use]
    pub fn ready(&self) -> bool {
        self.unavailable.is_none() && self.held_until.is_none()
    }
}

/// Reads each member of `g`: whether it is in use, can be used, is held,
/// and how much of it is used.
///
/// # Errors
///
/// Fails on database errors.
pub fn members(store: &Store, home: &Path, g: &Group, now: i64) -> Result<Vec<Member>> {
    let active = super::switch::active(home, g.agent);
    let mut out = Vec::with_capacity(g.members.len());
    for name in &g.members {
        let is_active = *name == active;
        let unavailable = if name == acct::DEFAULT {
            None
        } else {
            match store.get_account(g.agent, name)? {
                Some(a) if a.disabled => Some("disabled".to_owned()),
                Some(a) if a.kind == AccountKind::Login => None,
                Some(_) => Some("not a login account".to_owned()),
                None => Some("removed".to_owned()),
            }
        };
        let summary = if name == acct::DEFAULT && !is_active {
            // While another member is switched in, the readings kept for
            // `default` are that member's.
            Summary::unknown()
        } else {
            store.account_summary(g.agent, name, g.switch_at, now)?
        };
        out.push(Member {
            name: name.clone(),
            active: is_active,
            unavailable,
            held_until: g.held_until(name, now),
            summary,
        });
    }
    Ok(out)
}

/// What the rule says to do.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "action", rename_all = "kebab-case")]
pub enum Decision {
    /// The plain command is on an account outside the group.
    NotInUse {
        /// The account it is on.
        active: String,
    },
    /// The current member is fine.
    Stay {
        /// The member in use.
        active: String,
    },
    /// Move to another member.
    Switch {
        /// The member in use.
        from: String,
        /// The member to move to.
        to: String,
        /// Why, in words.
        why: String,
    },
    /// The current member should be left, but no other member is ready.
    Stuck {
        /// The member in use.
        active: String,
        /// Why it should be left, and why nothing else will do.
        why: String,
        /// The soonest a member frees up, Unix ms, when known.
        #[serde(skip_serializing_if = "Option::is_none")]
        until: Option<i64>,
    },
}

/// Why the member in use should be left, if it should.
fn leave_reason(m: &Member, switch_at: u8, now: i64) -> Option<String> {
    if let Some(why) = &m.unavailable {
        return Some(format!("{} is {why}", m.name));
    }
    if m.summary.state == UsageState::Limited {
        return Some(match m.summary.limited_until {
            Some(t) => format!(
                "{} is at its limit for {}",
                m.name,
                crate::util::until(t, now)
            ),
            None => format!("{} is at its limit", m.name),
        });
    }
    if m.summary.over(switch_at) {
        let used = m.summary.used().unwrap_or_default();
        let window = m
            .summary
            .binding
            .as_deref()
            .map(|b| format!(" of its {b} window"))
            .unwrap_or_default();
        return Some(format!(
            "{} has used {used:.0}%{window}, at or over {switch_at}%",
            m.name
        ));
    }
    None
}

/// Of `among`, the member `strategy` picks under `switch_at`, if one is
/// ready and under it (or of unknown usage).
fn pick(g: &Group, among: &[&Member]) -> Option<usize> {
    let candidates: Vec<Candidate> = among
        .iter()
        .map(|m| Candidate {
            available: m.ready(),
            summary: m.summary.clone(),
        })
        .collect();
    usage::choose(g.strategy, &candidates, g.switch_at)
        .filter(|i| among[*i].ready() && !among[*i].summary.over(g.switch_at))
}

/// The soonest any of `among` frees up.
fn soonest_free(among: &[&Member], now: i64) -> Option<i64> {
    among
        .iter()
        .filter(|m| m.unavailable.is_none())
        .filter_map(|m| {
            m.held_until
                .or(m.summary.limited_until)
                .or(m.summary.next_reset)
        })
        .filter(|t| *t > now)
        .min()
}

/// Applies the rule to `g` given its [`members`] at `now`.
#[must_use]
pub fn decide(g: &Group, members: &[Member], now: i64) -> Decision {
    let Some(current) = members.iter().find(|m| m.active) else {
        return Decision::NotInUse {
            active: String::new(),
        };
    };
    let Some(why) = leave_reason(current, g.switch_at, now) else {
        return Decision::Stay {
            active: current.name.clone(),
        };
    };
    let others: Vec<&Member> = members.iter().filter(|m| !m.active).collect();
    match pick(g, &others) {
        Some(i) => Decision::Switch {
            from: current.name.clone(),
            to: others[i].name.clone(),
            why,
        },
        None => Decision::Stuck {
            active: current.name.clone(),
            why: format!("{why}, and no other account in the group is ready"),
            until: soonest_free(&others, now),
        },
    }
}

/// The best member to start on: the one `strategy` picks among all ready
/// members, the one in use when it is fine.
fn best_start(g: &Group, members: &[Member], now: i64) -> Option<String> {
    if let Some(cur) = members.iter().find(|m| m.active)
        && leave_reason(cur, g.switch_at, now).is_none()
    {
        return Some(cur.name.clone());
    }
    let all: Vec<&Member> = members.iter().collect();
    pick(g, &all).map(|i| all[i].name.clone())
}

/// When a member left at `now` frees up: the latest reset of its windows
/// at or over the threshold, or its limit, or [`HOLD_MS`] from now.
fn free_at(store: &Store, g: &Group, name: &str, now: i64) -> i64 {
    let windows = store.usage_windows(g.agent, name).unwrap_or_default();
    let over = windows
        .iter()
        .filter(|w| w.used_at(now).is_some_and(|u| u >= f64::from(g.switch_at)))
        .filter_map(|w| w.resets_at)
        .filter(|t| *t > now)
        .max();
    let limited = store
        .get_account(g.agent, name)
        .ok()
        .flatten()
        .and_then(|a| a.limited_until)
        .filter(|t| *t > now);
    over.into_iter()
        .chain(limited)
        .max()
        .unwrap_or(now + HOLD_MS)
}

// ── acting on it ────────────────────────────────────────────────────────────

/// What one run of the rule, or one asked-for switch, did.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// The group.
    pub group: String,
    /// Its agent.
    pub agent: AgentKind,
    /// The decision.
    pub decision: Decision,
    /// Whether the plain command was switched.
    pub switched: bool,
    /// What went wrong, if the switch failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Report {
    /// One line for people.
    #[must_use]
    pub fn line(&self, now: i64) -> String {
        let (g, a) = (&self.group, self.agent);
        if let Some(e) = &self.error {
            return format!("{g}: could not switch {a}: {e}");
        }
        match &self.decision {
            Decision::NotInUse { active } => format!(
                "{g}: plain {a} is on {active}, which is not in this group; start it with \
                 `hashi group switch {g}`"
            ),
            Decision::Stay { active } => format!("{g}: plain {a} stays on {active}"),
            Decision::Switch { from, to, why } if self.switched => {
                format!("{g}: switched plain {a} from {from} to {to}: {why}")
            }
            Decision::Switch { from, to, why } => {
                format!("{g}: would switch plain {a} from {from} to {to}: {why}")
            }
            Decision::Stuck { why, until, .. } => match until {
                Some(t) => format!(
                    "{g}: {why}; the next frees up in {}",
                    crate::util::until(*t, now)
                ),
                None => format!("{g}: {why}"),
            },
        }
    }
}

/// Makes the switch `m` describes for `g`, holds the member it leaves
/// until `hold` when set, and records the switch.
fn apply(store: &Store, home: &Path, g: &Group, m: LastSwitch, hold: Option<i64>) -> Result<()> {
    let actor = format!("{}:group:{}", m.by, g.name);
    let outcome = super::ops::switch(store, home, g.agent, &m.to, &actor)?;
    update(home, &g.name, |g| {
        g.held.retain(|_, t| *t > m.at);
        g.held.remove(&m.to);
        if let Some(t) = hold {
            g.held.insert(m.from.clone(), t);
        }
        if !outcome.unchanged {
            g.last = Some(m);
        }
    })?;
    Ok(())
}

/// A switch from `from` to `to` now.
fn moving(from: &str, to: &str, why: &str, by: &str) -> LastSwitch {
    LastSwitch {
        at: crate::util::now_ms(),
        from: from.to_owned(),
        to: to.to_owned(),
        why: why.to_owned(),
        by: by.to_owned(),
    }
}

/// Runs the rule once for the group named `name` and switches when it
/// says so. `by` is who asked (`auto`, `cli`, `agent`). With `dry_run`,
/// nothing changes.
///
/// A member that cannot be switched to (not signed in, say) is skipped and
/// the next one tried.
///
/// # Errors
///
/// When the group does not exist, or the groups or database cannot be read.
/// A failed switch is in the report instead.
pub fn check(store: &Store, home: &Path, name: &str, by: &str, dry_run: bool) -> Result<Report> {
    let mut g = get(home, name)?;
    let now = crate::util::now_ms();
    let mut tried_error = None;
    for _ in 0..g.members.len().max(1) {
        let members = members(store, home, &g, now)?;
        let mut decision = decide(&g, &members, now);
        if let Decision::NotInUse { active } = &mut decision {
            *active = super::switch::active(home, g.agent);
        }
        let Decision::Switch { from, to, why } = decision.clone() else {
            return Ok(Report {
                group: g.name.clone(),
                agent: g.agent,
                decision,
                switched: false,
                error: tried_error,
            });
        };
        if dry_run {
            return Ok(Report {
                group: g.name.clone(),
                agent: g.agent,
                decision,
                switched: false,
                error: None,
            });
        }
        if by == "auto"
            && let Some(last) = g.last.as_ref().filter(|l| l.by == "auto")
            && now.saturating_sub(last.at) < MIN_GAP_MS
        {
            return Ok(Report {
                group: g.name.clone(),
                agent: g.agent,
                decision: Decision::Stuck {
                    active: from,
                    why: format!("{why}; the group switched less than a minute ago"),
                    until: Some(last.at + MIN_GAP_MS),
                },
                switched: false,
                error: None,
            });
        }
        let hold = Some(free_at(store, &g, &from, now));
        match apply(store, home, &g, moving(&from, &to, &why, by), hold) {
            Ok(()) => {
                return Ok(Report {
                    group: g.name.clone(),
                    agent: g.agent,
                    decision,
                    switched: true,
                    error: None,
                });
            }
            Err(e) => {
                // Skip that member for the rest of this check.
                tried_error = Some(format!("{to}: {e}"));
                g.held.insert(to.clone(), now + 1);
            }
        }
    }
    Ok(Report {
        group: g.name.clone(),
        agent: g.agent,
        decision: Decision::Stuck {
            active: super::switch::active(home, g.agent),
            why: "no account in the group could be switched to".to_owned(),
            until: None,
        },
        switched: false,
        error: tried_error,
    })
}

/// Runs the rule for every group with `auto` on.
///
/// # Errors
///
/// When the groups cannot be read.
pub fn check_auto(store: &Store, home: &Path, by: &str) -> Result<Vec<Report>> {
    let mut out = Vec::new();
    for g in load(home)?.into_iter().filter(|g| g.auto) {
        match check(store, home, &g.name, by, false) {
            Ok(r) => out.push(r),
            Err(e) => out.push(Report {
                group: g.name.clone(),
                agent: g.agent,
                decision: Decision::Stay {
                    active: super::switch::active(home, g.agent),
                },
                switched: false,
                error: Some(e.to_string()),
            }),
        }
    }
    Ok(out)
}

/// How often the server applies the rule to automatic groups.
pub const AUTO_TICK: std::time::Duration = std::time::Duration::from_secs(30);

/// The server's loop: applies the rule to every automatic group each
/// [`AUTO_TICK`], on the usage the poller keeps current, until `cancel`
/// fires. Each switch goes to the dashboard log; a group that is stuck or
/// failing is said once, until it changes.
pub async fn run_auto(
    store: std::sync::Arc<Store>,
    home: PathBuf,
    bus: crate::events::Bus,
    cancel: tokio_util::sync::CancellationToken,
) {
    let mut said: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    loop {
        tokio::select! {
            () = cancel.cancelled() => return,
            () = tokio::time::sleep(AUTO_TICK) => {}
        }
        let (s, h) = (std::sync::Arc::clone(&store), home.clone());
        let reports = match tokio::task::spawn_blocking(move || check_auto(&s, &h, "auto")).await {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => {
                let msg = format!("switch groups: {e}");
                if said.get("") != Some(&msg) {
                    tracing::warn!("{msg}");
                    bus.log(msg.clone());
                    said.insert(String::new(), msg);
                }
                continue;
            }
            Err(_) => continue,
        };
        said.remove("");
        let now = crate::util::now_ms();
        for r in reports {
            let line = r.line(now);
            if r.switched {
                tracing::info!(group = %r.group, "{line}");
                bus.log(line);
                said.remove(&r.group);
                continue;
            }
            let key = match (&r.decision, &r.error) {
                (_, Some(e)) => format!("error {e}"),
                (Decision::Stuck { active, .. }, None) => format!("stuck {active}"),
                (Decision::NotInUse { active }, None) => format!("idle {active}"),
                (Decision::Stay { .. } | Decision::Switch { .. }, None) => {
                    said.remove(&r.group);
                    continue;
                }
            };
            if said.get(&r.group) != Some(&key) {
                if key.starts_with("idle") {
                    tracing::info!(group = %r.group, "{line}");
                } else {
                    tracing::warn!(group = %r.group, "{line}");
                    bus.log(line);
                }
                said.insert(r.group.clone(), key);
            }
        }
    }
}

/// Switches the plain command of the group named `name` to `member`, or
/// without one to the best member to start on (the one in use when it is
/// fine). `member` must be in the group.
///
/// # Errors
///
/// When the group does not exist, `member` is not in it, no member is
/// ready, or the switch fails.
pub fn switch_to(
    store: &Store,
    home: &Path,
    name: &str,
    member: Option<&str>,
    by: &str,
) -> Result<Report> {
    let g = get(home, name)?;
    let now = crate::util::now_ms();
    let members = members(store, home, &g, now)?;
    let from = super::switch::active(home, g.agent);
    let to = match member {
        Some(m) if !g.has(m) => bail!(
            "{m} is not in switch group {} ({}); it switches only between those",
            g.name,
            g.members.join(", ")
        ),
        Some(m) => {
            if let Some(why) = members
                .iter()
                .find(|x| x.name == m)
                .and_then(|x| x.unavailable.clone())
            {
                bail!("{}:{m} is {why}", g.agent);
            }
            m.to_owned()
        }
        None => best_start(&g, &members, now).ok_or_else(|| {
            anyhow::anyhow!(
                "no account in switch group {} is ready: each is limited, held, disabled or \
                 at or over {}%",
                g.name,
                g.switch_at
            )
        })?,
    };
    let why = if member.is_some() {
        "asked for".to_owned()
    } else {
        "the best account in the group".to_owned()
    };
    apply(store, home, &g, moving(&from, &to, &why, by), None)?;
    let decision = if from == to {
        Decision::Stay { active: to }
    } else {
        Decision::Switch { from, to, why }
    };
    let switched = matches!(decision, Decision::Switch { .. });
    Ok(Report {
        group: g.name,
        agent: g.agent,
        decision,
        switched,
        error: None,
    })
}

/// Moves the plain command of the group named `name` to the best other
/// member now, whatever the threshold says: for an agent or person who just
/// hit a limit. With `limited`, or when the member left is over the
/// threshold, it is held until its window resets (an hour when unknown).
///
/// # Errors
///
/// When the group does not exist, the plain command is not on one of its
/// members, no other member is ready, or the switch fails.
pub fn next(store: &Store, home: &Path, name: &str, limited: bool, by: &str) -> Result<Report> {
    let g = get(home, name)?;
    let now = crate::util::now_ms();
    let members = members(store, home, &g, now)?;
    let Some(current) = members.iter().find(|m| m.active) else {
        bail!(
            "plain {} is on {}, which is not in switch group {}; start it with \
             `hashi group switch {}`",
            g.agent,
            super::switch::active(home, g.agent),
            g.name,
            g.name
        );
    };
    let others: Vec<&Member> = members.iter().filter(|m| !m.active).collect();
    let candidates: Vec<Candidate> = others
        .iter()
        .map(|m| Candidate {
            available: m.ready(),
            summary: m.summary.clone(),
        })
        .collect();
    // Over the threshold is allowed here: they asked to move on.
    let Some(i) =
        usage::choose(g.strategy, &candidates, g.switch_at).filter(|i| others[*i].ready())
    else {
        let until = soonest_free(&others, now)
            .map(|t| format!("; the next frees up in {}", crate::util::until(t, now)))
            .unwrap_or_default();
        bail!(
            "no other account in switch group {} is ready{until}",
            g.name
        );
    };
    let to = others[i].name.clone();
    let from = current.name.clone();
    let why = if limited {
        format!("{from} hit its limit")
    } else {
        format!("moved on from {from}")
    };
    let hold = (limited || leave_reason(current, g.switch_at, now).is_some())
        .then(|| free_at(store, &g, &from, now));
    apply(store, home, &g, moving(&from, &to, &why, by), hold)?;
    Ok(Report {
        group: g.name,
        agent: g.agent,
        decision: Decision::Switch { from, to, why },
        switched: true,
        error: None,
    })
}

/// A group with its members, for `hashi group show`, `--json` and the MCP
/// server.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// The group.
    #[serde(flatten)]
    pub group: Group,
    /// Each member.
    #[serde(rename = "accounts")]
    pub member_status: Vec<Member>,
    /// What the rule would do now.
    pub now: Decision,
}

/// The status of the group named `name`.
///
/// # Errors
///
/// When the group does not exist, or the groups or database cannot be read.
pub fn status(store: &Store, home: &Path, name: &str) -> Result<Status> {
    let g = get(home, name)?;
    let now_ms = crate::util::now_ms();
    let member_status = members(store, home, &g, now_ms)?;
    let mut now = decide(&g, &member_status, now_ms);
    if let Decision::NotInUse { active } = &mut now {
        *active = super::switch::active(home, g.agent);
    }
    Ok(Status {
        group: g,
        member_status,
        now,
    })
}

/// One line per member for people: `* work  62% left` and the like.
#[must_use]
pub fn member_lines(s: &Status, now: i64) -> Vec<String> {
    let width = s
        .member_status
        .iter()
        .map(|m| m.name.len())
        .max()
        .unwrap_or(0);
    s.member_status
        .iter()
        .map(|m| {
            let mark = if m.active { "*" } else { " " };
            let usage = match (m.summary.state, m.summary.headroom_pct()) {
                (UsageState::Limited, _) => match m.summary.limited_until {
                    Some(t) => format!("limited for {}", crate::util::until(t, now)),
                    None => "limited".to_owned(),
                },
                (_, Some(h)) => format!("{h}% left"),
                (_, None) if m.name == acct::DEFAULT && !m.active => {
                    "unknown while switched away".to_owned()
                }
                (_, None) => "usage unknown".to_owned(),
            };
            let mut notes = Vec::new();
            if let Some(why) = &m.unavailable {
                notes.push(why.clone());
            }
            if let Some(t) = m.held_until {
                notes.push(format!("held for {}", crate::util::until(t, now)));
            }
            let notes = if notes.is_empty() {
                String::new()
            } else {
                format!("  ({})", notes.join(", "))
            };
            format!("{mark} {:width$}  {usage}{notes}", m.name)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::{Source, Window};

    fn group(members: &[&str]) -> Group {
        Group::new(
            "pair",
            AgentKind::Claude,
            members.iter().map(|m| (*m).to_owned()).collect(),
        )
    }

    fn member(name: &str, active: bool, used: Option<f64>) -> Member {
        let now = 1_000_000;
        let summary = match used {
            Some(u) => usage::summarize(
                &[Window::new(
                    "five_hour",
                    "5 hours",
                    u,
                    Some(now + 3_600_000),
                    Some(300),
                    Source::Poll,
                )],
                None,
                90,
                now,
            ),
            None => Summary::unknown(),
        };
        Member {
            name: name.to_owned(),
            active,
            unavailable: None,
            held_until: None,
            summary,
        }
    }

    const NOW: i64 = 1_000_000;

    #[test]
    fn stays_while_the_current_member_is_under_the_threshold() {
        let g = group(&["work", "personal"]);
        let m = [
            member("work", true, Some(50.0)),
            member("personal", false, Some(10.0)),
        ];
        assert_eq!(
            decide(&g, &m, NOW),
            Decision::Stay {
                active: "work".into()
            }
        );
    }

    #[test]
    fn switches_once_the_current_member_crosses_the_threshold() {
        let g = group(&["work", "personal"]);
        let m = [
            member("work", true, Some(92.0)),
            member("personal", false, Some(10.0)),
        ];
        match decide(&g, &m, NOW) {
            Decision::Switch { from, to, why } => {
                assert_eq!((from.as_str(), to.as_str()), ("work", "personal"));
                assert!(why.contains("92%"), "{why}");
                assert!(why.contains("5 hours"), "{why}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_lower_threshold_switches_sooner() {
        let mut g = group(&["work", "personal"]);
        g.switch_at = 70;
        let m = [
            member("work", true, Some(75.0)),
            member("personal", false, None),
        ];
        assert!(matches!(decide(&g, &m, NOW), Decision::Switch { .. }));
    }

    #[test]
    fn stuck_when_every_other_member_is_over_or_held() {
        let g = group(&["work", "personal", "spare"]);
        let mut held = member("spare", false, Some(5.0));
        held.held_until = Some(NOW + 60_000);
        let m = [
            member("work", true, Some(95.0)),
            member("personal", false, Some(91.0)),
            held,
        ];
        match decide(&g, &m, NOW) {
            Decision::Stuck { until, why, .. } => {
                assert_eq!(until, Some(NOW + 60_000));
                assert!(why.contains("no other account"), "{why}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn not_in_use_when_the_plain_command_is_elsewhere() {
        let g = group(&["work", "personal"]);
        let m = [
            member("work", false, Some(95.0)),
            member("personal", false, Some(10.0)),
        ];
        assert!(matches!(decide(&g, &m, NOW), Decision::NotInUse { .. }));
    }

    #[test]
    fn most_left_picks_the_emptiest_member() {
        let mut g = group(&["work", "a", "b"]);
        g.strategy = Strategy::MostLeft;
        let m = [
            member("work", true, Some(99.0)),
            member("a", false, Some(60.0)),
            member("b", false, Some(20.0)),
        ];
        assert!(matches!(
            decide(&g, &m, NOW),
            Decision::Switch { ref to, .. } if to == "b"
        ));
    }

    #[test]
    fn a_disabled_current_member_is_left() {
        let g = group(&["work", "personal"]);
        let mut cur = member("work", true, Some(10.0));
        cur.unavailable = Some("disabled".into());
        let m = [cur, member("personal", false, Some(10.0))];
        assert!(matches!(decide(&g, &m, NOW), Decision::Switch { .. }));
    }

    #[test]
    fn the_lock_allows_only_members_of_locked_groups() {
        let mut a = group(&["work", "default"]);
        a.locked = true;
        let b = Group::new("codex-pair", AgentKind::Codex, vec!["x".into(), "y".into()]);
        let groups = [a, b];
        let (names, allowed) = lock_of(&groups, AgentKind::Claude).unwrap();
        assert_eq!(names, ["pair"]);
        assert!(allowed.contains("work") && allowed.contains("default"));
        assert!(!allowed.contains("other"));
        assert!(lock_of(&groups, AgentKind::Codex).is_none());
    }

    #[test]
    fn guard_refuses_a_non_member_and_saves_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut g = group(&["work", "default"]);
        g.locked = true;
        g.held.insert("work".into(), 5);
        save(dir.path(), std::slice::from_ref(&g)).unwrap();
        assert_eq!(load(dir.path()).unwrap(), vec![g]);
        assert!(guard(dir.path(), AgentKind::Claude, "work").is_ok());
        let err = guard(dir.path(), AgentKind::Claude, "other").unwrap_err();
        assert!(err.contains("locked to switch group pair"), "{err}");
        assert!(guard(dir.path(), AgentKind::Codex, "anything").is_ok());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(path(dir.path()))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn an_unreadable_groups_file_locks() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(acct::root(dir.path())).unwrap();
        std::fs::write(path(dir.path()), "{ not json").unwrap();
        assert!(guard(dir.path(), AgentKind::Claude, "x").is_err());
        assert!(agent_locked(dir.path(), AgentKind::Claude));
    }

    #[test]
    fn validate_checks_members_and_one_auto_group_per_agent() {
        let store = Store::open_in_memory().unwrap();
        store
            .add_account(AgentKind::Claude, "work", AccountKind::Login)
            .unwrap();
        store
            .add_account(AgentKind::Claude, "key", AccountKind::ApiKey)
            .unwrap();
        let ok = group(&["work", "default"]);
        validate(&store, &[], &ok).unwrap();
        let err = validate(&store, &[], &group(&["work"])).unwrap_err();
        assert!(err.to_string().contains("at least 2"), "{err}");
        let err = validate(&store, &[], &group(&["work", "work"])).unwrap_err();
        assert!(err.to_string().contains("twice"), "{err}");
        let err = validate(&store, &[], &group(&["work", "nope"])).unwrap_err();
        assert!(
            err.to_string().contains("no claude account named nope"),
            "{err}"
        );
        let err = validate(&store, &[], &group(&["work", "key"])).unwrap_err();
        assert!(err.to_string().contains("only login accounts"), "{err}");
        let mut other = ok.clone();
        other.name = "second".into();
        let err = validate(&store, std::slice::from_ref(&ok), &other).unwrap_err();
        // Renaming a group is checked against the others only.
        validate(&store, &[], &other).unwrap();
        assert!(err.to_string().contains("--manual"), "{err}");
        other.auto = false;
        validate(&store, &[ok], &other).unwrap();
        let mut bad = group(&["work", "default"]);
        bad.switch_at = 30;
        assert!(validate(&store, &[], &bad).is_err());
        let mut cursor = group(&["a", "b"]);
        cursor.agent = AgentKind::Cursor;
        assert!(validate(&store, &[], &cursor).is_err());
    }

    #[test]
    fn parses_members_with_commas_or_spaces() {
        assert_eq!(
            parse_members(&["work,personal".into(), " default ".into()]),
            ["work", "personal", "default"]
        );
    }
}
