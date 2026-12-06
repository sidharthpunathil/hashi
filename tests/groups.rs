//! `hashi group`: switch groups end to end, with the real binary on a
//! throwaway Hashi home and a throwaway user home. Codex keeps its login in
//! a file (`~/.codex/auth.json`), so switching it never touches a Keychain
//! or the real logins. Standard input is never a terminal here, which is
//! how an AI agent or a script runs Hashi.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(unix)]

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use hashi::agent::AgentKind;
use hashi::usage::{Source, Window};

const FAKE_CODEX: &str = "#!/bin/sh\nexit 0\n";

struct Rig {
    dir: tempfile::TempDir,
    codex: PathBuf,
}

impl Rig {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let codex = dir.path().join("codex");
        std::fs::write(&codex, FAKE_CODEX).unwrap();
        std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::create_dir_all(dir.path().join("user/.codex")).unwrap();
        let rig = Self { dir, codex };
        std::fs::write(rig.live(), login("mine")).unwrap();
        for name in ["work", "personal", "other"] {
            rig.ok(&["account", "add", "codex", name]);
            let acct_dir = rig.home().join("accounts/codex").join(name);
            std::fs::write(acct_dir.join("auth.json"), login(name)).unwrap();
        }
        rig
    }

    fn home(&self) -> PathBuf {
        self.dir.path().join("hashi")
    }

    fn live(&self) -> PathBuf {
        self.dir.path().join("user/.codex/auth.json")
    }

    fn live_login(&self) -> String {
        let text = std::fs::read_to_string(self.live()).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        v["who"].as_str().unwrap().to_owned()
    }

    fn command(&self, args: &[&str]) -> Command {
        let missing = self.dir.path().join("missing-agent");
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_hashi"));
        cmd.arg("--home")
            .arg(self.home())
            .args(args)
            .env("HOME", self.dir.path().join("user"))
            .env_remove("CODEX_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("GEMINI_CLI_HOME")
            .env_remove("XDG_DATA_HOME")
            .env("HASHI_CODEX_BIN", &self.codex)
            .env("HASHI_CLAUDE_BIN", &missing)
            .env("HASHI_NO_UPDATE_CHECK", "1")
            .stdin(Stdio::null());
        cmd
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "{args:?}: {text}");
        text
    }

    fn fails(&self, args: &[&str]) -> String {
        let out = self.run(args);
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!out.status.success(), "{args:?} should fail: {text}");
        text
    }

    /// Records that `name` has used `pct` of a 5-hour window.
    fn used(&self, name: &str, pct: f64) {
        let store = hashi::server::open_store(&self.home()).unwrap();
        let resets = hashi::util::now_ms() + 3 * 3_600_000;
        store
            .replace_usage(
                AgentKind::Codex,
                name,
                &[Window::new(
                    "primary",
                    "5 hours",
                    pct,
                    Some(resets),
                    Some(300),
                    Source::Poll,
                )],
            )
            .unwrap();
    }

    fn groups_json(&self) -> serde_json::Value {
        let text = std::fs::read_to_string(self.home().join("accounts/groups.json")).unwrap();
        serde_json::from_str(&text).unwrap()
    }
}

fn login(who: &str) -> String {
    format!("{{\"who\": \"{who}\", \"tokens\": {{}}}}\n")
}

