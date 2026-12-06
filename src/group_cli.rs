//! `hashi group`: switch groups from the command line (see
//! [`hashi::accounts::group`]).

use std::io::IsTerminal;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, bail};
use clap::Subcommand;
use hashi::accounts::group::{self, Group, Report};
use hashi::accounts::{self as acct};
use hashi::agent::AgentKind;
use hashi::diagnostics::terminal_safe;
use hashi::store::Store;
use hashi::usage::Strategy;
use hashi::util::now_ms;

use crate::admin_cli::{BinArgs, confirm};

fn parse_strategy(s: &str) -> Result<Strategy, String> {
    s.parse()
}

/// `hashi group ...`
#[derive(Debug, Subcommand)]
pub enum GroupCommand {
    /// Make a switch group: two or more logins of one agent that the plain
    /// command moves between when the one in use reaches --at percent.
    Add {
        /// Name, 1 to 32 characters from a-z, 0-9 and -.
        name: String,
        /// The agent whose plain command it switches (claude, codex, ...).
        agent: AgentKind,
        /// Its login accounts in order of preference, `default` for your
        /// own login. Two or more, separated by spaces or commas.
        #[arg(required = true, num_args = 1..)]
        members: Vec<String>,
        /// Percent used (50 to 99) at which plain commands move to the next
        /// account.
        #[arg(long, value_name = "PCT", default_value_t = hashi::usage::DEFAULT_ROTATE_AT,
              value_parser = clap::value_parser!(u8).range(50..=99))]
        at: u8,
        /// How the next account is chosen: in-order, most-left or
        /// soonest-reset.
        #[arg(long, default_value = "in-order", value_parser = parse_strategy)]
        strategy: Strategy,
        /// Switch only when asked (`hashi group next`, `check <group>` or
        /// the MCP server), never on its own.
        #[arg(long)]
        manual: bool,
        /// Keep callers without a terminal, such as AI agents, off the
        /// agent's other accounts.
        #[arg(long)]
        lock: bool,
    },
    /// List switch groups, the account each is on and what is left.
    List {
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Show one switch group: each account's usage and what it would do now.
    Show {
        /// The group.
        name: String,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Change a switch group: its name, agent, accounts, threshold,
    /// strategy or mode.
    Update {
        /// The group.
        name: String,
        /// A new name.
        #[arg(long, value_name = "NAME")]
        rename: Option<String>,
        /// Move the group to another agent; give its accounts with --members.
        #[arg(long, requires = "members")]
        agent: Option<AgentKind>,
        /// The new account list, in order, separated by commas.
        #[arg(long, value_delimiter = ',', num_args = 1..)]
        members: Option<Vec<String>>,
        /// Percent used (50 to 99) at which plain commands move on.
        #[arg(long, value_name = "PCT", value_parser = clap::value_parser!(u8).range(50..=99))]
        at: Option<u8>,
        /// in-order, most-left or soonest-reset.
        #[arg(long, value_parser = parse_strategy)]
        strategy: Option<Strategy>,
        /// Switch on its own again.
        #[arg(long, conflicts_with = "manual")]
        auto: bool,
        /// Switch only when asked.
        #[arg(long)]
        manual: bool,
    },
    /// Delete a switch group. The plain command stays on its account.
    Remove {
        /// The group.
        name: String,
        /// Do not ask first.
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Switch the plain command to an account of the group, or without one
    /// to its best account. Accounts outside the group are refused.
    Switch {
        /// The group.
        name: String,
        /// One of its accounts.
        member: Option<String>,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Move the plain command to the group's best other account now, for
    /// when the one in use just hit its limit.
    Next {
        /// The group.
        name: String,
        /// The account in use hit its limit: do not move back to it before
        /// it resets.
        #[arg(long)]
        limited: bool,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Apply the threshold once: switch if the account in use is at it.
    /// Without a group, every automatic group.
    Check {
        /// One group, automatic or not.
        name: Option<String>,
        /// Read Claude Code and Codex usage first.
        #[arg(long)]
        refresh: bool,
        /// Say what would happen without switching.
        #[arg(long)]
        dry_run: bool,
        /// Print JSON.
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        bins: BinArgs,
    },
    /// Read usage and apply the threshold every few minutes until stopped,
    /// for when the server is not running.
    Watch {
        /// One group, automatic or not. Default: every automatic group.
        name: Option<String>,
        /// Seconds between reads (60 or more).
        #[arg(long, value_name = "SECS", default_value_t = 300,
              value_parser = clap::value_parser!(u64).range(60..))]
        every: u64,
        #[command(flatten)]
        bins: BinArgs,
    },
    /// Lock a group: callers without a terminal (AI agents, scripts) can
    /// switch the agent only between its accounts and cannot change the
    /// agent's groups.
    Lock {
        /// The group.
        name: String,
    },
    /// Unlock a group. Needs a terminal.
    Unlock {
        /// The group.
        name: String,
        /// Do not ask first (still only on a terminal).
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Run a stdio MCP server that lets an AI agent see and switch this one
    /// group, and nothing else.
    Mcp {
        /// The group.
        name: String,
        #[command(flatten)]
        bins: BinArgs,
    },
}

pub const GROUP_EXAMPLES: &str = "Examples:
  hashi group add pair claude work personal --at 90
  hashi group add pair claude work default --lock
  hashi group list
  hashi group switch pair              # start on the best account of the group
  hashi group next pair --limited      # just hit a limit: move on now
  hashi group check --refresh          # apply the threshold once (cron, hooks)
  hashi group watch                    # keep applying it without the server
  claude mcp add hashi-switch -- hashi group mcp pair

The server applies the threshold on its own every 30 seconds while it runs.
Sessions already running keep their login until they restart.";

fn interactive() -> bool {
    std::io::stdin().is_terminal()
}

/// Refuses a change to `agent`'s groups from a caller without a terminal
/// while the agent has a locked group.
fn needs_terminal(home: &Path, agent: AgentKind, what: &str) -> Result<()> {
    if group::agent_locked(home, agent) && !interactive() {
        bail!(
            "{agent} has a locked switch group, so {what} needs a terminal; run it yourself \
             from one"
        );
    }
    Ok(())
}

fn print_json(value: &impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

fn print_report(r: &Report, json: bool) -> Result<()> {
    if json {
        return print_json(r);
    }
    println!("{}", terminal_safe(&r.line(now_ms())));
    if r.switched {
        println!(
            "New {} sessions sign in as the new account; running ones keep theirs until they \
             restart.",
            r.agent
        );
    }
    Ok(())
}

fn print_status(s: &group::Status) {
    let now = now_ms();
    let g = &s.group;
    let mut flags = vec![
        format!("switches at {}%", g.switch_at),
        g.strategy.to_string(),
        if g.auto { "automatic" } else { "manual" }.to_owned(),
    ];
    if g.locked {
        flags.push("locked".to_owned());
    }
    println!("{}  {}  ({})", g.name, g.agent, flags.join(", "));
    for line in group::member_lines(s, now) {
        println!("  {}", terminal_safe(&line));
    }
    let r = Report {
        group: g.name.clone(),
        agent: g.agent,
        decision: s.now.clone(),
        switched: false,
        error: None,
    };
    println!("  now: {}", terminal_safe(&r.line(now)));
    if let Some(last) = &g.last {
        println!(
            "  last switch: {} ago, {} to {} by {}: {}",
            hashi::util::human_age(last.at),
            last.from,
            last.to,
            last.by,
            terminal_safe(&last.why)
        );
    }
}

/// Reads the usage of `g`'s members now, read only, for Claude Code and
/// Codex. `default` is read only while it is the one in use: otherwise
/// the plain command's login is someone else's.
fn refresh(home: &Path, bins: &BinArgs, g: &Group) {
    if !hashi::usage::poller::supports(g.agent) {
        return;
    }
    let Ok(store) = hashi::server::open_store(home) else {
        return;
    };
    let codex = bins.bin(AgentKind::Codex);
    let installed: Vec<AgentKind> =
        if g.agent == AgentKind::Codex && !hashi::agent::is_executable(&codex) {
            Vec::new()
        } else {
            vec![g.agent]
        };
    let hub = Arc::new(hashi::usage::Hub::default());
    let poller = hashi::usage::Poller::new(
        Arc::new(store),
        hashi::events::Bus::default(),
        &hub,
        home.to_path_buf(),
        hashi::usage::UsageSettings::default(),
        Some(codex),
        &installed,
    );
    let active = acct::switch::active(home, g.agent);
    let names: Vec<String> = g
        .members
        .iter()
        .filter(|m| *m != acct::DEFAULT || active == acct::DEFAULT)
        .cloned()
        .collect();
    tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(async {
            for name in &names {
                let _ = poller.poll(g.agent, name).await;
            }
        });
    });
}

/// The groups `check` and `watch` act on: the named one, or every
/// automatic one.
fn targets(home: &Path, name: Option<&str>) -> Result<Vec<Group>> {
    match name {
        Some(n) => Ok(vec![group::get(home, n)?]),
        None => Ok(group::load(home)?.into_iter().filter(|g| g.auto).collect()),
    }
}

fn check_once(
    store: &Store,
    home: &Path,
    name: Option<&str>,
    refresh_first: bool,
    dry_run: bool,
    bins: &BinArgs,
) -> Result<Vec<Report>> {
    let groups = targets(home, name)?;
    let mut out = Vec::with_capacity(groups.len());
    for g in &groups {
        if refresh_first {
            refresh(home, bins, g);
        }
        // The CLI is "auto" only for the groups it was not named: a named
        // check switches whenever the rule says so.
        let by = if name.is_some() { "cli" } else { "auto" };
        out.push(group::check(store, home, &g.name, by, dry_run)?);
    }
    Ok(out)
}

/// Runs a `hashi group` command.
///
/// # Errors
///
/// Fails on invalid input, a refused or failed switch, or file and
/// database errors.
pub async fn run(store: &Store, home: &Path, cmd: GroupCommand) -> Result<()> {
    match cmd {
        GroupCommand::Add {
            name,
            agent,
            members,
            at,
            strategy,
            manual,
            lock,
        } => {
            needs_terminal(home, agent, "adding a group")?;
            let mut groups = group::load(home)?;
            if groups.iter().any(|g| g.name == name) {
                bail!("a switch group named {name} already exists");
            }
            let mut g = Group::new(&name, agent, group::parse_members(&members));
            g.switch_at = at;
            g.strategy = strategy;
            g.auto = !manual;
            g.locked = lock;
            group::validate(store, &groups, &g)?;
            groups.push(g.clone());
            group::save(home, &groups)?;
            store.audit(
                "cli",
                "group.add",
                &name,
                &format!("{agent}: {}", g.members.join(",")),
            )?;
            println!(
                "added switch group {name}: plain {agent} moves between {} at {at}% used ({}{})",
                g.members.join(", "),
                if g.auto {
                    "automatically"
                } else {
                    "when asked"
                },
                if g.locked { ", locked" } else { "" }
            );
            let active = acct::switch::active(home, agent);
            if g.has(&active) {
                println!("plain {agent} is on {active}, which is in the group");
            } else {
                println!(
                    "plain {agent} is on {active}, outside the group; start with: hashi group switch {name}"
                );
            }
            if g.auto {
                println!("It switches on its own while `hashi` runs, or with `hashi group watch`.");
            }
        }
        GroupCommand::List { json } => {
            let groups = group::load(home)?;
            let mut all = Vec::with_capacity(groups.len());
            for g in &groups {
                all.push(group::status(store, home, &g.name)?);
            }
            if json {
                return print_json(&serde_json::json!({ "groups": all }));
            }
            if all.is_empty() {
                println!(
                    "No switch groups yet. Make one with: hashi group add <name> <agent> <account> <account>"
                );
                return Ok(());
            }
            for (i, s) in all.iter().enumerate() {
                if i > 0 {
                    println!();
                }
                print_status(s);
            }
        }
        GroupCommand::Show { name, json } => {
            let s = group::status(store, home, &name)?;
            if json {
                return print_json(&s);
            }
            print_status(&s);
        }
        GroupCommand::Update {
            name,
            rename,
            agent,
            members,
            at,
            strategy,
            auto,
            manual,
        } => {
            let mut groups = group::load(home)?;
            let Some(i) = groups.iter().position(|g| g.name == name) else {
                bail!("no switch group named {}", terminal_safe(&name));
            };
            needs_terminal(home, groups[i].agent, "changing a group")?;
            let mut g = groups[i].clone();
            if let Some(new) = rename {
                if groups.iter().any(|x| x.name == new && x.name != name) {
                    bail!(
                        "a switch group named {} already exists",
                        terminal_safe(&new)
                    );
                }
                g.name = new;
            }
            if let Some(a) = agent.filter(|a| *a != g.agent) {
                needs_terminal(home, a, "moving a group to it")?;
                g.agent = a;
                g.held.clear();
                g.last = None;
            }
            if let Some(m) = members {
                g.members = group::parse_members(&m);
                let keep = g.members.clone();
                g.held.retain(|k, _| keep.contains(k));
            }
            if let Some(at) = at {
                g.switch_at = at;
            }
            if let Some(s) = strategy {
                g.strategy = s;
            }
            if auto {
                g.auto = true;
            }
            if manual {
                g.auto = false;
            }
            let others: Vec<Group> = groups.iter().filter(|x| x.name != name).cloned().collect();
            group::validate(store, &others, &g)?;
            groups[i] = g.clone();
            group::save(home, &groups)?;
            let detail = if g.name == name {
                format!("{}: {}", g.agent, g.members.join(","))
            } else {
                format!(
                    "renamed to {}; {}: {}",
                    g.name,
                    g.agent,
                    g.members.join(",")
                )
            };
            store.audit("cli", "group.update", &name, &detail)?;
            print_status(&group::status(store, home, &g.name)?);
        }
        GroupCommand::Remove { name, yes } => {
            let g = group::get(home, &name)?;
            needs_terminal(home, g.agent, "removing a group")?;
            if !yes {
                if !interactive() {
                    bail!("pass --yes to remove switch group {name} without being asked");
                }
                if !confirm(&format!(
                    "Remove switch group {name}? Plain {} stays on {}.",
                    g.agent,
                    acct::switch::active(home, g.agent)
                )) {
                    println!("not removed");
                    return Ok(());
                }
            }
            let mut groups = group::load(home)?;
            groups.retain(|x| x.name != name);
            group::save(home, &groups)?;
            store.audit("cli", "group.remove", &name, "")?;
            println!("removed switch group {name}");
        }
        GroupCommand::Switch { name, member, json } => {
            let r = group::switch_to(store, home, &name, member.as_deref(), "cli")?;
            print_report(&r, json)?;
        }
        GroupCommand::Next {
            name,
            limited,
            json,
        } => {
            let r = group::next(store, home, &name, limited, "cli")?;
            print_report(&r, json)?;
        }
        GroupCommand::Check {
            name,
            refresh,
            dry_run,
            json,
            bins,
        } => {
            let reports = check_once(store, home, name.as_deref(), refresh, dry_run, &bins)?;
            if json {
                return print_json(&serde_json::json!({ "groups": reports }));
            }
            if reports.is_empty() {
                println!(
                    "No automatic switch groups. Name one to check it: hashi group check <group>"
                );
            }
            for r in &reports {
                print_report(r, false)?;
            }
        }
        GroupCommand::Watch { name, every, bins } => {
            if targets(home, name.as_deref())?.is_empty() {
                bail!("no automatic switch groups to watch; name one, or add one without --manual");
            }
            eprintln!(
                "Watching {} every {every}s; press Ctrl-C to stop.",
                name.as_deref().unwrap_or("every automatic switch group")
            );
            let mut last: std::collections::HashMap<String, String> =
                std::collections::HashMap::new();
            loop {
                match check_once(store, home, name.as_deref(), true, false, &bins) {
                    Ok(reports) => {
                        for r in reports {
                            let line = r.line(now_ms());
                            // Say each state once, and every switch.
                            let kind = serde_json::to_string(&r.decision).unwrap_or_default();
                            if r.switched || last.get(&r.group) != Some(&kind) {
                                println!(
                                    "{}  {}",
                                    hashi::util::rfc3339(now_ms()).unwrap_or_default(),
                                    terminal_safe(&line)
                                );
                            }
                            last.insert(r.group, kind);
                        }
                    }
                    Err(e) => eprintln!("warning: {e}"),
                }
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => return Ok(()),
                    () = tokio::time::sleep(Duration::from_secs(every)) => {}
                }
            }
        }
        GroupCommand::Lock { name } => {
            let mut groups = group::load(home)?;
            let Some(g) = groups.iter_mut().find(|g| g.name == name) else {
                bail!("no switch group named {}", terminal_safe(&name));
            };
            g.locked = true;
            let (agent, members) = (g.agent, g.members.join(", "));
            group::save(home, &groups)?;
            store.audit("cli", "group.lock", &name, "")?;
            println!(
                "locked: without a terminal, plain {agent} can be switched only between {members}"
            );
        }
        GroupCommand::Unlock { name, yes } => {
            if !interactive() {
                bail!("unlocking a switch group needs a terminal; run it yourself from one");
            }
            let g = group::get(home, &name)?;
            if !yes
                && !confirm(&format!(
                    "Unlock switch group {name}, so agents and scripts can switch plain {} to any account?",
                    g.agent
                ))
            {
                println!("still locked");
                return Ok(());
            }
            let mut groups = group::load(home)?;
            if let Some(g) = groups.iter_mut().find(|g| g.name == name) {
                g.locked = false;
            }
            group::save(home, &groups)?;
            store.audit("cli", "group.unlock", &name, "")?;
            println!("unlocked switch group {name}");
        }
        GroupCommand::Mcp { name, bins } => {
            let refresh = |g: &Group| refresh(home, &bins, g);
            let server = acct::group_mcp::Server::new(store, home, &name, &refresh)?;
            let stdin = std::io::stdin();
            let stdout = std::io::stdout();
            server.serve(stdin.lock(), stdout.lock())?;
        }
    }
    Ok(())
}
