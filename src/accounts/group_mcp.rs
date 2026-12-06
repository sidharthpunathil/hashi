//! `hashi group mcp <group>`: a stdio MCP server that lets an AI agent see
//! and switch one switch group, and nothing else.
//!
//! Its four tools only ever act on the group named on the command line:
//! `group_status`, `switch_account` (a member), `switch_next` (the best
//! other member, for an agent that just hit a limit) and `check_usage`
//! (read usage and apply the group's rule). No tool takes a group or an
//! account outside it, so an agent given this server cannot move the plain
//! command anywhere the owner did not put in the group.
//!
//! Messages are newline-delimited JSON-RPC 2.0 on standard input and
//! output, as the MCP stdio transport says. Logs never go to standard
//! output.

use std::io::{BufRead, Write};
use std::path::Path;

use serde_json::{Value, json};

use super::group::{self, Group, Report};
use crate::store::Store;

/// Protocol versions this server speaks, newest first.
const PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

/// Who the audit log says switched.
const ACTOR: &str = "agent";

/// Reads a group's usage now, for `check_usage`. The CLI passes one that
/// polls Claude Code and Codex; tests pass one that does nothing.
pub type Refresh<'a> = &'a dyn Fn(&Group);

/// One group's MCP server.
pub struct Server<'a> {
    store: &'a Store,
    home: &'a Path,
    group: String,
    refresh: Refresh<'a>,
}

impl std::fmt::Debug for Server<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("group", &self.group)
            .finish_non_exhaustive()
    }
}

impl<'a> Server<'a> {
    /// A server for the group named `group`.
    ///
    /// # Errors
    ///
    /// When there is no such group.
    pub fn new(
        store: &'a Store,
        home: &'a Path,
        group: &str,
        refresh: Refresh<'a>,
    ) -> anyhow::Result<Self> {
        group::get(home, group)?;
        Ok(Self {
            store,
            home,
            group: group.to_owned(),
            refresh,
        })
    }

    /// Answers messages from `input` on `output` until `input` ends.
    ///
    /// # Errors
    ///
    /// When standard output cannot be written.
    pub fn serve(&self, input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
        for line in input.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            if let Some(reply) = self.handle(&line) {
                writeln!(output, "{reply}")?;
                output.flush()?;
            }
        }
        Ok(())
    }

    /// The reply to one message, or `None` for a notification.
    #[must_use]
    pub fn handle(&self, line: &str) -> Option<Value> {
        let msg: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => return Some(error(Value::Null, PARSE_ERROR, &e.to_string())),
        };
        if let Some(batch) = msg.as_array() {
            let replies: Vec<Value> = batch.iter().filter_map(|m| self.one(m)).collect();
            return (!replies.is_empty()).then_some(Value::Array(replies));
        }
        self.one(&msg)
    }

    fn one(&self, msg: &Value) -> Option<Value> {
        let id = msg.get("id").cloned();
        let Some(method) = msg.get("method").and_then(Value::as_str) else {
            // A response from the client, or junk.
            return id.map(|id| error(id, INVALID_REQUEST, "expected a method"));
        };
        let id = id?;
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        Some(match method {
            "initialize" => ok(id, self.initialize(&params)),
            "ping" => ok(id, json!({})),
            "tools/list" => ok(id, json!({ "tools": tools(&self.group) })),
            "tools/call" => match self.call(&params) {
                Ok(result) => ok(id, result),
                Err(message) => error(id, INVALID_PARAMS, &message),
            },
            "resources/list" => ok(id, json!({ "resources": [] })),
            "prompts/list" => ok(id, json!({ "prompts": [] })),
            other => error(
                id,
                METHOD_NOT_FOUND,
                &format!("unknown method {}", crate::util::truncate(other, 60)),
            ),
        })
    }

    fn initialize(&self, params: &Value) -> Value {
        let asked = params
            .get("protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let version = PROTOCOL_VERSIONS
            .iter()
            .find(|v| **v == asked)
            .unwrap_or(&PROTOCOL_VERSIONS[0]);
        let members = group::get(self.home, &self.group)
            .map(|g| format!("{} ({})", g.agent, g.members.join(", ")))
            .unwrap_or_default();
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "hashi-switch-group", "version": env!("CARGO_PKG_VERSION") },
            "instructions": format!(
                "This server switches the plain command of one Hashi switch group, {}: {members}. \
        It can only move between those accounts. Call group_status to see which account is in use \
        and how much of each is left. When a run fails with a usage or rate limit, call switch_next \
        with limited=true, then start a new session: sessions already running keep the login they \
        started with. check_usage reads the usage now and switches only when the group's threshold \
        says so.",
                self.group
            ),
        })
    }

    fn call(&self, params: &Value) -> Result<Value, String> {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or("tools/call needs a tool name")?;
        let args = params.get("arguments").cloned().unwrap_or(json!({}));
        let result = match name {
            "group_status" => self.status(),
            "switch_account" => {
                let account = args
                    .get("account")
                    .and_then(Value::as_str)
                    .ok_or("switch_account needs an account")?;
                group::switch_to(self.store, self.home, &self.group, Some(account), ACTOR)
                    .map(|r| report(&r))
            }
            "switch_next" => {
                let limited = args
                    .get("limited")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                group::next(self.store, self.home, &self.group, limited, ACTOR).map(|r| report(&r))
            }
            "check_usage" => group::get(self.home, &self.group).and_then(|g| {
                (self.refresh)(&g);
                group::check(self.store, self.home, &self.group, ACTOR, false).map(|r| report(&r))
            }),
            other => {
                return Err(format!("unknown tool {}", crate::util::truncate(other, 60)));
            }
        };
        Ok(match result {
            Ok(v) => v,
            Err(e) => json!({
                "content": [{ "type": "text", "text": e.to_string() }],
                "isError": true,
            }),
        })
    }

    fn status(&self) -> anyhow::Result<Value> {
        let s = group::status(self.store, self.home, &self.group)?;
        let now = crate::util::now_ms();
        let mut text = format!(
            "Switch group {}: plain {} switches at {}% used, {}{}.\n",
            s.group.name,
            s.group.agent,
            s.group.switch_at,
            s.group.strategy,
            if s.group.auto {
                ", automatically"
            } else {
                ", by hand"
            }
        );
        for line in group::member_lines(&s, now) {
            text.push_str(&line);
            text.push('\n');
        }
        let r = Report {
            group: s.group.name.clone(),
            agent: s.group.agent,
            decision: s.now.clone(),
            switched: false,
            error: None,
        };
        text.push_str(&r.line(now));
        Ok(json!({
            "content": [{ "type": "text", "text": text }],
            "structuredContent": serde_json::to_value(&s)?,
            "isError": false,
        }))
    }
}