fn mcp(rig: &Rig, group: &str, messages: &[&str]) -> Vec<serde_json::Value> {
    let mut child = rig
        .command(&["group", "mcp", group])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        for m in messages {
            writeln!(stdin, "{m}").unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn path_mode(p: &Path) -> u32 {
    std::fs::metadata(p).unwrap().permissions().mode() & 0o777
}

#[test]
fn a_group_moves_the_plain_command_on_at_its_threshold() {
    let rig = Rig::new();
    let out = rig.ok(&["group", "add", "pair", "codex", "work", "personal"]);
    assert!(out.contains("outside the group"), "{out}");
    assert_eq!(path_mode(&rig.home().join("accounts/groups.json")), 0o600);

    // Nothing to do while plain codex is on an account outside the group.
    let out = rig.ok(&["group", "check"]);
    assert!(out.contains("not in this group"), "{out}");
    assert_eq!(rig.live_login(), "mine");

    // Start the group: the first account in order.
    let out = rig.ok(&["group", "switch", "pair"]);
    assert!(
        out.contains("switched plain codex from default to work"),
        "{out}"
    );
    assert_eq!(rig.live_login(), "work");

    // Under the threshold, it stays.
    rig.used("work", 50.0);
    let out = rig.ok(&["group", "check"]);
    assert!(out.contains("stays on work"), "{out}");

    // Over it, the plain command moves on and work is held until it resets.
    rig.used("work", 93.0);
    let dry = rig.ok(&["group", "check", "--dry-run"]);
    assert!(
        dry.contains("would switch plain codex from work to personal"),
        "{dry}"
    );
    assert_eq!(rig.live_login(), "work");
    let out = rig.ok(&["group", "check", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["groups"][0]["switched"], true);
    assert_eq!(v["groups"][0]["decision"]["to"], "personal");
    assert!(
        v["groups"][0]["decision"]["why"]
            .as_str()
            .unwrap()
            .contains("93%")
    );
    assert_eq!(rig.live_login(), "personal");
    let g = rig.groups_json();
    assert!(g["groups"][0]["held"]["work"].as_i64().is_some(), "{g}");
    assert_eq!(g["groups"][0]["last"]["by"], "auto");

    // Work's own copy kept the login it had (here, unchanged).
    let saved = std::fs::read_to_string(rig.home().join("accounts/codex/work/auth.json")).unwrap();
    assert!(saved.contains("\"work\""), "{saved}");

    // Nothing else to move to: work is held, so `next` says so.
    rig.used("personal", 97.0);
    let err = rig.fails(&["group", "next", "pair", "--limited"]);
    assert!(
        err.contains("no other account in switch group pair is ready"),
        "{err}"
    );
    let out = rig.ok(&["group", "check", "pair"]);
    assert!(
        out.contains("no other account in the group is ready"),
        "{out}"
    );
    assert!(out.contains("frees up in"), "{out}");
    assert_eq!(rig.live_login(), "personal");

    // Asking for a member by name is allowed, held or not.
    rig.ok(&["group", "switch", "pair", "work"]);
    assert_eq!(rig.live_login(), "work");

    // Show and list.
    let out = rig.ok(&["group", "show", "pair"]);
    assert!(out.contains("* work"), "{out}");
    assert!(out.contains("3% left"), "{out}");
    let out = rig.ok(&["group", "list", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["groups"][0]["name"], "pair");
    assert_eq!(v["groups"][0]["accounts"][0]["active"], true);
}

#[test]
fn a_group_never_switches_outside_its_members() {
    let rig = Rig::new();
    rig.ok(&["group", "add", "pair", "codex", "work", "personal"]);
    let err = rig.fails(&["group", "switch", "pair", "other"]);
    assert!(err.contains("other is not in switch group pair"), "{err}");
    assert_eq!(rig.live_login(), "mine");

    let err = rig.fails(&["group", "add", "bad", "codex", "work", "nobody"]);
    assert!(err.contains("no codex account named nobody"), "{err}");
    let err = rig.fails(&["group", "add", "second", "codex", "work", "other"]);
    assert!(err.contains("--manual"), "{err}");
    rig.ok(&[
        "group", "add", "second", "codex", "work", "other", "--manual",
    ]);

    // Rename, and move to another agent with that agent's accounts.
    let err = rig.fails(&["group", "update", "second", "--rename", "pair"]);
    assert!(err.contains("already exists"), "{err}");
    let out = rig.ok(&["group", "update", "second", "--rename", "spare"]);
    assert!(out.contains("spare  codex"), "{out}");
    let err = rig.fails(&["group", "update", "spare", "--agent", "claude"]);
    assert!(err.contains("--members"), "{err}");
    let err = rig.fails(&[
        "group",
        "update",
        "spare",
        "--agent",
        "claude",
        "--members",
        "default,work",
    ]);
    assert!(err.contains("no claude account named work"), "{err}");
    let groups = rig.groups_json();
    let names: Vec<&str> = groups["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["pair", "spare"]);
}

#[test]
fn a_locked_group_keeps_agents_off_other_accounts() {
    let rig = Rig::new();
    rig.ok(&[
        "group", "add", "pair", "codex", "work", "personal", "--lock",
    ]);
    rig.ok(&["group", "switch", "pair", "work"]);

    // Without a terminal, plain switching outside the group is refused.
    let err = rig.fails(&["switch", "codex", "other"]);
    assert!(err.contains("locked to switch group pair"), "{err}");
    let err = rig.fails(&["account", "switch", "codex", "default"]);
    assert!(err.contains("locked"), "{err}");
    let err = rig.fails(&["account", "reset", "--yes"]);
    assert!(err.contains("locked"), "{err}");
    assert_eq!(rig.live_login(), "work");

    // Inside the group is fine.
    rig.ok(&["switch", "codex", "personal"]);
    assert_eq!(rig.live_login(), "personal");

    // The agent's groups cannot be changed or unlocked without a terminal.
    for args in [
        &["group", "remove", "pair", "--yes"][..],
        &["group", "update", "pair", "--members", "work,other"][..],
        &["group", "add", "wide", "codex", "work", "other", "--manual"][..],
        &["group", "unlock", "pair", "--yes"][..],
    ] {
        let err = rig.fails(args);
        assert!(err.contains("terminal"), "{args:?}: {err}");
    }
    assert_eq!(rig.groups_json()["groups"][0]["locked"], true);

    // Removing an account takes it out of the group.
    rig.ok(&["account", "remove", "codex", "work", "--yes"]);
    assert_eq!(
        rig.groups_json()["groups"][0]["members"],
        serde_json::json!(["personal"])
    );
}

#[test]
fn the_mcp_server_switches_only_within_its_group() {
    let rig = Rig::new();
    rig.ok(&["group", "add", "pair", "codex", "work", "personal"]);
    rig.ok(&["group", "switch", "pair", "work"]);
    let replies = mcp(
        &rig,
        "pair",
        &[
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"switch_account","arguments":{"account":"other"}}}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"switch_next","arguments":{"limited":true}}}"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"group_status"}}"#,
        ],
    );
    assert_eq!(replies.len(), 4, "{replies:?}");
    assert_eq!(
        replies[0]["result"]["serverInfo"]["name"],
        "hashi-switch-group"
    );
    assert_eq!(replies[1]["result"]["isError"], true);
    assert_eq!(replies[2]["result"]["isError"], false);
    assert_eq!(
        replies[2]["result"]["structuredContent"]["decision"]["to"],
        "personal"
    );
    let status = replies[3]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(status.contains("* personal"), "{status}");
    assert!(status.contains("held for"), "{status}");
    assert_eq!(rig.live_login(), "personal");

    // The audit log names the agent.
    let out = rig.ok(&["audit", "--json"]);
    assert!(out.contains("agent:group:pair"), "{out}");

    let err = rig.fails(&["group", "mcp", "missing"]);
    assert!(err.contains("no switch group named missing"), "{err}");
}
