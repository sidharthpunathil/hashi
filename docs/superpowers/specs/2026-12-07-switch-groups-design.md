# Switch groups: design

## Intent

The owner has two or more logins for one agent, for example a work and a
personal Claude plan. While they work in the plain `claude` command, they
want Hashi to move that command to the next login when the current one is
nearly used up, without a sign-out and without thinking about it. They also
want an AI agent (a script, Claude Code itself, an orchestrator) to be able
to do the same switch when it runs into a limit, but only between the logins
the owner put in the group, never to any other account.

## What exists

- `hashi switch <agent> <name>` moves the plain command's saved login
  (`accounts::switch`), and remembers the choice in `accounts/active.json`.
- The usage poller reads Claude Code and Codex quota every five minutes
  while the server runs, and `hashi account usage --refresh` reads it on
  demand. A switched-in login is read where the plain command keeps it.
- `usage::choose` picks an account from an ordered list under a strategy
  and a rotate threshold, for shared runs.

Nothing connects the two: usage never moves the plain command.

## Goals

### 1. Groups

A group is a name, one switchable agent and an ordered list of two or more
of that agent's members: login accounts of this machine, or `default` (the
owner's original login). It also has:

- `switchAt`: the percent used (50 to 99, default 90) at which the plain
  command moves on;
- `strategy`: `in-order`, `most-left` or `soonest-reset`, as for shared runs;
- `auto`: whether the server and `hashi group watch` act on it (default on;
  at most one auto group per agent);
- `locked`: whether the agent's other accounts are out of reach for callers
  without a terminal (see 4).

Groups live in `<home>/accounts/groups.json` (mode 0600), next to
`active.json`, because they belong to the switch, which is file based. The
file also keeps the last switch (when, from, to, why, by whom) and, per
member, a hold: a time before which the group does not move back to it.

### 2. The rule

A group is in use when the plain command is on one of its members. Then:

- the current member is fine while it is under `switchAt`, not limited and
  not disabled: stay;
- otherwise pick another member with `usage::choose` over the members that
  are enabled, not limited and not held; switch only when that member is
  under `switchAt` or its usage is unknown;
- if none qualifies, stay and say when the soonest member frees up.

Leaving a member over the threshold holds it until the window that was over
resets (or for an hour when that is unknown), so two nearly used logins do
not trade places every minute. After switching on its own, a group waits a
minute before it does again.

`default` is special: while another member is switched in, the readings
recorded for `default` are the switched-in login's (Hashi reads the plain
command's login for it), so they are ignored and only its hold counts.

### 3. Where the rule runs

- The server runs it every 30 seconds for auto groups, on the usage the
  poller keeps current, and logs each switch to the dashboard and audit log.
- `hashi group check [<group>] [--refresh]` runs it once: for one named
  group whatever its `auto`, or for every auto group. It suits cron, a
  shell hook or an agent.
- `hashi group watch [--every 5m]` reads usage and runs it in a loop, for
  owners who do not keep the server running.

### 4. AI agents

- `hashi group switch <group> [<member>]`, `hashi group next <group>
  [--limited]` and `hashi group check <group>` only ever switch between the
  group's members. `--json` on them prints machine-readable results.
- `hashi group mcp <group>` is a stdio MCP server with four tools scoped to
  that one group: `group_status`, `switch_account`, `switch_next` and
  `check_usage`. The owner adds it to their agent, for example
  `claude mcp add hashi-switch -- hashi group mcp pair`.
- `hashi group lock <group>`: while an agent has a locked group, callers
  without a terminal (AI agents, scripts) cannot switch it to an account
  outside its locked groups, cannot reset it to `default` unless `default`
  is a member, and cannot add, change, remove or unlock that agent's groups.
  From a terminal the owner is asked first.

The lock is a guard against mistakes and agents that wander, not a security
boundary: an agent running as the owner can read the owner's files. The
security model says so.

## Non-goals

- Switching agents whose usage Hashi cannot read on a threshold. Groups for
  them work by hand, by `next` and through MCP.
- Restarting running sessions after a switch. They keep their login until
  they restart, as with `hashi switch`.
- A dashboard editor for groups; the log and audit show what happens.

## Anti-goals

- Tests that touch the real Keychain or the owner's logins. CLI tests use a
  throwaway `HOME` and Codex, whose login is a file.