fn report(r: &Report) -> Value {
    json!({
        "content": [{ "type": "text", "text": r.line(crate::util::now_ms()) }],
        "structuredContent": r,
        "isError": r.error.is_some(),
    })
}

fn tools(group: &str) -> Vec<Value> {
    vec![
        json!({
            "name": "group_status",
            "description": format!(
                "Show switch group {group}: which account the plain command is on, how much of \
        each account is left, and what the group would do now."
            ),
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
            "annotations": { "readOnlyHint": true },
        }),
        json!({
            "name": "switch_account",
            "description": format!(
                "Switch the plain command to one account of switch group {group}. Only its \
        members are accepted."
            ),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "account": { "type": "string", "description": "A member of the group." }
                },
                "required": ["account"],
                "additionalProperties": false,
            },
            "annotations": { "destructiveHint": false, "idempotentHint": true },
        }),
        json!({
            "name": "switch_next",
            "description": format!(
                "Move the plain command to the best other account of switch group {group} now. \
        Pass limited=true after a usage or rate limit, so the group does not move back before that \
        account resets."
            ),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "limited": {
                        "type": "boolean",
                        "description": "The account in use just hit its limit."
                    }
                },
                "additionalProperties": false,
            },
            "annotations": { "destructiveHint": false },
        }),
        json!({
            "name": "check_usage",
            "description": format!(
                "Read the usage of switch group {group} now and switch only when the account in \
        use is at the group's threshold."
            ),
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
            "annotations": { "destructiveHint": false },
        }),
    ]
}

fn ok(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::AccountKind;
    use crate::agent::AgentKind;

    fn rig() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_in_memory().unwrap();
        store
            .add_account(AgentKind::Codex, "work", AccountKind::Login)
            .unwrap();
        store
            .add_account(AgentKind::Codex, "other", AccountKind::Login)
            .unwrap();
        let g = Group::new(
            "pair",
            AgentKind::Codex,
            vec!["work".into(), "default".into()],
        );
        group::save(dir.path(), &[g]).unwrap();
        (dir, store)
    }

    fn call(server: &Server<'_>, line: &str) -> Value {
        server.handle(line).unwrap()
    }

    #[test]
    fn lists_four_tools_and_answers_initialize() {
        let (dir, store) = rig();
        let noop = |_: &Group| {};
        let s = Server::new(&store, dir.path(), "pair", &noop).unwrap();
        let init = call(
            &s,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#,
        );
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        let text = init["result"]["instructions"].as_str().unwrap();
        assert!(text.contains("codex (work, default)"), "{text}");
        assert!(
            s.handle(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
                .is_none()
        );
        let list = call(&s, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
        let names: Vec<&str> = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "group_status",
                "switch_account",
                "switch_next",
                "check_usage"
            ]
        );
    }

    #[test]
    fn refuses_an_account_outside_the_group_without_switching() {
        let (dir, store) = rig();
        let noop = |_: &Group| {};
        let s = Server::new(&store, dir.path(), "pair", &noop).unwrap();
        let r = call(
            &s,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"switch_account","arguments":{"account":"other"}}}"#,
        );
        assert_eq!(r["result"]["isError"], true);
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("not in switch group pair"), "{text}");
        assert_eq!(
            crate::accounts::switch::active(dir.path(), AgentKind::Codex),
            "default"
        );
    }

    #[test]
    fn status_shows_the_members() {
        let (dir, store) = rig();
        let noop = |_: &Group| {};
        let s = Server::new(&store, dir.path(), "pair", &noop).unwrap();
        let r = call(
            &s,
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"group_status"}}"#,
        );
        assert_eq!(r["result"]["isError"], false);
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("* default"), "{text}");
        assert!(text.contains("  work"), "{text}");
        assert_eq!(r["result"]["structuredContent"]["agent"], "codex");
        assert_eq!(
            r["result"]["structuredContent"]["accounts"][1]["active"],
            true
        );
    }

    #[test]
    fn protocol_errors() {
        let (dir, store) = rig();
        let noop = |_: &Group| {};
        let s = Server::new(&store, dir.path(), "pair", &noop).unwrap();
        assert_eq!(call(&s, "{nope")["error"]["code"], PARSE_ERROR);
        assert_eq!(
            call(&s, r#"{"jsonrpc":"2.0","id":5,"method":"nope"}"#)["error"]["code"],
            METHOD_NOT_FOUND
        );
        assert_eq!(
            call(
                &s,
                r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"rm"}}"#
            )["error"]["code"],
            INVALID_PARAMS
        );
        assert!(Server::new(&store, dir.path(), "missing", &noop).is_err());
    }
}
