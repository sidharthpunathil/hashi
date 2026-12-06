# Configuration

Pass flags to `hashi serve` (for example `hashi serve --port 9000 --tunnel`). Running bare `hashi` starts the server with defaults and environment variables. Every flag also reads an environment variable.

| Flag | Env | Default |
|---|---|---|
| `--home` | `HASHI_HOME` | `~/.hashi` |
| `--bind` | `HASHI_BIND` | `127.0.0.1`, or the one saved from the dashboard in `~/.hashi/settings.json` (see [settings.json](#settingsjson)) |
| `--port` | `HASHI_PORT` | `7878`, or the one saved from the dashboard in `~/.hashi/settings.json` |
| `--tunnel` | `HASHI_TUNNEL` | off |
| `--tailscale serve\|funnel` | `HASHI_TAILSCALE` | off. Go public through Tailscale Serve (your tailnet) or Funnel (the internet); see [remote access](remote-access.md#tailscale-serve-and-funnel). Not with `--tunnel` |
| `--tailscale-port` | `HASHI_TAILSCALE_PORT` | `443`. HTTPS port for `--tailscale` (Funnel: 443, 8443 or 10000) |
| `--tailscale-bin` | `HASHI_TAILSCALE_BIN` | found on `PATH`. Also read by `hashi doctor` |
| | `HASHI_TAILSCALE_CONTROL_HOST` | none. A self-hosted control server's host (such as `headscale.example.com`): its approval links are shown as well as `https://login.tailscale.com/...` ones. Any other link the CLI prints is not shown |
| `--cloudflared-bin` | `HASHI_CLOUDFLARED_BIN` | found on `PATH`. Also read by `hashi doctor` |
| `--tunnel-token` | `HASHI_TUNNEL_TOKEN` | none. Runs a named tunnel; needs `--public-url`. Prefer the variable: the flag shows in the process list, and Hashi warns |
| `--trust-proxy` | `HASHI_TRUST_PROXY` | off. Read client addresses from `X-Forwarded-For` on loopback connections |
| `--cors-origin` | `HASHI_CORS_ORIGINS` (comma separated) | none. Origins allowed to call Hashi from a browser |
| `--allowed-host` | `HASHI_ALLOWED_HOSTS` (comma separated) | none. Extra host names accepted over plain HTTP |
| `--public-url` | `HASHI_PUBLIC_URL` | none. Base for invite links, for example `https://hashi.example.com`. Without it, `hashi share` uses the running server's public URL from `~/.hashi/public-url` when there is one |
| `--tls-cert`, `--tls-key` | `HASHI_TLS_CERT`, `HASHI_TLS_KEY` | none. Serve HTTPS with these PEM files |
| `--name` | `HASHI_NAME` | `Hashi`. Shown on invite and My access pages |
| `--headless` | | off (on when stdout is not a terminal) |
| `--no-update-check` | `HASHI_NO_UPDATE_CHECK` | off. Set to skip the daily check for a newer release (also skipped by `hashi doctor`) |
| | `HASHI_REDUCED_MOTION` | off. Set to `1` to freeze dashboard animation |
| `--default-agent` | `HASHI_DEFAULT_AGENT` | `claude` |
| `--concurrency` | `HASHI_CONCURRENCY` | `1` run per agent |
| `--max-running` | `HASHI_MAX_RUNNING` | total memory in GiB / 8, between 1 and the CPU count. Runs at once across all agents |
| `--memory-reserve` | `HASHI_MEMORY_RESERVE` | the larger of `2G` and `20%`. Kept free for you; new runs wait while less would be left (`0` disables) |
| `--run-memory-limit` | `HASHI_RUN_MEMORY_LIMIT` | the larger of `2G` and `40%`. One run's whole process tree is stopped above this |
| `--disk-floor` | `HASHI_DISK_FLOOR` | `1G`. New runs wait while the volume holding the Hashi home has less free (`0` disables) |
| `--nice` | `HASHI_NICE` | `10`. Lower priority for agent runs, `0` to `19` (`0` disables; on Windows any value above `0` means below-normal priority) |
| `--timeout` | `HASHI_TIMEOUT` | `300` seconds |
| `--rate-limit` | `HASHI_RATE_LIMIT` | `60` per minute per token (`0` disables) |
| `--max-connections` | `HASHI_MAX_CONNECTIONS` | `512` open connections; more wait until one closes |
| `--queue-limit` | `HASHI_QUEUE_LIMIT` | `100` pending requests |
| `--retention-days` | `HASHI_RETENTION_DAYS` | `14` |
| `--account-cooldown` | `HASHI_ACCOUNT_COOLDOWN` | `60` minutes. How long an account that hit its usage limit is skipped when the agent's message gives no reset time (1 to 10080) |
| `--account-strategy` | `HASHI_ACCOUNT_STRATEGY` | `in-order`. How runs choose among a token's accounts when its project sets nothing: `in-order`, `most-left` or `soonest-reset`. See [usage and strategies](#usage-and-strategies) |
| `--rotate-at` | `HASHI_ROTATE_AT` | `90` percent used, `50` to `99`. Runs move off an account at this point, when its project sets nothing |
| `--no-usage-poll` | `HASHI_USAGE_POLL=0` | off. Stop reading Claude Code and Codex quota in the background. Runs and their limit errors are still recorded |
| `--claude-bin` | `HASHI_CLAUDE_BIN` | found on `PATH` |
| `--codex-bin` | `HASHI_CODEX_BIN` | found on `PATH` |
| `--gemini-bin`, `--opencode-bin`, `--qwen-bin`, `--cursor-bin` | `HASHI_GEMINI_BIN`, `HASHI_OPENCODE_BIN`, `HASHI_QWEN_BIN`, `HASHI_CURSOR_BIN` | found on `PATH` |
| `--agent-bin <agent>=<path>` (repeat it) | `HASHI_AGENT_BINS` (pairs separated by commas) | found on `PATH`. The executable of any other agent, such as `goose=/opt/goose/bin/goose` |
| `--enable-agents <agent>,...` or `all` | `HASHI_ENABLE_AGENTS` | none. Offers agents that can run shell or write tools without asking in a headless run (amp, auggie, crush, deepseek, droid, jcode, kimi, mimo, muse, openclaw, prime, rovodev). Anyone with a token for one can run commands as you |
| `--max-turns` | `HASHI_MAX_TURNS` | `10` (Claude) |
| `--claude-permission-mode` | `HASHI_CLAUDE_PERMISSION_MODE` | Claude's default |
| `--codex-sandbox` | `HASHI_CODEX_SANDBOX` | `read-only` |

Sizes take binary units or a share of the total: `512M`, `4G`, `1.5G`, `25%`.

Logs always go to `~/.hashi/logs/hashi.log` with secrets redacted (rotated past 5 MB, three old files kept), and with `--headless` also to stderr. Set `HASHI_LOG=hashi=debug` for more detail.

## Commands

```bash
hashi                                      # start the bridge with the dashboard
hashi serve --headless                     # start it with plain log lines instead
hashi doctor                               # agents, cloudflared, tailscale and its sign-in
hashi install cloudflared                  # show the official install command, run it on yes
hashi install tailscale --yes              # run it without asking
hashi token create ci --agents codex --expires-in-days 30
hashi token list                           # status and today's use per token
hashi token update ci --pause              # by name, prefix or id; or --resume, --daily-requests 100, --clear-limits
hashi token revoke ci
hashi share alice --agents claude          # one-time invite link (see Invites and limits)
hashi account add claude work              # another login for an agent (see Accounts)
hashi project add api ~/code/api           # a folder to share (see Projects)
hashi share bob --project api              # an invite that works in that folder
hashi invite list                          # pending, claimed and expired invites
hashi requests open --hours 48             # let people ask for access (see Access requests)
hashi requests list                        # pending requests; --all for decided ones too
hashi requests accept <id> --daily-requests 50   # or: hashi requests decline <id> --reason "..."
hashi request '<ask-access link>' --name Sam      # on a friend's machine: ask someone's Hashi
hashi audit                                # who changed what
hashi ask "What does this repo do?" -a claude   # one prompt, no server
hashi report                               # redacted diagnostics for a bug report
hashi update                               # install the latest release (--check, --version v0.4.9, --allow-downgrade, --yes)
hashi uninstall                            # remove the binary and ~/.hashi (--dry-run, --keep-data, --yes)
hashi llm                                  # a Markdown guide for an LLM agent (alias: hashi guide)
hashi llm --output hashi-guide.md          # write it to a file readable only by you
```

A token is named by its id, its display prefix (the `PREFIX` column) or its name when no other token has the same one. Run `hashi <command> --help` for every flag; the main commands end their help with examples.

**`--json` for scripts.** `token list`, `invite list`, `account list`, `account usage`, `project list`, `requests list` and `audit` take `--json` and print the same camelCase fields as the matching API listing (`GET /v1/tokens`, `/v1/invites`, `/v1/accounts`, `/v1/projects`, `/v1/access-requests` and `/v1/audit`), wrapped the same way, such as `{"tokens": [...]}`. `requests list --json` also has `pending` (the count of pending requests) and `link`, the ask-access link's state. None of them ever prints a token, an invite or ask-access code, or a key.

```bash
hashi token list --json | jq -r '.tokens[] | select(.status == "paused") | .name'
```

**`hashi llm`** (also `hashi guide`) prints a Markdown guide written for an LLM agent such as Claude Code, Codex or Cursor: what Hashi is, rules to follow (treat tokens and links as secrets, ask before anything destructive, read first), the exact commands for common tasks, a command reference generated from this binary's own flags, and HTTP API pointers. Paste it into the agent, or save it with `--output <file>`, which writes it readable only by you. The dashboard's Commands view has the same as "Copy guide for an LLM".

`hashi install` prints the vendor's documented command for your platform (Homebrew on macOS, Cloudflare's package repository or Tailscale's install script on Linux) and runs it with your terminal attached, so `sudo` can prompt. Where the vendor documents no command for your system or its package manager is not on `PATH` (Windows, for both helpers), it prints the download page instead. Without a terminal it refuses unless you pass `--yes`. The commands and their sources are listed in [remote access](remote-access.md#installing-the-helpers).

The update check sends one request to api.github.com a day, carrying only the Hashi version in its User-Agent (such as `hashi/0.4.9`), and caches the answer in `~/.hashi/update-check.json`. `hashi update` downloads the archive for your platform from the GitHub release, verifies its SHA-256 checksum, checks that the new binary reports the expected version and swaps it in; restart Hashi afterwards. It refuses a binary installed by Cargo (update that with `cargo install --locked --git https://github.com/sidharthpunathil/hashi --force`) or one in a directory you cannot write to, and asks before replacing unless you pass `--yes`. Without a terminal to ask on, it refuses unless you pass `--yes`.

- `--version v0.4.9` installs that release. One older than the running Hashi is refused unless you also pass `--allow-downgrade`, which prints a warning first: this build keeps the database at its own schema version, and an older release may refuse to start on it or misread it. Back up `~/.hashi` before a downgrade.
- Downloads are HTTPS only, and only a regular file in the archive is installed (see [supply chain](security-model.md#supply-chain)).

### Invites and limits

```bash
hashi share alice --daily-requests 50 --daily-budget 5 --expires-in-days 30
hashi share bob --agents claude,codex --stateful --link-hours 168
hashi invite list                           # pending, claimed and expired invites
hashi invite cancel <id>
hashi token create ci --agents codex --max-pending 2 --monthly-requests 500
hashi token update hashi_1a2b3c4d --pause   # --resume, --expires-in-days 0, --clear-limits, --note ..
hashi token revoke hashi_1a2b3c4d
```

`hashi share <label>` prints a one-time link, `<base>/claim/hashi_inv_<code>`. The base is `--public-url` (or `HASHI_PUBLIC_URL`), else the running server's public URL from `~/.hashi/public-url`, else this machine on `--port` (from `settings.json`, else `7878`), which only works locally. The link works once and expires after `--link-hours` (`1`, `24` or `168`; default `24`). `--expires-in-days` counts from the claim. Every flag of `hashi token create` that shapes access works on `share` too: `--agents`, `--stateful`, `--account`, `--project`, `--share-usage` and the limit flags. At most 100 invites can be pending.

The claim page shows who is sharing, which agents the person gets, their limits, the project's name if any, and a notice that you can see their prompts and answers. Claiming gives them a personal `user` token once, with ready-made curl, Python, TypeScript and MCP snippets, Add to Cursor and Add to VS Code buttons and a `codex mcp add` command. It also offers "Set up from a terminal": one `sh` or PowerShell command that installs Hashi and runs `hashi connect` with the link (see [installer options](#installer-options)).

**Limits** apply to any `user` token, from `share`, `token create`, `token update` or the API:

| Flag | Limit |
|---|---|
| `--daily-requests`, `--monthly-requests` | Prompts per UTC day or month |
| `--daily-budget`, `--monthly-budget` | Reported spend in USD per UTC day or month. Only Claude Code and opencode report cost, so budgets bound only those |
| `--max-pending` | Prompts queued or running at once, 1 to 100. A `user` token created without limits gets 3 |

Over a cap, a prompt answers `429 limit_reached` with the limit and the time it resets. `hashi token update --clear-limits` removes every limit before applying the limit flags given with it.

**Control.** Pause, resume, extend, edit or revoke from the dashboard (Tokens view: `p`, `e`, `d`), `hashi token update` and `hashi token revoke`, or `PATCH` and `DELETE /v1/tokens/{id}`. Pausing holds queued prompts, expiry fails them, and revoking stops running prompts at once and deletes the token's workspace. Every change is recorded in `hashi audit`.

**Self-service.** `/me` is a page where a token holder pastes their token to see its status, limits and today's use, and ask for more (see [access requests](#access-requests)). `GET /v1/me` returns the same. Hashi is also an MCP server at `/mcp`, so a token holder can add your agents as tools in their own Claude Code, Cursor or Codex.

### Accounts

An account is another login, or an API key, for one agent. Tokens and invites choose which accounts they use per agent, in order; an agent they do not list uses `default`, your own login, exactly as before.

```bash
hashi account add <agent> <name>                     # a login account: prints the sign-in command, runs it after you confirm
hashi account add <agent> <name> --key-stdin         # an API key, typed or pasted without echo (or piped in)
hashi account add <agent> <name> --key-env VAR       # an API key from an environment variable
hashi account add claude bot --kind oauth-token --key-stdin   # a token from `claude setup-token`
hashi account login <agent> <name>                   # sign a login account in again
hashi account list                                   # kind, signed in, state, last use, runs today, tokens
hashi account disable <agent> <name>                 # skip it until `hashi account enable`
hashi account clear-limit <agent> <name>             # take runs again now, before the reset it was marked limited until (dashboard: c)
hashi account usage --refresh                         # read live usage now (dashboard: u in the Accounts popup)
hashi account remove <agent> <name>                  # asks first (--yes), deletes it and takes it off every token and invite

hashi token create ci --account claude=work,personal --account codex=ci
hashi token update hashi_1a2b3c4d --account claude=personal   # replaces that agent's list
hashi token update hashi_1a2b3c4d --clear-accounts            # every agent back on default
hashi share alice --account claude=work
```

Names are 1 to 32 characters from `a-z`, `0-9` and `-`; `default` is reserved. `--account` is repeatable, takes `<agent>=<name>[,<name>...]` and refuses names that do not exist. In the dashboard, the new token and share forms have an accounts field that takes the same form (`claude=work,personal codex=ci`).

| Agent | Login account (directory variable, sign-in command) | Key account (variable) |
|---|---|---|
| Claude Code | `CLAUDE_CONFIG_DIR`, `claude auth login` | `--kind api-key`: `ANTHROPIC_API_KEY`; `--kind oauth-token`: `CLAUDE_CODE_OAUTH_TOKEN` |
| Codex | `CODEX_HOME`, `codex login` (or `codex login --device-auth`) | `CODEX_API_KEY` |
| Gemini CLI | `GEMINI_CLI_HOME`, `NO_BROWSER=true gemini`, then Sign in with Google | `GEMINI_API_KEY` |
| opencode | `XDG_DATA_HOME`, `opencode auth login --standalone` | not supported |
| Qwen Code | `QWEN_HOME`, `qwen`, then `/auth` | not supported |
| Cursor CLI | not supported | `CURSOR_API_KEY` |

A login account is the directory `~/.hashi/accounts/<agent>/<name>/` (mode `0700`). `hashi account add` prints the sign-in command with that variable set and, on a terminal, runs it with the terminal attached once you confirm (`--yes` skips the question); without a terminal it only prints it. It then checks the result with `claude auth status --json` for Claude Code, and for the other CLIs that the CLI wrote something into the directory. Every run on the account sets the variable to the same absolute path, which matters to Claude Code on macOS, whose Keychain entry is tied to that exact string. Hashi never reads, copies or refreshes what the CLI keeps there.

**Making plain `claude`, `codex`, `gemini` or `opencode` use an account.** `hashi switch claude work` (or `hashi account switch claude work`, or `w` in the dashboard's Accounts popup) points the normal `claude` command at the login account `work`. After that, typing `claude` in any terminal or editor signs in as `work`, with no alias and no variable to set. `hashi switch claude default` puts your original login back, and `hashi switch claude` shows what it uses now.

```bash
hashi switch claude work       # plain claude is now the work account
hashi switch claude            # who plain claude signs in as, with the email
hashi switch claude default    # back to your own login
hashi switch codex alt         # the same for every agent in the switch column of docs/agent-coverage.md
```

How it works: Claude Code keeps your normal login in one place (the `Claude Code-credentials` Keychain entry on macOS, `~/.claude/.credentials.json` elsewhere, plus the signed-in identity in `~/.claude.json`); Codex keeps it in `~/.codex/auth.json`, Gemini CLI in `~/.gemini/oauth_creds.json` and `google_accounts.json` (not its `settings.json`), and opencode in `~/.local/share/opencode/auth.json` (or under `$XDG_DATA_HOME`). Qwen Code cannot be switched, because its key sits in `settings.json` with all your other settings, and neither can Cursor CLI, which has no separate login folder. The other agents that can be switched keep their login in plain files (grok: `~/.grok/auth.json`; kimi: `~/.kimi-code/credentials/kimi-code.json`; kilo: `~/.local/share/kilo/auth.json`; cline: `~/.cline/data/settings/providers.json`; crush: `~/.local/share/crush/crush.json`; pi: `~/.pi/agent/auth.json`; devin: `~/.local/share/devin/credentials.toml`; hermes: `~/.hermes/auth.json, .env`; mimo: `~/.local/share/mimocode/auth.json`; prime: `~/.prime/agent/auth.json`; a folder under `~/.local/share` follows `$XDG_DATA_HOME`). Cline's and Crush's files also hold the provider and model choice, which switches with the login, and Qoder is left out because its login is encrypted per machine. An agent that keeps its login in the OS keyring (Copilot, Goose, Droid, OpenClaude, Antigravity, TRAE, Rovo Dev) cannot be switched. A switch saves what is there now back to where it belongs (the account being left, or a private copy of your original login kept under `~/.hashi/accounts/<agent>/.original/`), copies the chosen account's saved login in, and records the choice in `~/.hashi/accounts/active.json`. Only the login changes: your settings, history, MCP servers, plugins and projects stay as they are. If the account being left holds a fresher token than the copy being saved (a Hashi run refreshed it), the fresher one is kept.

**Who is active.** `hashi switch claude` (or `codex`) prints the account plain `claude` signs in as and its email, read from `~/.claude.json` (for Codex, from the ID token in `~/.codex/auth.json`; for Gemini CLI, from `google_accounts.json`; opencode has no email, so the providers it is signed in to are named). `hashi account list` ends with the same lines, and the dashboard's Accounts popup shows them on its `now` lines, with `in use` on the account that is switched in.

**Putting everything back.** `hashi account reset` (or `R` in the Accounts popup) undoes it all: every switched plain command (`claude`, `codex`, `gemini`, `opencode` and the others in the switch column) goes back to your own login, Hashi's saved copies of them are deleted (the `.original` folders and their Keychain entries), the skip-permissions words are cleared, and every command Hashi wrote is deleted, including the `<name>-claude` scripts of 0.4.0. If there was no login before the first switch, plain `claude` is signed out again, as it was. Your Hashi accounts and their own logins stay. It asks first; `--yes` skips the question.

Things to know:

- **Running sessions** keep the login they started with until they refresh or restart. Restart a running `claude` after a switch.
- **The Claude desktop app is not switched.** It keeps its own sign-in, separate from Claude Code's login, so a switch changes the CLI and the IDE extensions but not the app's chat or Code tab. Sign in to the other account inside the app if you need it there.
- Only **login accounts** can be switched to (not API-key, OAuth-token, remote or shared ones).
- While an account is switched in, Hashi's own runs on the `default` account use whatever plain `claude` signs in as, and an account that is switched in cannot be removed until you switch back.
- If `CLAUDE_CONFIG_DIR` (or `CODEX_HOME`, `GEMINI_CLI_HOME`) is set in your shell, plain `claude` does not use the normal login, and the switch says so instead of doing nothing.

**A command for skipping permission prompts.** Nothing is set up by default. Pick the word you want to type, and Hashi makes a command with that name that runs `claude --dangerously-skip-permissions` (or `codex --dangerously-bypass-approvals-and-sandbox`):

```bash
hashi account commands --agent claude --name dclaude   # now `dclaude -c` works
hashi account commands --agent codex --name dcodex
hashi account commands --agent claude --name ''        # remove it
hashi account commands                                 # show what is set
```

It starts the plain CLI, so it follows `hashi switch`: `hashi switch claude work`, then `dclaude`, is Claude Code on `work` with no prompts. Arguments pass through. `n` in the Accounts popup sets the same words. The word is letters, digits, `.`, `_` and `-`, at most 32 characters, not starting with `-` or `.`, and not the CLI's own name; the two agents need different words. It is saved in `settings.json` as `dangerousCommands`.

The command is a short script in the folder that holds the `hashi` your PATH finds, usually `~/.local/bin`, so it works in every shell and no startup file changes (on Windows it is a `.cmd` file). Hashi makes it when the word is saved and when the server starts, and deletes it when the word is changed or emptied. It also deletes the per-account `<name>-claude` and `<name>-dclaude` scripts that Hashi 0.4.0 made. Each script carries a `hashi-account-command home=<home>` line, and Hashi only rewrites or deletes files with its own home's line: a file of the same name you wrote, or another Hashi home's command, is left alone. A word that is already a program elsewhere on your PATH is refused, so it can never hide one. There is no command when the running `hashi` is not the one on PATH (a development build), and `HASHI_NO_ACCOUNT_COMMANDS=1` turns it off. `hashi uninstall` deletes it with the home; `--keep-data` keeps it.

A key account keeps its key in `~/.hashi/accounts/<agent>/<name>/key` (mode `0600`) and passes it in the variable above. Its runs also point the login directory variable (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `GEMINI_CLI_HOME`) at that same directory, so your own `~/.claude`, `~/.codex` or `~/.gemini` settings never decide which credentials the run uses. The key is never accepted as an argument and never printed, logged or returned by the API.

**Failover.** A run uses the first account in the token's list that is enabled and not limited. When it fails with that agent's usage limit message, the account is marked limited until the reset time in the message, or for `--account-cooldown`, and the prompt goes back to the front of the queue to run on the next account. This is not counted as an interruption, and each account is tried at most once per prompt. With none left, the prompt fails with "every account for <agent> this token can use is at its limit until <time>". A successful run clears the account's limited mark. Messages recognised:

- Claude Code: the session, weekly and Opus limits, "Credit balance is too low" and "Request rejected (429)".
- Codex: "hit your usage limit", "out of credits" and "spend cap". The reset comes from "Try again at 3:45 PM." or "Try again at Nov 7th, 2026 3:45 PM.", read in this machine's time zone; "Try again later." uses the cooldown.
- Gemini CLI: "exhausted your daily quota", "exhausted your capacity", "quota exceeded", `QUOTA_EXHAUSTED`, `RATE_LIMIT_EXCEEDED` and "Please retry in Ns". N is the reset when it is over 300 seconds; a shorter wait uses the cooldown.
- Qwen Code: an exhausted token plan ("The quota will reset at MM-DD HH:MM:SS UTC.", read in whichever year puts it nearest now; one up to a day ago has already reset), "free allocated quota exceeded", `insufficient_quota` and "Qwen OAuth free tier has been discontinued".
- opencode: its typed limit errors (`provider.rate-limit`, `provider.quota`, `provider.go-limit`, `provider.budget-limit`, `provider.model-budget-limit`, `provider.free-limit`, `provider.chatgpt-limit`), with `retryAfterMs` as the reset, and "usage limit reached".
- Cursor CLI: "usage limit", "rate limit", `resource_exhausted`, "quota", its limit codes (`FREE_USER_USAGE_LIMIT`, `PRO_USER_USAGE_LIMIT`, `FREE_USER_RATE_LIMIT_EXCEEDED`, `PRO_USER_RATE_LIMIT_EXCEEDED`, `RATE_LIMITED`, `GENERIC_RATE_LIMIT_EXCEEDED`) and a bare 429. "monthly cycle ends on M/D/YYYY" gives the reset date.

Limits are tracked only for tokens that list accounts for the agent.

**Sessions.** A stateful token keeps one conversation per agent and account, because the conversation lives in the account's directory. Failing over starts it fresh on the new account; `DELETE /v1/session/{agent}` clears it on every account.

**Seeing it.** Admins see the account that ran each request in `GET /v1/ask/{id}` and the dashboard's request detail, each token's accounts at the foot of the tokens view, and the number of accounts on each agent card. `GET /v1/accounts` returns the list with its state and counts.

### Usage and strategies

```bash
hashi account usage                    # a bar per window with its percent and reset, the plan, source and age, the state
hashi account usage --all              # also each agent's default account (your own login)
hashi account usage --agent codex      # one agent
hashi account usage --refresh          # read Claude Code and Codex quota now first
hashi account usage --json             # each account as GET /v1/accounts shows it
hashi account list                     # the USAGE column: "62% left", "8% left (warning)", "limited until ..." or "unknown"
```

**Where the figures come from.** Each window an account has (Claude Code's 5 hours, week, week for Opus and Sonnet, and the per-model weekly ones; Codex's primary and secondary windows) is kept with its used percent, reset time and source:

- `poll`: a read of the plan's live quota. While `hashi serve` runs, each Claude Code and Codex account that can take runs (the default account, and every enabled login account, whether or not a token or project uses it yet) is read every five minutes plus up to a minute of jitter, and again about a minute after each run on it, never more than once a minute. Claude Code is read from its OAuth usage endpoint with the account's own token (see the [security model](security-model.md#usage-limits)); Codex through a short-lived `codex app-server` started with the account's `CODEX_HOME`, which must report that same directory back. A Codex read is skipped while a run on the account is active, so two token refreshes never race. A 429 or 403 waits for `retry-after` (five minutes without one, an hour at most), and a rejected sign-in waits an hour.
- `run`: Claude Code runs use `--output-format stream-json --verbose`, and each `rate_limit_event` updates the account. A `rejected` limit, or an assistant message with `error: "rate_limit"`, marks the account limited until the event's reset time, which is preferred over reading the message text.
- `error`: a run that failed with the agent's limit message counts as fully used until its reset.

Accounts without live figures (API keys, Gemini CLI, opencode, Qwen Code and Cursor CLI) show `unknown`, with their runs, tokens and reported cost today. A Claude Code sign-in whose token has expired shows "unknown, refreshes on its next run": Hashi never refreshes it, and Claude Code renews it itself when it next runs.

**Summary.** The *headroom* is 100 minus the highest used percent across windows, the *binding window* is that window, and the *state* is `ok`, `warning` (at or above the rotate threshold), `limited` (until a time) or `unknown`.

**Strategies.** Set per project with `--account-strategy`, or for the server with `hashi serve --account-strategy`:

- `in-order` (the default): the first available account in the list, failing over on limits.
- `most-left`: the available account with the most headroom. Unknown headroom ranks after every known account under the threshold and ahead of the ones over it. List order breaks ties.
- `soonest-reset`: among accounts under the threshold, the one whose weekly window resets soonest, so quota that would expire unused is spent first. Without any known weekly reset it works as `most-left`.

For all three, an account at or above the rotate threshold (`--rotate-at`, 90% by default) is skipped while any account is under it; when every account is over, the run goes to the one with the most headroom rather than waiting; limited and disabled accounts are never picked.

```bash
hashi project add api ~/code/api --account claude=work,personal --account-strategy most-left --rotate-at 80
hashi project update api --account-strategy soonest-reset
hashi project update api --clear-account-strategy --clear-rotate-at   # back to the server's defaults
```

**Sessions.** A stateful conversation stays on its account until that account reaches the threshold or its limit; only then does the next message start a fresh conversation on the newly chosen account. A new conversation always starts on the strategy's choice. `GET /v1/tokens` lists, for each token, which account each of its conversations is on.

**Dashboard.** Agent cards show the best account's headroom, and the log and a toast say when an account crosses the threshold, is limited or recovers. `hashi serve --headless` prints the same lines.

### Switch groups

A switch group is two or more login accounts of one agent (or `default`, your own login) that the plain command moves between when the one in use is nearly used up. It works for every agent `hashi switch` can switch; the automatic part needs live usage, so it applies to Claude Code and Codex.

```bash
hashi group add pair claude work personal              # switch at 90%, in order, on its own
hashi group add pair claude work default --at 80 --strategy most-left
hashi group add spare codex a b --manual               # switch only when asked
hashi group list                                       # each group, its accounts and what is left (--json)
hashi group show pair                                  # one group, and what it would do now (--json)
hashi group update pair --members work,personal,spare --at 85
hashi group update pair --manual                       # or --auto
hashi group update pair --rename duo                   # a new name
hashi group update duo --agent codex --members a,b     # move it to another agent
hashi group switch pair                                # start on the best account (or name one)
hashi group next pair --limited                        # the account in use hit its limit: move on now
hashi group check                                      # apply the threshold once to every automatic group
hashi group check pair --refresh --dry-run             # one group, after reading usage, without switching
hashi group watch --every 300                          # keep applying it, for when the server is off
hashi group remove pair
```

**The rule.** A group acts only while the plain command is on one of its accounts; `hashi group switch <group>` puts it there. The account in use is left once it has used `--at` percent (50 to 99, default 90) of any window, is limited, or is disabled. The next account is chosen by `--strategy` (`in-order`, `most-left` or `soonest-reset`, as in [usage and strategies](#usage-and-strategies)) among the accounts that are enabled, not limited, not held and under the threshold; an account whose usage is unknown counts as under it. When none qualifies, the group stays where it is and says when the soonest account frees up.

**Holds.** An account the group leaves at the threshold, or that `next --limited` leaves, is held until the window that was over resets (an hour when the reset time is unknown), so the group does not move back to it early. Naming an account, as in `hashi group switch pair work`, ignores its hold. After switching on its own, a group waits a minute before it switches again.

**`default` in a group.** While another account is switched in, the usage Hashi reads for `default` is that account's, because `default` means whatever the plain command signs in as. The group ignores those figures and treats `default` as unknown until it is back on it.

**Where it runs.** The server applies the rule to every automatic group every 30 seconds and logs each switch to the dashboard log and the audit log (actor `auto:group:<name>`). At most one group per agent is automatic. `hashi group check` without a name does the same once; with a name it applies the rule to that group whether it is automatic or not. `hashi group watch` reads usage first (read only, as `account usage --refresh` does) and repeats until Ctrl-C. Removing an account takes it out of its groups.

**For AI agents.** `group switch`, `group next` and `group check` print JSON with `--json`, and only ever switch between the group's accounts. `hashi group mcp <group>` runs a stdio MCP server for one group with four tools: `group_status`, `switch_account` (a member), `switch_next` (with `limited`) and `check_usage`. Nothing in it takes another group or account. Add it to your agent, for example `claude mcp add hashi-switch -- hashi group mcp pair`; its switches are audited as `agent:group:<name>`.

**Locking.** `hashi group lock <group>` (or `--lock` on `add`) keeps callers without a terminal, which is how agents and scripts run commands, inside the agent's locked groups:

- `hashi switch` and `hashi account switch` to an account outside them are refused, and from a terminal you are asked first;
- `hashi account reset` is refused while `default` is outside them;
- adding, changing, removing or unlocking that agent's groups needs a terminal;
- the dashboard still switches to any account and can unlock, because someone is at the keyboard.

`hashi group unlock <group>` needs a terminal. If `groups.json` cannot be read, every agent counts as locked until it is fixed. See the [security model](security-model.md#switch-groups) for what the lock does not stop.

**Dashboard.** The Commands view has a "Switch groups" row. Its popup lists each group with the account it is on and what is left; `a` adds one, `e` edits, `x` removes, `enter` starts the plain command on the best account, `n` moves to the next, `c` applies the threshold once, `m` turns automatic switching on or off, `l` locks or unlocks, and `p` copies the MCP setup command. In the add and edit form you pick the agent with `←` and `→`, and the accounts from a list of that agent's logins (with `default` and what is left of each): `space` selects or clears the highlighted one, and `[` and `]` move it up or down the order. Editing can change everything, the name and agent included.

Groups are kept in `~/.hashi/accounts/groups.json` (mode `0600`), with each group's holds and last switch.

### Your own usage

Hashi can also tell you how much you use Claude Code yourself, in any terminal or editor (with `claude`, `dclaude`, an IDE extension or a switched account). It is off until you turn it on:

```bash
hashi stats on            # start; reads what is already there (the first time can take a minute)
hashi stats               # the last 7 days
hashi stats --days 30     # or any number of days; --json for scripts
hashi stats off           # stop; what was collected stays
hashi stats forget        # delete what was collected (asks first; --yes skips that)
```

In the dashboard it is the **My usage** row in the Commands view: `t` turns tracking on or off, `d` switches between 1, 7 and 30 days, and `f` deletes what was collected.

**What it reads and keeps.** Claude Code writes every interactive session to `~/.claude/projects/<project>/<session>.jsonl` (and the same under each Hashi account's folder). Hashi reads those files a little at a time, remembering how far it got in each, and keeps only numbers from each reply: the tokens (input, output, cache reads and writes), the model, the project folder's name, the session id, the time and an estimated cost. It never keeps what was said. Everything stays in `~/.hashi/hashi.db`. Headless sessions (`claude -p` and the SDK, which is how Hashi itself runs prompts) are left out, since Hashi's own runs are already counted in its requests. While the server runs it reads new lines every two minutes; `hashi stats` also reads them before it reports, so the server does not have to be running.

**Which account.** Each session file names the account it signed in as. Hashi matches that against your accounts' identities, so a session after `hashi switch claude work` counts for `work`, and sessions on your own login count for `default`. A login Hashi does not know shows as `other`.

**The report** shows:

- totals and the estimated cost, by day, account, model and project, and how much ran without permission prompts (as `dclaude` does);
- **quota burn**: for each Claude Code and Codex account, how full each window is, how fast it has been filling over the last few hours, and when it will be full at that pace, or how full it will be when it resets. The pace comes from the quota readings Hashi keeps for 15 days;
- **you vs shared**: on each account, your own use next to what Hashi ran for tokens and friends in the same period.

Costs are estimates at the API's list prices. On a Pro or Max plan you pay the plan, so read them as a measure of how much you use, not a bill.

### Projects

A project is a folder on this machine with its own agents, accounts and defaults. Bind tokens and invites to it instead of choosing those on each one.

| Command | What it does |
|---|---|
| `hashi project add <name> <path> [--agents claude,codex] [--account claude=work,personal]... [--default-agent claude] [--model claude=sonnet]... [--note ..]` | Add a project. `<path>` must be an existing folder, outside the Hashi home; symlinks are resolved. Without `--agents`, the installed agents |
| `hashi project update <name> [--path ..] [--agents ..] [--account ..]... [--clear-accounts] [--default-agent ..] [--clear-default-agent] [--model ..]... [--clear-models] [--note ..] [--account-strategy ..] [--clear-account-strategy] [--rotate-at ..] [--clear-rotate-at]` | Change a project. Refused if a bound token or pending invite would be left with accounts outside it |
| `--account-strategy in-order\|most-left\|soonest-reset`, `--rotate-at <50-99>` | On `project add` and `project update`: how the project's runs choose accounts and when they move off one. Default: the server's. See [usage and strategies](#usage-and-strategies) |
| `hashi project list` | Projects with their bound tokens, prompts today and this month, spend this month, agents, accounts, models, strategy and folder |
| `hashi project remove <name> [--unbind]` | Remove a project. Refused while tokens or pending invites are bound, unless `--unbind` puts them back on their own workspace; prompts still queued under the project then fail with `project removed`. The folder is never touched |
| `hashi token create <name> --project <name>` | Bind a new token. Also on `hashi share` |
| `hashi token update <id> --project <name>` or `--clear-project` | Bind a token, or put it back on its own workspace |

A bound token's run starts in the project folder. It may use only the agents both the token and the project allow. Its account list for an agent, when it has one, must be a subset of the project's list for that agent (`default` when the project has none), or the command is refused; without a list it uses the project's. When a prompt names no model, the project's model for that agent is used. Limits work as before. Stateful conversations are kept per token, agent, account and project. The name `default` is reserved for no project. The dashboard's token and share forms have a project selector, and the request and token details show the project.

### Connecting to someone else's Hashi

A person you invite does not run a server. With Hashi installed, these commands redeem the invite link and talk to your bridge:

```bash
hashi connect 'https://host/claim/hashi_inv_...'   # redeem the link and save the token
hashi connect '<link>' --name work                 # save it under your own name
hashi connect '<link>' --setup claude              # also run `claude mcp add` for it
hashi remote list                                  # saved bridges: names and URLs, never tokens
hashi remote remove work                           # forget one (the owner can still revoke the token)
hashi ask --remote "What does this repo do?"       # one saved bridge: the name can be left out
hashi ask --remote work "Explain main.rs" -a codex
```

- `hashi connect` accepts only `https://` links, or `http://` for `localhost` and loopback addresses, with the path `/claim/hashi_inv_<code>`. It saves `{name, baseUrl, token}` in `~/.hashi/remotes.json`, readable only by you, and prints the `claude mcp add` and `codex mcp add` commands, a first `hashi ask --remote` and your `/me` link. The name defaults to the server's name in lowercase with dashes.
- It never runs another program unless you pass `--setup claude`, which runs `claude mcp add --transport http <name> <base>/mcp --header "Authorization: Bearer <token>"` (set `HASHI_CLAUDE_BIN` to use a different executable).
- `hashi ask --remote` sends the prompt, waits up to 60 seconds at a time until it completes or fails, and prints the answer with control characters removed. A failure prints the server's error and exits non-zero. Without `-a`, the server's default agent answers.

### Access requests

People can ask you for access instead of waiting for an invite. Nobody can until you open the link, and nothing is granted until you accept.

```bash
hashi requests open                                  # a link for a week (--hours 1 to 720, default 168)
hashi requests open --project api --note "For the API team"
hashi requests close                                 # opening a new link also closes the old one
hashi requests list                                  # pending requests, with what each asks for
hashi requests list --all                            # decided and expired ones too
hashi requests accept 1a2b3c4d                       # with what they asked for
hashi requests accept 1a2b3c4d --agents claude --daily-requests 20 --expires-in-days 30
hashi requests decline 1a2b3c4d --reason "Only the team for now"
```

- **The link.** `hashi requests open` prints `<base>/ask-access/hashi_ask_<code>` once, using the same base URL as `hashi share` (`--public-url`, `HASHI_PUBLIC_URL`, or the running server's public URL). The code has 128 random bits and only its hash is stored. With `--project`, requests are for that project and people choose among its agents. The page shows your bridge's name and your note, and asks for a name (1 to 60 characters), a message (up to 500) and the agents wanted. It never shows other people's requests or any account names.
- **New people.** Accepting creates a single-use invite exactly as `hashi share` would, filled in with their name, the agents they asked for (within the link's project) and the project. Every `hashi share` flag works on `accept` and overrides what was filled in: `--label`, `--agents`, `--stateful`, `--expires-in-days`, `--link-hours` (default 168), `--account`, `--project` and the limit flags. The invite's code is derived from the requester's pickup secret and never shown to you, so their page, or `hashi request status`, collects it. If they never do, it expires like any invite.
- **More.** A token holder asks from the "Ask for more" form on `/me`, `POST /v1/me/requests` or the MCP tool `request_more`: higher daily or monthly prompts or budget, more agents, a later expiry, or a message. `hashi requests list` shows their current limits next to what accepting would give. `accept` applies the asked values, with your flags replacing any of them (`--expires-in-days 0` removes the expiry); the result is saved as `hashi token update` would, and the token's project still bounds its agents.
- **Limits.** Submissions count against the per-minute rate limit (`--rate-limit`) per client address, and failed lookups of codes and pickup secrets are throttled like invite claims. A link holds at most 50 pending requests and the server 200. A token holds at most 3 open requests and opens at most one an hour. A request nobody decides expires after 7 days, and decided or expired requests are deleted 30 days later by the hourly maintenance.
- **The dashboard** shows a toast when a request arrives and the number waiting as a badge on the Commands tab (`5 Commands ·2`). The Commands row "Access requests" lists them and accepts, declines, opens and closes the link (see [What each popup does](#what-each-popup-does)). Every link change, request, acceptance and decline is in `hashi audit`, the dashboard's as `dashboard`.

On a friend's machine, `hashi request` asks from a terminal:

```bash
hashi request 'https://host/ask-access/hashi_ask_...' --name Sam --message "For the docs" --agents claude
hashi request status            # checks each pending request; accepted ones are connected
```

It accepts the same links as `hashi connect` (`https://`, or `http://` for loopback), keeps each pickup secret in `~/.hashi/pending-requests.json` (readable only by you) and, once a request is accepted, redeems the invite and saves the remote exactly as `hashi connect` does (`--remote-name` picks its name). Declined, expired and collected requests are dropped from the file. `--name` defaults to your login name.

### Remote accounts

A bridge you connected to can also be one of your own accounts, so the access a friend shares joins your account lists, projects, failover and strategies:

```bash
hashi account add claude bob-claude --remote bob                     # Claude Code on the remote saved as "bob"
hashi account add codex bob-codex --remote bob --remote-agent codex  # --remote-agent: the agent on their bridge (default: the same)
hashi token update hashi_1a2b3c4d --account claude=work,bob-claude
hashi account list                                                   # KIND shows "remote via bob"
hashi account usage                                                  # "via bob" or "via bob, shared", with source remote
```

- `--remote` names a remote from `hashi remote list`. Adding the account checks the bridge's `/v1/status`: one that reports this Hashi's own instance id is refused, and an unreachable one is added with a warning (runs check again, see below). It prints a reminder that the friend running that bridge sees every prompt sent through the account and every answer, as their claim page told you. The remote's token stays in `~/.hashi/remotes.json`; the database keeps only the remote's name and the instance id the bridge reported. `hashi remote remove` (and removing a remote in the dashboard) switches off every account that used it, with the reason in `hashi account list`, so a new remote saved later under the same name never receives their prompts. Each forward first checks that the bridge still reports the instance id recorded when the account was added; a different one switches the account off, and the prompt runs on the next account. To point an account at a new bridge, remove it and add it again.
- A run sends the prompt to the remote's `POST /v1/ask` with the remote's token and long-polls it, at most 30 seconds at a time, until it finishes. The run timeout (`--timeout`) applies, and a timeout or a cancel (`DELETE /v1/ask/{id}`, revoking the token) cancels the request on the remote bridge too, best effort. The answer, its tokens and its cost come from the remote, and the cost counts against your token's budget like a local run's.
- What the remote says decides what happens to the account:

| The remote answers | The account | The prompt |
|---|---|---|
| `limit_reached`, `too_many_pending`, `rate_limited`, or every account behind the token is at its limit | limited until `resetAt` (or `--account-cooldown`) | runs on the next account |
| `token_paused`, `unauthorized` (revoked or expired), `forbidden`, or the bridge is this Hashi | disabled, with the reason in `hashi account list` and `disabledReason` in `GET /v1/accounts` | runs on the next account |
| no answer (a network error, a `5xx`) | unchanged | runs on the next account |
| the run failed there | unchanged | fails with the remote's error |

  `hashi account enable` switches a disabled remote account back on and clears its reason.
- **Sessions.** A stateful conversation on a remote account is the remote's: the remote token's own session mode decides whether it continues there. Hashi does not carry a conversation across accounts.
- **Usage.** While the server runs, each enabled remote account is read on the usage cadence (every five minutes with jitter, and about a minute after each run) with `GET /v1/me` on the remote. When the friend shares usage (`--share-usage` on their side), the account gets one `via <remote>` window with the headroom left on their accounts and its reset, so `most-left`, `soonest-reset` and `--rotate-at` treat it like a local account. The remote token's own caps (`dailyRequests`, `monthlyRequests`, `dailyBudgetUsd`, `monthlyBudgetUsd`) are kept as windows too, and when one runs out the account counts as limited until it resets. `POST /v1/accounts/{agent}/{name}/refresh` reads one now.
- **Loops.** A forwarded prompt carries `X-Hashi-Hops` (one more per bridge) and `X-Hashi-From` (this Hashi's instance id). A bridge refuses a prompt that has already been forwarded through more than 2 bridges, or one that it sent itself, and never forwards a prompt that came through 2 already.
- People you share with never see that an account is remote: their answers and errors name no bridge.

**Sharing usage with the people you share with.** `--share-usage` on `hashi token create` and `hashi share` (or `hashi token update <id> --share-usage true|false`, `shareUsage` in the API) lets that token see, in `/v1/me` and on its `/me` page, how much quota is left for each of its agents: the headroom of the best account serving it, the next reset and the state. Account names, the number of accounts and the windows are never included. The claim page says "The bridge owner lets you see how much quota is left". Off by default.

## Dashboard keys

Run `hashi` in a terminal and the dashboard takes over the screen. When stdout is not a terminal, or with `--headless`, Hashi prints plain log lines instead.

Nearly everything the CLI does can be done from the dashboard, through the same library code. The two exceptions are `hashi serve` (the dashboard is the running server, and its flags apply only at start) and `hashi uninstall`. A test walks the command tree and fails when a new subcommand has no place in the dashboard.

| Key | Action |
|---|---|
| `1` `2` `3` `4` `5` | Overview, Requests, Tokens, Logs, Commands |
| `Tab` `Shift-Tab`, `→` `←`, `l` `h` | Next / previous view |
| `↑` `↓` / `j` `k` | Move the selection |
| `PgUp` `PgDn` / `J` `K` | Scroll the request detail |
| `Enter` | Run the selected row (Commands view) |
| `a` | Ask an agent: the prompt popup (any view) |
| `n` / `d` | Create a token (Tokens and Commands views) / revoke one (Tokens view) |
| `d` | Details of the selected row: what it is, how it works, what to know and the same command from a terminal (Commands view). In it, `↑` `↓` scroll, `←` `→` step to the other rows and `Enter` runs it |
| `e` | Edit the selected token: name, note, expiry, limits, accounts and project (Tokens view) |
| `s` | Share: create an invite link (Tokens and Commands views) |
| `p` | Pause or resume the selected token |
| `i` / `x` | Switch between tokens and pending invites / cancel the selected invite (Tokens view) |
| `x` | Cancel the selected queued or running request, after confirmation (Requests view). Audited as `dashboard` |
| `c` | Copy the API URL, or the token or invite link being shown |
| `t` | Go public: start a Cloudflare quick tunnel on the running server. Without `cloudflared`, opens its install popup; with Tailscale public, asks to switch |
| `r` | Refresh |
| `?` | All key bindings |
| `Esc` | Close a popup |
| `q` | Quit and stop the bridge. Asks first while requests are in flight |
| `Ctrl-C` | Quit immediately |

No two actions in one view share a key. Forms move between fields with `↑` `↓` or `Tab`, change a choice with `←` `→` or space, save with `Enter` and cancel with `Esc`; a field that fails shows why next to it. Keys and other secrets typed into a form are masked and never reach the log.

### Commands view

Tab `5` lists everything the owner can do, grouped, one row each with its key (or `enter`), what it does, its state right now and the command that does the same from a terminal. `d` opens the selected row's details: what it is, how it works step by step, what to know before using it, and how to run it here and from a terminal:

| Group | Rows | Same from a terminal |
|---|---|---|
| Go public | Cloudflare quick tunnel (`t`), Tailscale serve, Tailscale funnel, stop going public | `hashi serve --tunnel`, `--tailscale serve`, `--tailscale funnel` |
| Share | new invite (`s`), new token (`n`), access requests | `hashi share`, `hashi token create`, `hashi requests list` |
| Ask | ask an agent (`a`) | `hashi ask`, `hashi ask --remote` |
| Manage | accounts, projects, bridges I use, connect to a bridge | `hashi account`, `hashi project`, `hashi remote`, `hashi connect` |
| Server | port and bind address, copy the API URL (`c`) | `hashi serve --port --bind` |
| Install | cloudflared, tailscale | `hashi install cloudflared\|tailscale` |
| Maintenance | check for updates, install the update, doctor, diagnostic report, audit log | `hashi update [--check]`, `hashi doctor`, `hashi report`, `hashi audit` |
| Help | copy guide for an LLM (copies the guide and says how many lines), all key bindings (`?`) | `hashi llm`, `hashi --help` |

The tab label shows how many requests for access are waiting, as `Commands ·2`. It updates when a request arrives and with the regular refresh.

States include "live at <url>", "starting", "approve at <url>", "not installed" and "signed out". In an install popup, `enter` runs the command with the terminal attached and brings the dashboard back afterwards, `c` copies it and `esc` cancels. Ctrl-C while it runs goes to the install, not to Hashi. Signing an account in and installing an update step aside the same way.

### What each popup does

| Popup | Keys | Notes |
|---|---|---|
| Ask | `Tab` field, `←` `→` change, `Enter` new line in the prompt, `Ctrl-S` send | Choose this Hashi or a saved bridge, the agent, and (here) the account. A local prompt goes through the normal queue as the oldest active admin token, so limits and the queue apply and it shows in Requests, where its answer appears in the detail. Picking an account runs that prompt on it only. A bridge's answer opens in its own popup |
| Edit token | `↑` `↓` field, `←` `→` project, `Enter` save | Expiry takes days from now or `never`; empty keeps it. Empty limits mean none. Uses the same update as `hashi token update` and `PATCH /v1/tokens/{id}` |
| Accounts | `a` add, `l` sign in again, `d` disable, `e` enable, `x` remove | Adding a login account steps aside for the agent's own sign-in, as `hashi account add` does. A key account takes the key in a masked field and stores it owner-only |
| Access requests | `a` accept, `d` decline, `o` open link, `x` close link, `s` show all | Pending requests, newest first, with what each asks for; `s` adds decided and expired ones, as `hashi requests list --all`. Accept opens a form prefilled as `hashi requests accept` would fill it (for a "more" request, next to the token's access now): `↑` `↓` field, type to edit, `←` `→` the invite's validity, `Enter` accept. Decline takes an optional reason the requester sees. Open makes a link with the defaults of `hashi requests open`, closing any open one, and shows it once with a QR code when there is room: `c` copies it, `t` goes public |
| Projects | `a` add, `e` edit, `x` remove | The same checks as `hashi project add` and `update`, with the account strategy (`←` `→`: server default, in-order, most-left, soonest-reset) and rotate at % (50 to 99, empty for the server default). Removing a project with bound tokens puts them back on their own workspace; its folder is never touched |
| Bridges I use | `c` connect, `a` ask it, `x` forget, `r` request status | Names and URLs only, never tokens. Connect takes a pasted invite link and saves it as `hashi connect` does. Below, the requests for access this machine sent: `r` checks them as `hashi request status` does, and an accepted one is saved as a bridge |
| Audit log | `↑` `↓`, `PgUp` `PgDn` | The last 500 entries, newest first |
| Doctor | `u` check for updates, `r` recheck | Agents with versions, cloudflared, Tailscale and its sign-in state, accounts, the update state, the home and the resource guard |
| Diagnostic report | `←` `→` change, `Enter` write | `include prompts` is off by default. Saves in the current folder (like `hashi report`) or in `~/.hashi/reports/`, owner-only, and shows the path with `c` to copy it |
| Install the update | `y` / `n` | Steps aside for `hashi update`, then says to quit and start Hashi again |
| Port and bind address | `↑` `↓` field, `←` `→` change, `Enter` move | See below |

The invite popup also shows the link as a QR code when the terminal has room, and asks for a larger one otherwise.

### Moving the server

The port and bind address row moves a running server without stopping it. Choose a port (1 to 65535) and a bind address: `127.0.0.1` (this machine), `0.0.0.0` or `::` (all interfaces), or a typed IP such as a Tailscale address.

1. The new address is bound first. If that fails (the port is in use, the address is not on this machine, permission denied), the form says so next to the field and the server keeps serving where it was.
2. The server serves on the new address with the same TLS settings, connection cap and limits, and the URL in the header changes.
3. The old address stops taking connections, finishes its open requests within the usual 10 second grace period, and closes.

Queued and running prompts carry on: they live in the queue, not the listener. A Cloudflare quick tunnel or a Tailscale route that is up is restarted on the new port. A named tunnel cannot be retargeted by Hashi: change the port of its hostname in the Cloudflare dashboard too. A bind outside loopback without TLS asks first, with the warning `hashi serve` prints.

### settings.json

With "keep for next start" on (the default), the move is saved in `~/.hashi/settings.json`, readable only by you:

```json
{
  "port": 9000,
  "bind": "127.0.0.1"
}
```

The same file keeps `dangerousCommands` (the skip-permissions command words, see [accounts](#accounts)) and `trackOwnUse` (see [your own usage](#your-own-usage)).

At startup each value comes from, in order: its flag (`--port`, `--bind`), its environment variable (`HASHI_PORT`, `HASHI_BIND`), `settings.json`, then the default (`7878`, `127.0.0.1`). When a flag or variable is set, the form says it wins over the saved value at the next start. A file that cannot be read, or that saves port `0`, is ignored with a warning in the log. While the server listens outside loopback, however that was chosen, the dashboard header shows `! exposed, no TLS` (or `! exposed, HTTPS`) next to the local URL. `hashi uninstall` counts `settings.json` and `reports/` as Hashi's own.

Running requests count up their elapsed time, and every status pairs a symbol with its colour (`✓` done, `✗` failed, `◌` queued, a spinner for running). Body text uses your terminal's own foreground colour, so light and dark themes both stay readable, and `HASHI_REDUCED_MOTION=1` freezes the animation.

## Installer options

| Variable | Effect |
|---|---|
| `HASHI_VERSION=v0.4.9` | Install a specific release instead of the latest |
| `HASHI_INSTALL_DIR=/some/dir` | Install somewhere else |
| `HASHI_NO_DOCTOR=1` | Skip the `hashi doctor` check at the end |
| `HASHI_CONNECT='<invite link>'` | After installing, run `hashi connect -- <link>` instead of `hashi doctor`. Only a link of the shape the claim page builds (`https://<host>[:port]/claim/hashi_inv_<hex>`, or `http://` on loopback) is accepted; anything else stops the installer before it downloads. It fails with a clear message if the link is used up or expired |

```bash
curl -fsSL https://raw.githubusercontent.com/sidharthpunathil/hashi/main/install.sh | HASHI_VERSION=v0.4.9 sh
```

```powershell
$env:HASHI_VERSION = "v0.4.9"; irm https://raw.githubusercontent.com/sidharthpunathil/hashi/main/install.ps1 | iex
```

The claim page builds the one-command setup for an invited person from its own link:

```bash
curl -fsSL https://raw.githubusercontent.com/sidharthpunathil/hashi/main/install.sh | HASHI_CONNECT='https://host/claim/hashi_inv_...' sh
```

```powershell
$env:HASHI_CONNECT='https://host/claim/hashi_inv_...'; irm https://raw.githubusercontent.com/sidharthpunathil/hashi/main/install.ps1 | iex
```

## Reporting a bug

```bash
hashi report                     # writes hashi-report-<time>.md in this directory
hashi report --stdout            # print it instead
hashi report --include-prompts   # add the first 500 characters of failed prompts
```

The report holds the version, OS, agent and cloudflared detection, `HASHI_*` settings, database counts, the last 20 failed requests, the last 200 log lines and any crash file. Tokens, invite codes, provider keys and your home directory are redacted, and prompts are left out unless you ask for them. Nothing is uploaded: the command prints a link to a prefilled GitHub issue, and you attach the file yourself after reading it.

If Hashi crashes, it saves `~/.hashi/logs/crash-<time>.txt` and the next report includes it. API errors with status 500 carry an `errorId` that matches a line in the log; quote it in the issue.
