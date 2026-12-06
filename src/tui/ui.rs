//! Rendering (the "View" of TEA). Pure functions of [`App`].

use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Margin, Offset, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{
    Block, BorderType, Cell, Clear, HighlightSpacing, Padding, Paragraph, Row, Scrollbar,
    ScrollbarOrientation, ScrollbarState, Shadow, Sparkline, Table, TableState, Tabs, Wrap,
};

use super::app::{
    Action, App, FeedItem, Popup, ShareForm, Tab, TokenForm, TokensFocus, TunnelState,
};
use super::one_line;
use super::theme::{self as t, Rgb};
use crate::agent::AgentKind;
use crate::guard::HoldReason;
use crate::install::Helper;
use crate::store::{Request, RequestStatus};
use crate::tailscale::Mode;
use crate::token::{Role, SessionMode, Token, TokenStatus};
use crate::util::{human_age, human_bytes, human_duration, truncate};

pub(super) const PANEL: Rgb = Rgb(22, 16, 42);
pub(super) const SELECT: Rgb = Rgb(46, 32, 92);
pub(super) const TEXT: Rgb = Rgb(232, 228, 245);

/// Draws the whole UI.
pub fn render(app: &mut App, frame: &mut Frame) {
    app.prepare_frame();
    let area = frame.area();
    let roomy = area.height >= 32 && area.width >= 100;
    let header_h = if roomy { 8 } else { 1 };

    let [header, tabs, body, footer] = Layout::vertical([
        Constraint::Length(header_h),
        Constraint::Length(2),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(area);

    if roomy {
        render_header(app, frame, header);
    } else {
        render_compact_header(app, frame, header);
    }
    render_tabs(app, frame, tabs);
    let body = body.inner(Margin::new(1, 0));
    match app.tab {
        Tab::Overview => render_overview(app, frame, body),
        Tab::Requests => render_requests(app, frame, body),
        Tab::Tokens => render_tokens(app, frame, body),
        Tab::Logs => render_logs(app, frame, body),
        Tab::Commands => render_commands(app, frame, body),
    }
    render_footer(app, frame, footer);

    // Borrowed, not cloned: a form can hold a typed key.
    if let Some(popup) = app.popup.as_ref() {
        render_popup(app, frame, popup);
    }
    scrub(frame.buffer_mut());
}

/// Drops control and format characters (bidi controls, zero-width spaces)
/// from every cell, so nothing a prompt, a name or a remote's answer holds
/// can reorder or hide text on the owner's terminal, whichever widget drew
/// it. Cells are checked for being plain ASCII first, which almost all are.
pub fn scrub(buf: &mut ratatui::buffer::Buffer) {
    for cell in &mut buf.content {
        let sym = cell.symbol();
        if sym.bytes().all(|b| (0x20..0x7f).contains(&b))
            || !crate::diagnostics::needs_display_cleaning(sym)
        {
            continue;
        }
        let clean = crate::diagnostics::display_line(sym);
        if clean.is_empty() {
            cell.set_symbol(" ");
        } else {
            cell.set_symbol(&clean);
        }
    }
}

// ── chrome ─────────────────────────────────────────────────────────────────

/// Columns the brand text beside the logo needs to stay whole.
const BRAND_W: u16 = 36;

fn render_header(app: &App, frame: &mut Frame, area: Rect) {
    let logo_w = u16::try_from(t::LOGO_W).unwrap_or(30) + 2;
    // The logo goes first when the brand and status would collide.
    let show_logo = area.width >= 2 + logo_w + 2 + BRAND_W + 2 + 52;
    let [logo, _, brand, _, status] = Layout::horizontal([
        Constraint::Length(if show_logo { logo_w } else { 0 }),
        Constraint::Length(if show_logo { 2 } else { 0 }),
        Constraint::Fill(1),
        Constraint::Length(2),
        Constraint::Length(52),
    ])
    .areas(area.inner(Margin::new(1, 0)));

    if show_logo {
        frame.render_widget(Paragraph::new(t::logo()), logo);
        // Sparkle twinkles above the right pillar, like the logo.
        let (glyph, color) = t::sparkle(app.tick);
        let spark = Rect {
            x: logo.x + 25,
            y: logo.y + 1,
            width: 1,
            height: 1,
        };
        frame.render_widget(Paragraph::new(Span::styled(glyph, t::bold(color))), spark);
    }

    let mut lines = vec![Line::raw("")];
    for row in t::WORDMARK {
        lines.push(Line::from(t::gradient(
            row,
            t::VIOLET,
            t::PINK,
            Modifier::BOLD,
        )));
    }
    lines.push(Line::from(vec![
        Span::styled(
            "the bridge",
            t::bold(t::PURPLE).add_modifier(Modifier::ITALIC),
        ),
        Span::styled("  to your coding agents", t::muted()),
    ]));
    lines.push(Line::raw(""));
    let shown = app.shown_agents();
    let mut brand_line = Vec::new();
    for (i, agent) in shown.iter().take(3).enumerate() {
        if i > 0 {
            brand_line.push(Span::styled("  ⇄  ", t::fg(t::DUSK)));
        }
        brand_line.push(Span::styled(
            format!("{} ", t::agent_glyph(*agent)),
            t::fg(t::agent_color(*agent)),
        ));
        brand_line.push(Span::styled(agent.display_name(), plain()));
    }
    if shown.len() > 3 {
        brand_line.push(Span::styled(
            format!("  +{} more", shown.len() - 3),
            t::muted(),
        ));
    }
    brand_line.push(Span::styled(
        format!("   v{}", env!("CARGO_PKG_VERSION")),
        t::muted(),
    ));
    lines.push(Line::from(brand_line));
    // Its own line, so a long agent list never pushes it out of view.
    let tag = update_tag(app);
    if !tag.is_empty() {
        lines.push(Line::from(tag));
    }
    frame.render_widget(Paragraph::new(lines), brand);

    frame.render_widget(Paragraph::new(status_lines(app)), status);
}

/// The "update vX.Y.Z: hashi update" tag, when a newer release exists.
fn update_tag(app: &App) -> Vec<Span<'static>> {
    match &app.update {
        Some(version) => vec![
            Span::styled(format!("↑ update v{version}"), t::fg(t::ORCHID)),
            Span::styled(": hashi update", t::muted()),
        ],
        None => Vec::new(),
    }
}

fn status_lines(app: &App) -> Vec<Line<'static>> {
    let rt = &app.state.runtime;
    let uptime = human_duration(Duration::from_secs(rt.started.elapsed().as_secs()));
    let pulse = if (app.tick / 6).is_multiple_of(2) {
        "●"
    } else {
        "○"
    };
    let configured = rt.public_url();
    let public = match &app.tunnel {
        TunnelState::Off | TunnelState::Down(_) if configured.is_some() => Span::styled(
            configured.unwrap_or_default(),
            t::bold(t::PINK).add_modifier(Modifier::UNDERLINED),
        ),
        TunnelState::Off => Span::styled("off  (press t to go public)", t::muted()),
        TunnelState::Starting => Span::styled(
            format!("{} starting tunnel…", t::spinner(app.tick)),
            t::fg(t::AMBER),
        ),
        TunnelState::Up(url) => Span::styled(
            url.clone(),
            t::bold(t::PINK).add_modifier(Modifier::UNDERLINED),
        ),
        TunnelState::Down(why) => Span::styled(truncate(why, 40), t::fg(t::ROSE)),
    };
    let via = app
        .tailscale_mode_up()
        .map(|m| Span::styled(format!("  tailscale {m}"), t::muted()))
        .unwrap_or_default();
    let mut agents = vec![Span::styled("agents  ", t::muted())];
    let shown = app.shown_agents();
    // Names for up to three agents; beyond that, glyphs keep the line short.
    let compact = shown.len() > 3;
    for info in rt.agents.iter().filter(|i| shown.contains(&i.agent)) {
        let (mark, style) = if info.available {
            ("✓", t::fg(t::MINT))
        } else {
            ("✗", t::fg(t::ROSE))
        };
        agents.push(Span::styled(
            format!("{} ", t::agent_glyph(info.agent)),
            t::fg(t::agent_color(info.agent)),
        ));
        if !compact {
            agents.push(Span::styled(format!("{} ", info.agent), plain()));
        }
        agents.push(Span::styled(format!("{mark}   "), style));
    }
    if agents.len() == 1 {
        agents.push(Span::styled(
            "✗ none found: see Doctor in 5 Commands",
            t::fg(t::ROSE),
        ));
    }
    vec![
        Line::raw(""),
        Line::from(vec![
            Span::styled(
                format!(" {pulse} LIVE "),
                Style::new()
                    .fg(t::INK.into())
                    .bg(t::MINT.into())
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!("  up {uptime}"), t::muted()),
        ]),
        Line::raw(""),
        Line::from(vec![
            Span::styled("local   ", t::muted()),
            Span::styled(rt.local_url(), plain()),
            Span::styled(
                rt.listen
                    .addr()
                    .and_then(|a| crate::settings::exposure_note(a.ip(), rt.listen.tls()))
                    .map(|n| format!("  {n}"))
                    .unwrap_or_default(),
                t::bold(t::ROSE),
            ),
        ]),
        Line::from(vec![Span::styled("public  ", t::muted()), public, via]),
        Line::from(agents),
    ]
}

fn render_compact_header(app: &App, frame: &mut Frame, area: Rect) {
    let (glyph, color) = t::sparkle(app.tick);
    let mut spans = vec![Span::styled(format!(" {glyph} "), t::bold(color))];
    spans.extend(t::gradient("hashi", t::VIOLET, t::PINK, Modifier::BOLD));
    spans.push(Span::styled(
        " the bridge   ",
        t::fg(t::PURPLE).add_modifier(Modifier::ITALIC),
    ));
    spans.push(Span::styled(
        " ● LIVE ",
        Style::new()
            .fg(t::INK.into())
            .bg(t::MINT.into())
            .add_modifier(Modifier::BOLD),
    ));
    spans.push(Span::styled(
        format!("  {}", app.state.runtime.base_url()),
        plain(),
    ));
    let tag = update_tag(app);
    if !tag.is_empty() {
        spans.push(Span::raw("   "));
        spans.extend(tag);
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_tabs(app: &App, frame: &mut Frame, area: Rect) {
    let titles: Vec<Line> = Tab::ALL
        .iter()
        .enumerate()
        .map(|(i, tab)| {
            let badge = match tab {
                Tab::Requests if app.stats.running + app.stats.queued > 0 => {
                    format!(" ·{}", app.stats.running + app.stats.queued)
                }
                Tab::Tokens => format!(" ·{}", app.tokens.len()),
                // Requests for access waiting for the owner.
                Tab::Commands => super::access::badge(app.access_pending)
                    .map(|n| format!(" ·{n}"))
                    .unwrap_or_default(),
                _ => String::new(),
            };
            Line::from(vec![
                Span::styled(format!("{} ", i + 1), t::fg(t::DUSK)),
                Span::raw(tab.title()),
                Span::styled(badge, t::fg(t::ORCHID)),
            ])
        })
        .collect();
    let tabs = Tabs::new(titles)
        .select(app.tab as usize)
        .style(t::muted())
        .highlight_style(t::bold(t::PINK).add_modifier(Modifier::UNDERLINED))
        .divider(Span::styled("  ", t::muted()))
        .padding(" ", " ")
        .block(
            Block::new()
                .borders(ratatui::widgets::Borders::BOTTOM)
                .border_style(t::border()),
        );
    frame.render_widget(tabs, area.inner(Margin::new(1, 0)));
}

/// The key hints in the footer of the current view.
#[must_use]
pub fn footer_keys(app: &App) -> &'static [(&'static str, &'static str)] {
    match app.tab {
        Tab::Overview => &[
            ("1-5", "views"),
            ("c", "copy url"),
            ("t", "go public"),
            ("a", "ask"),
            ("r", "refresh"),
            ("?", "help"),
            ("q", "quit"),
        ],
        Tab::Requests => &[
            ("↑↓", "select"),
            ("PgUp/PgDn", "scroll"),
            ("x", "cancel"),
            ("c", "copy url"),
            ("?", "help"),
            ("q", "quit"),
        ],
        Tab::Tokens if app.tokens_focus == TokensFocus::Invites => &[
            ("↑↓", "select"),
            ("x", "cancel invite"),
            ("i", "tokens"),
            ("s", "share"),
            ("?", "help"),
            ("q", "quit"),
        ],
        // No arrow hint: it would push revoke out of 80 columns.
        Tab::Tokens if !app.invites.is_empty() => &[
            ("n", "new"),
            ("e", "edit"),
            ("s", "share"),
            ("p", "pause"),
            ("d", "revoke"),
            ("i", "invites"),
            ("?", "help"),
            ("q", "quit"),
        ],
        Tab::Tokens => &[
            ("↑↓", "select"),
            ("n", "new"),
            ("e", "edit"),
            ("s", "share"),
            ("p", "pause"),
            ("d", "revoke"),
            ("?", "help"),
            ("q", "quit"),
        ],
        Tab::Logs => &[("1-5", "views"), ("a", "ask"), ("?", "help"), ("q", "quit")],
        Tab::Commands => &[
            ("↑↓", "select"),
            ("enter", "run"),
            ("d", "details"),
            ("t", "go public"),
            ("a", "ask"),
            ("1-5", "views"),
            ("?", "help"),
            ("q", "quit"),
        ],
    }
}

/// Columns one hint takes: the key chip, its label and a space after it.
fn hint_width(k: &str, label: &str) -> usize {
    Span::raw(k).width() + 2 + Span::raw(label).width() + 2
}

/// The hints that fit in `width` columns after a one-column margin, in
/// order. Hints are dropped whole from the end of the list, never cut, and
/// `?` and `q` stay last so help and quit are always on screen.
#[must_use]
pub fn fit_hints<'a>(keys: &[(&'a str, &'a str)], width: usize) -> Vec<(&'a str, &'a str)> {
    let pinned = |k: &str| matches!(k, "?" | "q");
    let tail: Vec<_> = keys.iter().copied().filter(|(k, _)| pinned(k)).collect();
    let mut used: usize = 1 + tail.iter().map(|(k, l)| hint_width(k, l)).sum::<usize>();
    if used > width {
        // Too narrow even for help and quit: what fits from the start.
        let mut used = 1;
        return keys
            .iter()
            .copied()
            .take_while(|(k, l)| {
                used += hint_width(k, l);
                used <= width
            })
            .collect();
    }
    let mut out = Vec::new();
    for (k, l) in keys.iter().copied().filter(|(k, _)| !pinned(k)) {
        used += hint_width(k, l);
        if used > width {
            break;
        }
        out.push((k, l));
    }
    out.extend(tail);
    out
}

fn render_footer(app: &App, frame: &mut Frame, area: Rect) {
    // A toast takes the right of the footer only while it shows.
    let toast = app.toast.as_ref().map(|(msg, _)| {
        Line::from(vec![
            Span::styled("✦ ", t::fg(t::SPARK)),
            Span::styled(msg.clone(), t::fg(t::PINK)),
        ])
    });
    let toast_w = toast.as_ref().map_or(0, |l| {
        u16::try_from(l.width() + 2)
            .unwrap_or(u16::MAX)
            .min(area.width / 2)
    });
    let [left, right] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(toast_w)]).areas(area);
    let mut spans = vec![Span::raw(" ")];
    for (k, label) in fit_hints(footer_keys(app), usize::from(left.width)) {
        spans.push(Span::styled(
            format!(" {k} "),
            Style::new()
                .fg(TEXT.into())
                .bg(SELECT.into())
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(format!(" {label} "), t::muted()));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), left);
    if let Some(line) = toast {
        frame.render_widget(
            Paragraph::new(line).alignment(Alignment::Right),
            right.inner(Margin::new(1, 0)),
        );
    }
}

fn panel<'a>(title: &'a str, accent: Rgb) -> Block<'a> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(t::border())
        .title(Line::from(vec![
            Span::styled(" ", t::border()),
            Span::styled(title, t::bold(accent)),
            Span::styled(" ", t::border()),
        ]))
        .padding(Padding::horizontal(1))
}

// ── overview ───────────────────────────────────────────────────────────────

fn render_overview(app: &App, frame: &mut Frame, area: Rect) {
    let shown = app.shown_agents();
    // Up to three cards per row; a second row when more agents are installed.
    let rows = shown.len().div_ceil(3).max(1);
    let card_h: u16 = if rows == 1 { 9 } else { 7 };
    let rows_u16 = u16::try_from(rows).unwrap_or(1);
    let [tiles, memory, agents, bottom] = Layout::vertical([
        Constraint::Length(4),
        Constraint::Length(1),
        Constraint::Length(card_h * rows_u16),
        Constraint::Fill(1),
    ])
    .areas(area);

    render_tiles(app, frame, tiles);
    frame.render_widget(
        Paragraph::new(memory_line(app, usize::from(memory.width))),
        memory,
    );

    let per_row = shown.len().div_ceil(rows).max(1);
    let row_areas = Layout::vertical(vec![Constraint::Length(card_h); rows]).split(agents);
    for (row, chunk) in shown.chunks(per_row).enumerate() {
        let Some(row_area) = row_areas.get(row) else {
            break;
        };
        let cells = Layout::horizontal(vec![Constraint::Fill(1); chunk.len()])
            .spacing(1)
            .split(*row_area);
        for (agent, cell) in chunk.iter().zip(cells.iter()) {
            render_agent(app, frame, *cell, *agent);
        }
    }

    let [throughput, activity] =
        Layout::horizontal([Constraint::Percentage(40), Constraint::Fill(1)])
            .spacing(1)
            .areas(bottom);
    render_throughput(app, frame, throughput);
    render_activity(app, frame, activity);
}

fn render_tiles(app: &App, frame: &mut Frame, area: Rect) {
    let s = app.stats;
    let finished = s.completed + s.failed;
    let rate = if finished == 0 {
        "-".to_owned()
    } else {
        format!("{:.0}%", pct(s.completed, finished))
    };
    let mut lat: Vec<u64> = AgentKind::ALL
        .iter()
        .flat_map(|a| app.latencies(*a, 100))
        .collect();
    lat.sort_unstable();
    let avg = if lat.is_empty() {
        "-".to_owned()
    } else {
        human_duration(Duration::from_millis(
            lat.iter().sum::<u64>() / lat.len() as u64,
        ))
    };
    let p95 = lat
        .get((lat.len() * 95 / 100).min(lat.len().saturating_sub(1)))
        .map_or_else(
            || "-".to_owned(),
            |v| human_duration(Duration::from_millis(*v)),
        );

    let tiles = [
        (
            "requests",
            s.total.to_string(),
            format!("{} token{}", s.tokens, if s.tokens == 1 { "" } else { "s" }),
            t::VIOLET,
        ),
        (
            "in flight",
            s.running.to_string(),
            format!("{} queued", s.queued),
            t::AMBER,
        ),
        ("success", rate, format!("{} failed", s.failed), t::MINT),
        ("avg latency", avg, format!("p95 {p95}"), t::PINK),
    ];
    let areas = Layout::horizontal([Constraint::Fill(1); 4])
        .spacing(1)
        .split(area);
    for ((label, value, sub, color), area) in tiles.into_iter().zip(areas.iter()) {
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(t::border())
            .title(Span::styled(format!(" {label} "), t::muted()))
            .padding(Padding::horizontal(1));
        let text = vec![
            Line::from(Span::styled(value, t::bold(color))),
            Line::from(Span::styled(sub, t::muted())),
        ];
        frame.render_widget(Paragraph::new(text).block(block), *area);
    }
}

/// One line: a memory gauge, used / total, run slots and why work is held.
fn memory_line(app: &App, width: usize) -> Line<'static> {
    let r = &app.resources;
    let mut spans = vec![Span::styled(" memory ", t::muted())];
    match (r.memory_total, r.memory_available) {
        (Some(total), Some(avail)) if total > 0 => {
            let used = total.saturating_sub(avail);
            let bar = if width >= 100 { 20 } else { 10 };
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss
            )]
            let filled = ((used as f64 / total as f64) * bar as f64).round() as usize;
            let filled = filled.min(bar);
            let color = if r.held == Some(HoldReason::Memory) || avail <= r.reserve {
                t::ROSE
            } else if avail <= r.reserve.saturating_mul(3) / 2 {
                t::AMBER
            } else {
                t::MINT
            };
            spans.push(Span::styled("━".repeat(filled), t::fg(color)));
            spans.push(Span::styled("─".repeat(bar - filled), t::fg(t::DUSK)));
            spans.push(Span::styled(
                format!(" {} / {}", human_bytes(used), human_bytes(total)),
                plain(),
            ));
        }
        _ => spans.push(Span::styled("unknown", t::muted())),
    }
    spans.push(Span::styled("   running ", t::muted()));
    spans.push(Span::styled(
        format!("{}/{}", r.running, r.max_running),
        if r.max_running > 0 && r.running >= r.max_running {
            t::bold(t::AMBER)
        } else {
            strong()
        },
    ));
    spans.push(Span::styled(
        format!("   reserve {}", human_bytes(r.reserve)),
        t::muted(),
    ));
    if let Some(reason) = r.held {
        spans.push(Span::styled("   ", plain()));
        spans.push(Span::styled(format!("held: {reason}"), t::bold(t::ROSE)));
    }
    Line::from(spans)
}

fn render_agent(app: &App, frame: &mut Frame, area: Rect, agent: AgentKind) {
    let info = app.state.runtime.agents.iter().find(|a| a.agent == agent);
    let available = info.is_some_and(|i| i.available);
    let accent = t::agent_color(agent);
    let stats = app.agent_stats.get(&agent).copied().unwrap_or_default();

    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(t::fg(if available {
            accent.lerp(t::DUSK, 0.45)
        } else {
            t::DUSK
        }))
        .title(Line::from(vec![
            Span::styled(format!(" {} ", t::agent_glyph(agent)), t::bold(accent)),
            Span::styled(format!("{} ", agent.display_name()), t::bold(accent)),
        ]))
        .padding(Padding::horizontal(1));
    if let Some(v) = info.and_then(|i| i.version.clone()) {
        // "2.1.318 (Claude Code)" under a title that already says Claude Code.
        let shown = v
            .strip_suffix(&format!(" ({})", agent.display_name()))
            .unwrap_or(&v);
        block = block.title(
            Line::from(Span::styled(
                format!(" {} ", truncate(shown, 28)),
                t::muted(),
            ))
            .right_aligned(),
        );
        if crate::verified::newer_than_verified(agent, &v).is_some() {
            block = block.title_bottom(
                Line::from(Span::styled(" newer than verified ", t::fg(t::AMBER))).right_aligned(),
            );
        }
    }
    let lat = app.latencies(agent, 60);
    if !lat.is_empty() {
        // Says what the bars below are.
        block = block.title_bottom(Line::from(Span::styled(" run times ", t::muted())));
    }
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let [state, counts, timing, usage, login, spark] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(inner);
    // Who the plain command in a terminal signs in as (see `hashi switch`).
    if available && let Some(who) = app.plain_login(agent) {
        let mut spans = vec![Span::styled("signed in ", t::muted())];
        spans.extend(super::panels::login_spans(who));
        frame.render_widget(Paragraph::new(Line::from(spans)), login);
    }

    let state_line = if !available {
        Line::from(vec![
            Span::styled("○ ", t::fg(t::ROSE)),
            Span::styled(
                format!("not installed (`{}` missing)", agent.binary_name()),
                t::muted(),
            ),
        ])
    } else if stats.running > 0 {
        let phase = (app.tick % 24) as f32 / 24.0;
        let mut spans = vec![Span::styled(
            format!("{} ", t::spinner(app.tick)),
            t::bold(accent),
        )];
        let label = if stats.running == 1 {
            "thinking…".to_owned()
        } else {
            format!("thinking on {} prompts…", stats.running)
        };
        spans.extend(t::shimmer(&label, accent.lerp(t::DUSK, 0.2), phase));
        if let Some(ms) = app.running_for(agent) {
            spans.push(Span::styled(
                format!("  {}", human_duration(Duration::from_secs(ms / 1000))),
                t::muted(),
            ));
        }
        Line::from(spans)
    } else {
        Line::from(vec![
            Span::styled("● ", t::fg(t::MINT)),
            Span::styled("ready", plain()),
            Span::styled("  idle", t::muted()),
        ])
    };
    frame.render_widget(Paragraph::new(state_line), state);

    let counts_line = Line::from(vec![
        Span::styled(stats.completed.to_string(), strong()),
        Span::styled(" done   ", t::muted()),
        Span::styled(
            stats.failed.to_string(),
            if stats.failed > 0 {
                t::bold(t::ROSE)
            } else {
                strong()
            },
        ),
        Span::styled(" failed   ", t::muted()),
        Span::styled(
            stats.queued.to_string(),
            if stats.queued > 0 {
                t::bold(t::AMBER)
            } else {
                strong()
            },
        ),
        Span::styled(" queued", t::muted()),
    ]);
    frame.render_widget(Paragraph::new(counts_line), counts);
    // Accounts and headroom on their own line, so neither is cut off.
    let mut usage_line = Line::default();
    if let Some(n) = app.accounts.get(&agent).copied().filter(|n| *n > 0) {
        usage_line.spans.extend([
            Span::styled((n + 1).to_string(), strong()),
            Span::styled(" accounts", t::muted()),
        ]);
    }
    let headroom = super::usage::headroom_spans(&app.usage_snapshot(), agent, app.rotate_at());
    if !headroom.is_empty() {
        // The figure is the account with the most room, so say so.
        let gap = if usage_line.spans.is_empty() {
            ""
        } else {
            "   "
        };
        usage_line
            .spans
            .push(Span::styled(format!("{gap}best "), t::muted()));
        // headroom_spans leads with a gap meant to follow other text.
        usage_line.spans.extend(
            headroom
                .into_iter()
                .skip_while(|s| s.content.trim().is_empty()),
        );
    }
    frame.render_widget(Paragraph::new(usage_line), usage);

    let timing_line = match (lat.last(), lat.is_empty()) {
        (Some(last), false) => {
            let avg = lat.iter().sum::<u64>() / lat.len() as u64;
            Line::from(vec![
                Span::styled("avg ", t::muted()),
                Span::styled(human_duration(Duration::from_millis(avg)), plain()),
                Span::styled("   last ", t::muted()),
                Span::styled(human_duration(Duration::from_millis(*last)), plain()),
            ])
        }
        _ => Line::from(Span::styled("no runs yet", t::muted())),
    };
    frame.render_widget(Paragraph::new(timing_line), timing);

    if !lat.is_empty() {
        let width = usize::from(spark.width);
        let data: Vec<u64> = lat.iter().rev().take(width).rev().copied().collect();
        frame.render_widget(
            Sparkline::default()
                .data(&data)
                .style(t::fg(accent.lerp(t::DUSK, 0.25))),
            spark,
        );
    }
}

fn render_throughput(app: &App, frame: &mut Frame, area: Rect) {
    let block = panel("throughput", t::VIOLET).title_bottom(
        Line::from(Span::styled(" last 15 min · 15s buckets ", t::muted())).right_aligned(),
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let buckets = usize::from(inner.width).max(1);
    let data = app.throughput(Duration::from_secs(15), buckets.min(60));
    if data.iter().all(|v| *v == 0) {
        let hint = Paragraph::new(vec![
            Line::raw(""),
            Line::from(Span::styled("quiet so far", t::muted())).centered(),
        ]);
        frame.render_widget(hint, inner);
        return;
    }
    let peak = data.iter().copied().max().unwrap_or(1).max(4);
    frame.render_widget(
        Sparkline::default()
            .data(&data)
            .max(peak)
            .style(t::fg(t::ORCHID)),
        inner,
    );
}

fn feed_line(item: &FeedItem, width: usize) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{:>4} ", human_age(item.at)), t::muted()),
        Span::styled(format!("{} ", item.glyph), t::bold(item.color)),
        Span::styled(truncate(&item.text, width.saturating_sub(8)), plain()),
    ])
}

fn render_activity(app: &App, frame: &mut Frame, area: Rect) {
    let block = panel("activity", t::PINK);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if app.stats.total == 0 {
        frame.render_widget(
            Paragraph::new(quickstart(app)).wrap(Wrap { trim: false }),
            inner,
        );
        return;
    }
    let lines: Vec<Line> = app
        .feed
        .iter()
        .take(usize::from(inner.height))
        .map(|f| feed_line(f, usize::from(inner.width)))
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

fn quickstart(app: &App) -> Vec<Line<'static>> {
    let url = app.state.runtime.base_url();
    // Nothing can answer yet: say so first, and what to do about it.
    if !app.state.runtime.agents.iter().any(|a| a.available) {
        return vec![
            Line::from(vec![
                Span::styled("✗ ", t::bold(t::ROSE)),
                Span::styled("No coding agent found on PATH.", strong()),
            ]),
            Line::from(Span::styled(
                "Install Claude Code (claude) or Codex (codex), then restart hashi.",
                plain(),
            )),
            Line::from(vec![
                Span::styled("Doctor", t::bold(t::PINK)),
                Span::styled(", in ", t::muted()),
                Span::styled("5 Commands", t::bold(t::PINK)),
                Span::styled(", shows what is missing.", t::muted()),
            ]),
        ];
    }
    vec![
        Line::from(vec![
            Span::styled("Waiting for the first prompt. Press ", plain()),
            Span::styled("a", t::bold(t::PINK)),
            Span::styled(" to ask from here, or try:", plain()),
        ]),
        Line::raw(""),
        Line::from(vec![
            Span::styled("$ ", t::fg(t::DUSK)),
            Span::styled(format!("curl {url}/v1/ask \\"), t::fg(t::ORCHID)),
        ]),
        Line::from(Span::styled(
            "    -H \"Authorization: Bearer $HASHI_TOKEN\" \\",
            t::fg(t::ORCHID),
        )),
        Line::from(Span::styled(
            "    -d '{\"message\":\"hello\",\"agent\":\"claude\",\"wait\":60}'",
            t::fg(t::ORCHID),
        )),
        Line::raw(""),
        Line::from(vec![
            Span::styled("Create tokens in the ", t::muted()),
            Span::styled("3 Tokens", t::bold(t::PINK)),
            Span::styled(" view.", t::muted()),
        ]),
    ]
}

// ── requests ───────────────────────────────────────────────────────────────

fn status_span(status: RequestStatus, tick: u64) -> Span<'static> {
    match status {
        RequestStatus::Queued => Span::styled("◌", t::fg(t::MIST)),
        RequestStatus::Running => Span::styled(t::spinner(tick), t::bold(t::AMBER)),
        RequestStatus::Completed => Span::styled("✓", t::bold(t::MINT)),
        RequestStatus::Failed => Span::styled("✗", t::bold(t::ROSE)),
    }
}

fn render_requests(app: &mut App, frame: &mut Frame, area: Rect) {
    let [list, detail] = Layout::horizontal([Constraint::Percentage(56), Constraint::Fill(1)])
        .spacing(1)
        .areas(area);

    let header = Row::new(
        ["", "id", "agent", "token", "age", "took", "prompt"]
            .map(|h| Cell::from(h).style(t::bold(t::MIST))),
    )
    .bottom_margin(0);
    // Build only the rows that fit, so a long history of large prompts costs
    // the same per frame as a short one.
    let visible = usize::from(list.height.saturating_sub(3)).max(1);
    let selected = app.requests_table.selected();
    let offset = window_offset(
        app.requests_table.offset(),
        selected,
        visible,
        app.recent.len(),
    );
    *app.requests_table.offset_mut() = offset;
    let mut window =
        TableState::default().with_selected(selected.map(|s| s.saturating_sub(offset)));
    let rows: Vec<Row> = app
        .recent
        .iter()
        .skip(offset)
        .take(visible)
        .map(|r| {
            let took = elapsed_label(r);
            Row::new(vec![
                Cell::from(status_span(r.status, app.tick)),
                Cell::from(Span::styled(
                    r.id.get(..8).unwrap_or(&r.id).to_owned(),
                    t::fg(t::DUSK.lighten(0.3)),
                )),
                Cell::from(Span::styled(
                    format!("{} {}", t::agent_glyph(r.agent), r.agent),
                    t::fg(t::agent_color(r.agent)),
                )),
                Cell::from(Span::styled(
                    truncate(&one_line(&r.token_name), 12),
                    plain(),
                )),
                Cell::from(Span::styled(human_age(r.created_at), t::muted())),
                Cell::from(Span::styled(took, t::muted())),
                Cell::from(Span::styled(
                    one_line(head(&r.message, PROMPT_CELL_CHARS)),
                    plain(),
                )),
            ])
        })
        .collect();
    let empty = rows.is_empty();
    let table = Table::new(
        rows,
        [
            Constraint::Length(1),
            Constraint::Length(8),
            Constraint::Length(8),
            Constraint::Length(12),
            Constraint::Length(4),
            Constraint::Length(7),
            Constraint::Fill(1),
        ],
    )
    .header(header)
    .column_spacing(1)
    .row_highlight_style(
        Style::new()
            .fg(TEXT.into())
            .bg(SELECT.into())
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol(Span::styled("▌", t::fg(t::PINK)))
    .block(panel("requests", t::VIOLET));
    frame.render_stateful_widget(table, list, &mut window);
    if empty {
        let hint = Paragraph::new(vec![
            Line::from(Span::styled("No requests yet", strong())).centered(),
            Line::from(Span::styled(
                "Press a to ask an agent, or 1 for a curl example.",
                t::muted(),
            ))
            .centered(),
        ])
        .wrap(Wrap { trim: true });
        frame.render_widget(hint, list.inner(Margin::new(2, 3)));
    }

    render_detail(app, frame, detail);
}

/// How many characters of a prompt the requests table looks at. Wider than
/// any terminal, small enough that a page of 32 KB prompts stays cheap.
const PROMPT_CELL_CHARS: usize = 200;

/// The first `max` characters of `s`, cut on a char boundary.
fn head(s: &str, max: usize) -> &str {
    match s.char_indices().nth(max) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

/// First row to show so the selection stays in a viewport of `visible` rows.
fn window_offset(offset: usize, selected: Option<usize>, visible: usize, len: usize) -> usize {
    let mut offset = offset.min(len.saturating_sub(visible));
    if let Some(sel) = selected {
        if sel < offset {
            offset = sel;
        } else if sel >= offset + visible {
            offset = sel + 1 - visible;
        }
    }
    offset
}

/// What the detail pane's body depends on. The prompt never changes, so its
/// length stands in for it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DetailKey {
    id: String,
    status: RequestStatus,
    message: usize,
    response: Option<usize>,
    error: Option<usize>,
    completed_at: Option<i64>,
}

impl DetailKey {
    fn of(r: &Request) -> Self {
        Self {
            id: r.id.clone(),
            status: r.status,
            message: r.message.len(),
            response: r.response.as_ref().map(String::len),
            error: r.error.as_ref().map(String::len),
            completed_at: r.completed_at,
        }
    }
}

/// The selected request's prompt and answer as styled lines, with their
/// wrapped heights, kept until the selection, the request or the pane width
/// changes. Rebuilding them every frame was most of the dashboard's work.
#[derive(Debug, Default)]
pub struct DetailCache {
    key: Option<DetailKey>,
    body: Vec<Line<'static>>,
    width: usize,
    heights: Vec<usize>,
}

impl DetailCache {
    fn update(&mut self, r: &Request, width: usize) {
        let key = DetailKey::of(r);
        if self.key.as_ref() != Some(&key) {
            self.body = detail_body(r);
            self.key = Some(key);
            self.width = 0;
        }
        if self.width != width {
            self.heights = self.body.iter().map(|l| wrapped_height(l, width)).collect();
            self.width = width;
        }
    }
}

fn wrapped_height(line: &Line, width: usize) -> usize {
    line.width().max(1).div_ceil(width)
}

fn render_detail(app: &mut App, frame: &mut Frame, area: Rect) {
    let selected = app.requests_table.selected();
    // The list holds brief rows (prompt cut to 200 chars, no response); the
    // full request for the selection is loaded into `app.detail`. Borrow the
    // fields directly rather than cloning a response that can be megabytes.
    let brief = selected.and_then(|i| app.recent.get(i));
    let full = match (&app.detail, brief) {
        (Some(full), Some(b)) if full.id == b.id => Some(full),
        (_, b) => b,
    };
    let Some(r) = full else {
        let hint = Paragraph::new(Span::styled(
            "Select a request with ↑↓ to see its prompt and answer.",
            t::muted(),
        ))
        .wrap(Wrap { trim: true });
        frame.render_widget(hint.block(panel("detail", t::PINK)), area);
        return;
    };
    let title = format!("request {}", r.id.get(..8).unwrap_or(&r.id));
    let block = panel(&title, t::PINK);
    let inner = block.inner(area);
    let width = usize::from(inner.width.max(1));
    let head_lines = detail_head(r, app.tick);
    let cache = &mut app.detail_cache;
    cache.update(r, width);

    let head_heights: Vec<usize> = head_lines
        .iter()
        .map(|l| wrapped_height(l, width))
        .collect();
    let total = head_heights.iter().sum::<usize>() + cache.heights.iter().sum::<usize>();
    let total = u16::try_from(total).unwrap_or(u16::MAX);
    let max_scroll = total.saturating_sub(inner.height);
    let scroll = usize::from(app.detail_scroll.min(max_scroll));

    // Hand the paragraph only the lines around the viewport: skip whole lines
    // above it and let the paragraph scroll the remainder.
    let heights = || head_heights.iter().chain(cache.heights.iter()).copied();
    let mut skip_lines = 0;
    let mut skipped_rows = 0;
    for h in heights() {
        if skipped_rows + h > scroll {
            break;
        }
        skipped_rows += h;
        skip_lines += 1;
    }
    let residual = scroll - skipped_rows;
    // Twice the viewport, as the width estimate can undercount word wrapping.
    let budget = residual + 2 * usize::from(inner.height);
    let mut take = 0;
    let mut rows = 0;
    for h in heights().skip(skip_lines) {
        if rows >= budget {
            break;
        }
        rows += h;
        take += 1;
    }
    let lines: Vec<Line<'static>> = head_lines
        .iter()
        .chain(cache.body.iter())
        .skip(skip_lines)
        .take(take)
        .cloned()
        .collect();

    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .wrap(Wrap { trim: false })
            .scroll((u16::try_from(residual).unwrap_or(u16::MAX), 0))
            .block(block),
        area,
    );
    if max_scroll > 0 {
        let mut state = ScrollbarState::new(usize::from(max_scroll)).position(scroll);
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .style(t::fg(t::DUSK))
                .thumb_style(t::fg(t::ORCHID)),
            area.inner(Margin::new(0, 1)),
            &mut state,
        );
    }
}

/// Status, agent, timing and usage: small, and it changes with the clock.
fn detail_head(r: &Request, tick: u64) -> Vec<Line<'static>> {
    let kv = |k: &str, v: Span<'static>| {
        Line::from(vec![Span::styled(format!("{k:<8}"), t::muted()), v])
    };
    let mut lines = vec![
        kv("status", {
            let mut s = status_span(r.status, tick);
            s.content = format!("{} {}", s.content, r.status.as_str()).into();
            s
        }),
        kv(
            "agent",
            Span::styled(
                format!("{} {}", t::agent_glyph(r.agent), r.agent.display_name()),
                t::fg(t::agent_color(r.agent)),
            ),
        ),
        kv("token", Span::styled(r.token_name.clone(), plain())),
        kv(
            "project",
            Span::styled(
                r.project
                    .clone()
                    .unwrap_or_else(|| "none (own workspace)".to_owned()),
                plain(),
            ),
        ),
        kv(
            "account",
            Span::styled(
                r.account
                    .clone()
                    .unwrap_or_else(|| "not picked yet".to_owned()),
                plain(),
            ),
        ),
        kv(
            "model",
            Span::styled(
                r.model.clone().unwrap_or_else(|| "default".to_owned()),
                plain(),
            ),
        ),
        kv(
            "session",
            Span::styled(if r.stateful { "stateful" } else { "stateless" }, plain()),
        ),
        kv(
            "created",
            Span::styled(format!("{} ago", human_age(r.created_at)), plain()),
        ),
    ];
    match r.status {
        RequestStatus::Running => lines.push(kv(
            "running",
            Span::styled(format!("{} so far", elapsed_label(r)), t::fg(t::AMBER)),
        )),
        _ if r.duration_ms().is_some() => {
            lines.push(kv("took", Span::styled(elapsed_label(r), plain())));
        }
        _ => {}
    }
    if let Some(u) = r.usage {
        let mut s = format!("{} in · {} out", u.input_tokens, u.output_tokens);
        if let Some(c) = u.cost_usd {
            s.push_str(&format!(" · ${c:.4}"));
        }
        lines.push(kv("usage", Span::styled(s, plain())));
    }
    lines
}

/// The full prompt and the answer or error. Large, and fixed once the
/// request finishes.
fn detail_body(r: &Request) -> Vec<Line<'static>> {
    let rule = |label: &str| {
        Line::from(vec![
            Span::styled(format!("── {label} "), t::fg(t::ORCHID)),
            // Short, so it never wraps in a narrow detail panel.
            Span::styled("─".repeat(16), t::fg(t::DUSK)),
        ])
    };
    let mut lines = vec![Line::raw(""), rule("prompt")];
    lines.extend(
        r.message
            .lines()
            .map(|l| Line::from(Span::styled(l.to_owned(), plain()))),
    );
    lines.push(Line::raw(""));
    match (&r.response, &r.error) {
        (Some(resp), _) => {
            lines.push(rule("response"));
            lines.extend(
                resp.lines()
                    .map(|l| Line::from(Span::styled(l.to_owned(), plain()))),
            );
        }
        (None, Some(err)) => {
            lines.push(rule("error"));
            lines.extend(
                err.lines()
                    .map(|l| Line::from(Span::styled(l.to_owned(), t::fg(t::ROSE)))),
            );
        }
        (None, None) => lines.push(Line::from(Span::styled(
            "waiting for the agent…",
            t::muted(),
        ))),
    }
    lines
}

// ── tokens ─────────────────────────────────────────────────────────────────

fn render_tokens(app: &mut App, frame: &mut Frame, area: Rect) {
    if app.invites.is_empty() {
        render_token_table(app, frame, area);
        return;
    }
    let rows = u16::try_from(app.invites.len()).unwrap_or(u16::MAX).min(5);
    let [top, bottom] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(rows + 3)]).areas(area);
    render_token_table(app, frame, top);
    render_invites(app, frame, bottom);
}

/// Panel title that marks the focused table with a symbol as well as colour.
fn focus_panel(title: &str, focused: bool) -> Block<'_> {
    let (mark, accent) = if focused {
        ("▸ ", t::PINK)
    } else {
        ("  ", t::VIOLET)
    };
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(if focused {
            t::fg(t::PURPLE)
        } else {
            t::border()
        })
        .title(Line::from(vec![
            Span::styled(" ", t::border()),
            Span::styled(mark, t::bold(t::PINK)),
            Span::styled(title, t::bold(accent)),
            Span::styled(" ", t::border()),
        ]))
        .padding(Padding::horizontal(1))
}

fn token_status_span(tk: &Token, now: i64) -> Span<'static> {
    match tk.status(now) {
        TokenStatus::Active => Span::styled("● active", t::fg(t::MINT)),
        TokenStatus::Paused => Span::styled("‖ paused", t::bold(t::AMBER)),
        TokenStatus::Expired => Span::styled("○ expired", t::fg(t::ROSE)),
    }
}

fn today_span(app: &App, tk: &Token) -> Span<'static> {
    let used = app.usage.get(&tk.id).map_or(0, |u| u.today_requests);
    match tk.limits.daily_requests {
        Some(cap) => {
            let style = if used >= u64::from(cap) {
                t::bold(t::AMBER)
            } else {
                plain()
            };
            Span::styled(format!("{used}/{cap}"), style)
        }
        None => Span::styled(used.to_string(), plain()),
    }
}

/// Time until `ms` from now: `in 23h`, `in 6d`.
fn human_until(ms: i64) -> String {
    let secs = ((ms - crate::util::now_ms()) / 1000).max(0);
    match secs {
        0..60 => format!("in {secs}s"),
        60..3_600 => format!("in {}m", secs / 60),
        3_600..86_400 => format!("in {}h", secs / 3_600),
        _ => format!("in {}d", secs / 86_400),
    }
}

fn render_invites(app: &mut App, frame: &mut Frame, area: Rect) {
    let focused = app.tokens_focus == TokensFocus::Invites;
    let header =
        Row::new(["label", "expires", "created"].map(|h| Cell::from(h).style(t::bold(t::MIST))));
    let rows: Vec<Row> = app
        .invites
        .iter()
        .map(|inv| {
            Row::new(vec![
                Cell::from(Line::from(vec![
                    Span::styled("◌ ", t::fg(t::ORCHID)),
                    Span::styled(one_line(&inv.label), strong()),
                ])),
                Cell::from(Span::styled(human_until(inv.expires_at), plain())),
                Cell::from(Span::styled(
                    format!("{} ago", human_age(inv.created_at)),
                    t::muted(),
                )),
            ])
        })
        .collect();
    let mut table = Table::new(
        rows,
        [
            Constraint::Fill(1),
            Constraint::Length(10),
            Constraint::Length(10),
        ],
    )
    .header(header)
    .column_spacing(2)
    .block(
        focus_panel("pending invites", focused).title_bottom(
            Line::from(Span::styled(
                if focused {
                    " x cancel   i back to tokens "
                } else {
                    " i to select "
                },
                t::muted(),
            ))
            .right_aligned(),
        ),
    )
    .highlight_spacing(HighlightSpacing::Always);
    if focused {
        table = table
            .row_highlight_style(Style::new().bg(SELECT.into()))
            .highlight_symbol(Span::styled("▌", t::fg(t::PINK)));
        frame.render_stateful_widget(table, area, &mut app.invites_table);
    } else {
        frame.render_widget(table.highlight_symbol(" "), area);
    }
}

fn render_token_table(app: &mut App, frame: &mut Frame, area: Rect) {
    let now = crate::util::now_ms();
    let focused = app.tokens_focus == TokensFocus::Tokens;
    const WIDTHS: [u16; 10] = [0, 9, 9, 16, 7, 9, 6, 9, 10, 9];
    // On a narrow terminal the least needed columns go, so the name stays:
    // prefix, created, session, expires, last used, then role.
    let keep = fit_columns(
        &WIDTHS,
        12,
        2,
        &[3, 7, 5, 9, 8, 4],
        area.width.saturating_sub(5),
    );
    let header = Row::new(keep.iter().map(|&i| {
        Cell::from(
            [
                "name",
                "status",
                "req today",
                "prefix",
                "role",
                "session",
                "agents",
                "created",
                "last used",
                "expires",
            ][i],
        )
        .style(t::bold(t::MIST))
    }));
    // Build only the rows that fit, and read only their use.
    let visible = usize::from(area.height.saturating_sub(4)).max(1);
    let selected = app.tokens_table.selected();
    let offset = window_offset(
        app.tokens_table.offset(),
        selected,
        visible,
        app.tokens.len(),
    );
    *app.tokens_table.offset_mut() = offset;
    app.load_token_usage(offset..offset + visible);
    let mut window =
        TableState::default().with_selected(selected.map(|s| s.saturating_sub(offset)));
    let rows: Vec<Row> = app
        .tokens
        .iter()
        .skip(offset)
        .take(visible)
        .map(|tk| {
            let role = match tk.role {
                Role::Admin => Span::styled("★ admin", t::bold(t::ORCHID)),
                Role::User => Span::styled(" user ", plain()),
            };
            let mode = match tk.session_mode {
                SessionMode::Stateful => Span::styled("stateful", t::fg(t::PINK)),
                SessionMode::Stateless => Span::styled("stateless", t::muted()),
            };
            let agents: Vec<Span> = tk
                .agents
                .iter()
                .map(|a| {
                    Span::styled(
                        format!("{} ", t::agent_glyph(*a)),
                        t::fg(t::agent_color(*a)),
                    )
                })
                .collect();
            let expires = tk.expires_at.map_or_else(
                || "never".to_owned(),
                |e| {
                    let left = e - crate::util::now_ms();
                    if left <= 0 {
                        "expired".to_owned()
                    } else {
                        format!("in {}d", left / 86_400_000)
                    }
                },
            );
            let cells = [
                Cell::from(Span::styled(one_line(&tk.name), strong())),
                Cell::from(token_status_span(tk, now)),
                Cell::from(today_span(app, tk)),
                Cell::from(Span::styled(
                    format!("{}…", tk.prefix),
                    t::fg(t::DUSK.lighten(0.3)),
                )),
                Cell::from(role),
                Cell::from(mode),
                Cell::from(Line::from(agents)),
                Cell::from(Span::styled(
                    format!("{} ago", human_age(tk.created_at)),
                    t::muted(),
                )),
                Cell::from(Span::styled(
                    tk.last_used_at
                        .map_or_else(|| "never".to_owned(), |u| format!("{} ago", human_age(u))),
                    t::muted(),
                )),
                Cell::from(Span::styled(expires, t::muted())),
            ];
            Row::new(
                cells
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| keep.contains(i))
                    .map(|(_, c)| c),
            )
        })
        .collect();
    let table = Table::new(
        rows,
        keep.iter().map(|&i| match WIDTHS[i] {
            0 => Constraint::Fill(1),
            w => Constraint::Length(w),
        }),
    )
    .header(header.bottom_margin(1))
    .column_spacing(2)
    .row_highlight_style(if focused {
        Style::new().bg(SELECT.into())
    } else {
        Style::new()
    })
    .highlight_symbol(Span::styled(
        if focused { "▌" } else { " " },
        t::fg(t::PINK),
    ))
    .block({
        let mut block = focus_panel("tokens", focused && !app.invites.is_empty())
            .title_bottom(selected_accounts_line(app));
        // The note only where it cannot crowd the selection's line.
        if area.width >= 110 {
            block = block.title_bottom(
                Line::from(Span::styled(
                    " secrets are stored as SHA-256 hashes only ",
                    t::muted(),
                ))
                .right_aligned(),
            );
        }
        block
    });
    frame.render_stateful_widget(table, area, &mut window);
}

/// The selected token's accounts and project, for the foot of the tokens
/// panel.
fn selected_accounts_line(app: &App) -> Line<'static> {
    let Some(tk) = app.tokens_table.selected().and_then(|i| app.tokens.get(i)) else {
        return Line::raw("");
    };
    Line::from(vec![
        Span::styled(" accounts ", t::muted()),
        Span::styled(
            format!("{} ", crate::accounts::format_bindings(&tk.accounts)),
            plain(),
        ),
        Span::styled(" project ", t::muted()),
        Span::styled(
            format!("{} ", tk.project.as_deref().unwrap_or("none")),
            plain(),
        ),
    ])
    .left_aligned()
}

// ── logs ───────────────────────────────────────────────────────────────────

fn render_logs(app: &App, frame: &mut Frame, area: Rect) {
    let block = panel("event log", t::VIOLET);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [inner, hint] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(inner);
    frame.render_widget(
        Paragraph::new(Span::styled(
            "Something wrong? Run Diagnostic report in 5 Commands, or hashi report.",
            t::muted(),
        )),
        hint,
    );
    if app.feed.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled(
                "Events appear here as requests arrive and agents answer.",
                t::muted(),
            )),
            inner,
        );
        return;
    }
    let lines: Vec<Line> = app
        .feed
        .iter()
        .take(usize::from(inner.height))
        .map(|f| feed_line(f, usize::from(inner.width)))
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

// ── commands ───────────────────────────────────────────────────────────────

/// A route's state for its Commands row.
fn route_state(status: &crate::tunnel::Status, tick: u64, approval: Option<&str>) -> (String, Rgb) {
    use crate::tunnel::Status;
    match status {
        Status::Up(url) => (format!("live at {url}"), t::MINT),
        Status::Starting => match approval {
            Some(url) => (format!("approve at {url}"), t::AMBER),
            None => (format!("{} starting…", t::spinner(tick)), t::AMBER),
        },
        Status::Down(why) => (format!("failed: {}", one_line(why)), t::ROSE),
        Status::Off => ("off".to_owned(), TEXT),
    }
}

/// The current state shown on a Commands row.
fn action_state(app: &App, action: Action) -> (String, Rgb) {
    let rt = &app.state.runtime;
    let missing = |h: Helper| app.helper_path(h).is_none();
    match action {
        Action::Cloudflare => {
            let status = rt.tunnel.status();
            if status == crate::tunnel::Status::Off && missing(Helper::Cloudflared) {
                ("not installed".to_owned(), t::AMBER)
            } else {
                route_state(&status, app.tick, None)
            }
        }
        Action::TailscaleServe | Action::TailscaleFunnel => {
            let mode = if action == Action::TailscaleServe {
                Mode::Serve
            } else {
                Mode::Funnel
            };
            let status = rt.tailscale.status();
            let mine = rt.tailscale.mode() == Some(mode);
            if mine && status != crate::tunnel::Status::Off {
                return route_state(&status, app.tick, rt.tailscale.approval().as_deref());
            }
            if missing(Helper::Tailscale) {
                return ("not installed".to_owned(), t::AMBER);
            }
            match app.tailscale_backend() {
                Some(state) if state == "Running" => ("off, signed in".to_owned(), TEXT),
                Some(state) if state.starts_with("unknown") => ("off".to_owned(), TEXT),
                Some(state) => (format!("signed out ({state})"), t::AMBER),
                None => ("off".to_owned(), TEXT),
            }
        }
        Action::StopPublic => match crate::server::active_route(rt) {
            Some(route) => (format!("stops {}", route.label()), t::PINK),
            None => ("nothing is public".to_owned(), TEXT),
        },
        Action::NewInvite => match app.invites.len() {
            0 => ("no pending invites".to_owned(), TEXT),
            n => (format!("{n} pending"), TEXT),
        },
        Action::Pool => {
            let members = app.state.store.list_pool_members().map_or(0, |m| m.len());
            let open = app
                .state
                .store
                .pool_link()
                .ok()
                .flatten()
                .is_some_and(|l| l.is_open(crate::util::now_ms()));
            match (open, members) {
                (false, 0) => ("no pool".to_owned(), TEXT),
                (true, 0) => ("link open, nobody yet".to_owned(), TEXT),
                (o, n) => (
                    format!("{n} in the pool{}", if o { ", link open" } else { "" }),
                    TEXT,
                ),
            }
        }
        Action::ShareLogin => match app
            .tokens
            .iter()
            .filter(|t| t.login_account.is_some())
            .count()
        {
            0 => ("no logins shared".to_owned(), TEXT),
            1 => ("1 login shared".to_owned(), TEXT),
            n => (format!("{n} logins shared"), TEXT),
        },
        Action::NewToken => match app.tokens.len() {
            1 => ("1 token".to_owned(), TEXT),
            n => (format!("{n} tokens"), TEXT),
        },
        Action::InstallCloudflared | Action::InstallTailscale => {
            let helper = if action == Action::InstallCloudflared {
                Helper::Cloudflared
            } else {
                Helper::Tailscale
            };
            match app.helper_path(helper) {
                Some(path) => (format!("installed: {}", path.display()), t::MINT),
                None => ("not installed".to_owned(), t::AMBER),
            }
        }
        Action::CheckUpdate => match &app.update {
            Some(v) => (format!("v{v} available: run hashi update"), t::ORCHID),
            None => (format!("v{} running", env!("CARGO_PKG_VERSION")), TEXT),
        },
        Action::InstallUpdate => match &app.update {
            Some(v) => (format!("v{v} available"), t::ORCHID),
            None => ("installs the latest release, if newer".to_owned(), TEXT),
        },
        Action::AccessRequests => {
            let link = if app.link_open() {
                "link open"
            } else {
                "link closed"
            };
            match app.access_pending {
                0 => (format!("none pending, {link}"), TEXT),
                n => (format!("{n} pending, {link}"), t::ORCHID),
            }
        }
        Action::Ask => match app.owner_token() {
            Some(t) => (format!("sends as {}", t.name), TEXT),
            None => ("no active admin token".to_owned(), t::AMBER),
        },
        Action::Accounts => match app.cached_accounts().len() {
            0 => ("only the default logins".to_owned(), TEXT),
            1 => ("1 account".to_owned(), TEXT),
            n => (format!("{n} accounts"), TEXT),
        },
        Action::Groups => {
            let groups = app
                .home()
                .and_then(|h| crate::accounts::group::load(&h).ok())
                .unwrap_or_default();
            match groups.len() {
                0 => ("none yet".to_owned(), TEXT),
                1 => ("1 group".to_owned(), TEXT),
                n => (format!("{n} groups"), TEXT),
            }
        }
        Action::MyUsage => {
            if app.home().is_some_and(|h| crate::stats::enabled(&h)) {
                ("tracking on".to_owned(), TEXT)
            } else {
                ("off: t in the popup turns it on".to_owned(), t::MIST)
            }
        }
        Action::Projects => match app.cached_projects().len() {
            0 => ("none yet".to_owned(), TEXT),
            1 => ("1 project".to_owned(), TEXT),
            n => (format!("{n} projects"), TEXT),
        },
        Action::Bridges => match app.remote_count() {
            0 => ("none saved".to_owned(), TEXT),
            1 => ("1 saved".to_owned(), TEXT),
            n => (format!("{n} saved"), TEXT),
        },
        Action::Listen => (rt.local_url(), TEXT),
        Action::CopyUrl => (rt.base_url(), TEXT),
        Action::Connect
        | Action::Doctor
        | Action::Report
        | Action::Audit
        | Action::CopyGuide
        | Action::Help => (String::new(), TEXT),
    }
}

/// The CLI command that does the same thing, so the owner learns it.
#[must_use]
pub fn action_cli(app: &App, action: Action) -> String {
    let rt = &app.state.runtime;
    match action {
        Action::Cloudflare => "hashi serve --tunnel".to_owned(),
        Action::TailscaleServe => "hashi serve --tailscale serve".to_owned(),
        Action::TailscaleFunnel => "hashi serve --tailscale funnel".to_owned(),
        Action::StopPublic => match crate::server::active_route(rt) {
            Some(crate::server::PublicRoute::Tailscale(mode)) => {
                let port = rt
                    .tailscale
                    .settings()
                    .map_or(crate::tailscale::DEFAULT_PORT, |s| s.https_port);
                crate::tailscale::off_command(mode, port)
            }
            _ => "hashi serve without --tunnel".to_owned(),
        },
        Action::NewInvite => "hashi share <label>".to_owned(),
        Action::ShareLogin => "hashi share-login <label> --account <agent>:<name>".to_owned(),
        Action::Pool => "hashi pool status".to_owned(),
        Action::NewToken => "hashi token create <name>".to_owned(),
        Action::AccessRequests => "hashi requests list".to_owned(),
        Action::Ask => "hashi ask \"<prompt>\"".to_owned(),
        Action::Accounts => "hashi account list".to_owned(),
        Action::Groups => "hashi group list".to_owned(),
        Action::Projects => "hashi project list".to_owned(),
        Action::Bridges => "hashi remote list".to_owned(),
        Action::Connect => "hashi connect <invite link>".to_owned(),
        Action::Listen => match rt.listen.addr() {
            Some(a) => format!("hashi serve --port {} --bind {}", a.port(), a.ip()),
            None => "hashi serve --port <n> --bind <ip>".to_owned(),
        },
        Action::CopyUrl => "printed by hashi serve".to_owned(),
        Action::InstallCloudflared => "hashi install cloudflared".to_owned(),
        Action::InstallTailscale => "hashi install tailscale".to_owned(),
        Action::CheckUpdate if app.update.is_some() => "hashi update".to_owned(),
        Action::CheckUpdate => "hashi update --check".to_owned(),
        Action::InstallUpdate => "hashi update".to_owned(),
        Action::Doctor => "hashi doctor".to_owned(),
        Action::Report => "hashi report".to_owned(),
        Action::Audit => "hashi audit".to_owned(),
        Action::MyUsage => "hashi stats".to_owned(),
        Action::CopyGuide => "hashi llm".to_owned(),
        Action::Help => "hashi --help".to_owned(),
    }
}

fn render_commands(app: &App, frame: &mut Frame, area: Rect) {
    let [list, detail] = Layout::vertical([Constraint::Fill(1), Constraint::Length(5)]).areas(area);
    let block = panel("commands", t::VIOLET);
    let inner_w = usize::from(block.inner(list).width);
    // Below 100 columns the terminal command shows only in the panel under
    // the list, so the titles and states stay whole.
    let show_cli = inner_w >= 100;
    let state_w = (inner_w / if show_cli { 4 } else { 3 }).clamp(14, 40);
    let cli_w = if show_cli {
        (inner_w / 4).clamp(14, 40)
    } else {
        0
    };
    // Columns left for the title and its description: the group, key,
    // state and cli columns, their spacing and the selection mark.
    let what_w = inner_w.saturating_sub(11 + 7 + state_w + cli_w + 4 + 2);
    let mut rows = Vec::new();
    let mut group = "";
    for action in Action::ALL {
        // The heading sits on its group's first row, so every row fits.
        let heading = if action.group() == group {
            ""
        } else {
            group = action.group();
            group
        };
        let (state, color) = action_state(app, action);
        // A row's own key stands out; enter, shared by most, stays quiet.
        let key_style = if action.key() == "enter" {
            t::muted()
        } else {
            t::bold(t::PINK)
        };
        let mut what = vec![Span::styled(action.title(), plain())];
        // The description only when it fits whole; the panel below has it.
        let desc = action.description();
        if action.title().chars().count() + 2 + desc.chars().count() <= what_w {
            what.push(Span::styled(format!("  {desc}"), t::muted()));
        }
        let mut cells = vec![
            Cell::from(Span::styled(heading, t::bold(t::ORCHID))),
            Cell::from(Span::styled(format!(" {} ", action.key()), key_style)),
            Cell::from(Line::from(what)),
            Cell::from(Span::styled(truncate(&state, state_w), t::fg(color))),
        ];
        if show_cli {
            cells.push(Cell::from(Span::styled(
                truncate(&action_cli(app, action), cli_w),
                t::fg(t::ORCHID),
            )));
        }
        rows.push(Row::new(cells));
    }
    let mut widths = vec![
        Constraint::Length(11),
        Constraint::Length(7),
        Constraint::Fill(1),
        Constraint::Length(u16::try_from(state_w).unwrap_or(30)),
    ];
    let mut header = vec!["", "key", "what", "state"];
    if show_cli {
        widths.push(Constraint::Length(u16::try_from(cli_w).unwrap_or(30)));
        header.push("same from a terminal");
    }
    let table = Table::new(rows, widths)
        .header(Row::new(header).style(t::muted()))
        .row_highlight_style(Style::new().bg(SELECT.into()).add_modifier(Modifier::BOLD))
        .highlight_symbol("› ")
        .highlight_spacing(HighlightSpacing::Always)
        .block(block);
    let mut state = TableState::default().with_selected(Some(app.commands_selected));
    frame.render_stateful_widget(table, list, &mut state);

    let action = app.selected_action();
    let (state_text, color) = action_state(app, action);
    let run = match action.key() {
        "enter" => "press enter to run it, d for details".to_owned(),
        key @ ("s" | "n") => format!("press enter, or {key} here and in Tokens; d for details"),
        key => format!("press enter, or {key} from anywhere; d for details"),
    };
    let lines = vec![
        Line::from(vec![
            Span::styled(action.title(), t::bold(t::PINK)),
            Span::styled(format!("  {}", action.description()), t::muted()),
        ]),
        Line::from(vec![
            Span::styled("state  ", t::muted()),
            Span::styled(
                if state_text.is_empty() {
                    "-".to_owned()
                } else {
                    state_text
                },
                t::fg(color),
            ),
        ]),
        Line::from(vec![
            Span::styled("cli    ", t::muted()),
            Span::styled(action_cli(app, action), t::fg(t::ORCHID)),
            Span::styled(format!("    {run}"), t::muted()),
        ]),
    ];
    frame.render_widget(
        Paragraph::new(lines).block(panel("selected", t::PINK)),
        detail,
    );
}

// ── popups ─────────────────────────────────────────────────────────────────

pub(super) fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let w = width.min(area.width.saturating_sub(4));
    let h = height.min(area.height.saturating_sub(2));
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}

pub(super) fn modal(title: &str) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(t::fg(t::PURPLE))
        .style(Style::new().bg(PANEL.into()).fg(TEXT.into()))
        .title(Line::from(vec![
            Span::styled(" ✦ ", t::bold(t::SPARK)),
            Span::styled(one_line(title), t::bold(t::PINK)),
            Span::raw(" "),
        ]))
        .padding(Padding::new(2, 2, 1, 0))
        .shadow(
            Shadow::dark_shade()
                .style(t::fg(Rgb(12, 8, 24)))
                .offset(Offset::new(2, 1)),
        )
}

pub(super) fn key_hint(keys: &[(&str, &str)]) -> Line<'static> {
    let mut spans = Vec::new();
    for (k, label) in keys {
        spans.push(Span::styled(
            format!(" {k} "),
            Style::new()
                .fg(t::INK.into())
                .bg(t::ORCHID.into())
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(format!(" {label}   "), t::muted()));
    }
    Line::from(spans)
}

/// [`key_hint`] broken over as many lines as `width` columns need, between
/// hints and never inside one.
pub(super) fn key_hints(keys: &[(&str, &str)], width: usize) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let mut row: Vec<(&str, &str)> = Vec::new();
    let mut used = 0;
    for &(k, label) in keys {
        // As key_hint draws it: " k " then " label   ".
        let w = Span::raw(k).width() + Span::raw(label).width() + 6;
        if !row.is_empty() && used + w - 2 > width {
            out.push(key_hint(&row));
            row.clear();
            used = 0;
        }
        row.push((k, label));
        used += w;
    }
    if !row.is_empty() {
        out.push(key_hint(&row));
    }
    out
}

/// Columns of text inside a [`modal`] asked to be `width` wide on `area`.
pub(super) fn modal_text_width(area: Rect, width: u16) -> usize {
    usize::from(width.min(area.width.saturating_sub(4)).saturating_sub(6))
}

/// The columns of a table that fit in `width`, as indices in order.
/// `widths` are the columns' widths, 0 for the one that fills (it needs
/// `fill_min`); `drop` lists the columns that may go, first to go first.
pub(super) fn fit_columns(
    widths: &[u16],
    fill_min: u16,
    spacing: u16,
    drop: &[usize],
    width: u16,
) -> Vec<usize> {
    let mut keep: Vec<bool> = vec![true; widths.len()];
    let need = |keep: &[bool]| -> u32 {
        let n = keep.iter().filter(|k| **k).count();
        let cols: u32 = widths
            .iter()
            .zip(keep)
            .filter(|(_, k)| **k)
            .map(|(w, _)| u32::from(if *w == 0 { fill_min } else { *w }))
            .sum();
        cols + u32::from(spacing) * u32::try_from(n.saturating_sub(1)).unwrap_or(0)
    };
    for &i in drop {
        if need(&keep) <= u32::from(width) {
            break;
        }
        if let Some(k) = keep.get_mut(i) {
            *k = false;
        }
    }
    (0..widths.len()).filter(|i| keep[*i]).collect()
}

fn render_popup(app: &App, frame: &mut Frame, popup: &Popup) {
    let area = frame.area();
    match popup {
        Popup::Help => {
            // Sixteen rows, so the whole list fits a 24-row terminal.
            let rows: [(&str, &str); 16] = [
                ("1-5 tab ←→", "switch view; 5 is Commands"),
                ("↑↓ / j k", "move selection"),
                ("PgUp PgDn", "scroll request detail"),
                ("enter", "run the selected command (Commands)"),
                ("d", "what the selected command does (Commands)"),
                ("c", "copy the API base URL"),
                ("t", "go public with a Cloudflare quick tunnel"),
                ("a", "ask an agent here or on a bridge you use"),
                ("n / s", "new token / share an invite link"),
                ("e", "edit token: name, note, expiry, limits"),
                ("p / d", "pause or resume / revoke the token"),
                ("x", "cancel invite (Tokens) or request (Requests)"),
                ("i", "switch between tokens and invites"),
                ("r / esc", "refresh now / close a popup"),
                ("ctrl-s", "send, in the ask popup"),
                ("q / ctrl-c", "quit (q asks first if work is running)"),
            ];
            let mut lines: Vec<Line> = rows
                .iter()
                .map(|(k, v)| {
                    Line::from(vec![
                        Span::styled(format!("{k:<12}"), t::bold(t::ORCHID)),
                        Span::styled(*v, plain()),
                    ])
                })
                .collect();
            // The rows, a blank line and the close hint, inside the border
            // and the top padding.
            let height = u16::try_from(rows.len()).unwrap_or(16) + 5;
            let rect = centered(area, 62, height);
            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled(
                "press any key to close",
                t::muted(),
            )));
            frame.render_widget(Clear, rect);
            frame.render_widget(Paragraph::new(lines).block(modal("keys")), rect);
        }
        Popup::Reveal { title, secret } => {
            let rect = centered(area, 84, 14);
            let url = app.state.runtime.base_url();
            let lines = vec![
                Line::from(Span::styled(
                    "Copy it now. Hashi keeps only a hash, so it cannot be shown again.",
                    plain(),
                )),
                Line::raw(""),
                Line::from(Span::styled(
                    format!(" {secret} "),
                    Style::new()
                        .fg(t::PINK.into())
                        .bg(SELECT.into())
                        .add_modifier(Modifier::BOLD),
                )),
                Line::raw(""),
                Line::from(Span::styled("Use it as a bearer token:", t::muted())),
                Line::from(Span::styled(
                    format!(
                        "curl {url}/v1/ask -H \"Authorization: Bearer {}…\" \\",
                        secret.get(..14).unwrap_or(secret)
                    ),
                    t::fg(t::ORCHID),
                )),
                Line::from(Span::styled(
                    "     -d '{\"message\":\"hello\",\"wait\":60}'",
                    t::fg(t::ORCHID),
                )),
                Line::raw(""),
                key_hint(&[("c", "copy"), ("enter", "done")]),
            ];
            frame.render_widget(Clear, rect);
            frame.render_widget(
                Paragraph::new(lines)
                    .wrap(Wrap { trim: false })
                    .block(modal(title)),
                rect,
            );
        }
        Popup::ConfirmQuit { pending } => {
            let rect = centered(area, 68, 8);
            let noun = if *pending == 1 {
                "request is"
            } else {
                "requests are"
            };
            let lines = vec![
                Line::from(Span::styled(
                    format!("{pending} {noun} still in flight."),
                    strong(),
                )),
                Line::from(Span::styled(
                    "Quitting stops the bridge. They resume on the next start.",
                    t::muted(),
                )),
                Line::raw(""),
                key_hint(&[("y", "quit"), ("n", "keep running")]),
            ];
            frame.render_widget(Clear, rect);
            frame.render_widget(Paragraph::new(lines).block(modal("quit hashi?")), rect);
        }
        Popup::ConfirmRevoke { name, .. } => {
            let rect = centered(area, 56, 8);
            let lines = vec![
                Line::from(vec![
                    Span::styled("Revoke ", plain()),
                    Span::styled(name.clone(), t::bold(t::PINK)),
                    Span::styled("?", plain()),
                ]),
                Line::from(Span::styled(
                    "Apps using it will start getting 401s.",
                    t::muted(),
                )),
                Line::raw(""),
                key_hint(&[("y", "revoke"), ("n", "keep")]),
            ];
            frame.render_widget(Clear, rect);
            frame.render_widget(Paragraph::new(lines).block(modal("revoke token")), rect);
        }
        Popup::ConfirmCancelRequest { token, .. } => {
            let rect = centered(area, 56, 8);
            let lines = vec![
                Line::from(vec![
                    Span::styled("Cancel this request from ", plain()),
                    Span::styled(token.clone(), t::bold(t::PINK)),
                    Span::styled("?", plain()),
                ]),
                Line::from(Span::styled(
                    "A running agent is stopped. This is audited.",
                    t::muted(),
                )),
                Line::raw(""),
                key_hint(&[("y", "cancel request"), ("n", "keep")]),
            ];
            frame.render_widget(Clear, rect);
            frame.render_widget(Paragraph::new(lines).block(modal("cancel request")), rect);
        }
        Popup::ConfirmCancelInvite { label, .. } => {
            let rect = centered(area, 56, 8);
            let lines = vec![
                Line::from(vec![
                    Span::styled("Cancel the invite for ", plain()),
                    Span::styled(label.clone(), t::bold(t::PINK)),
                    Span::styled("?", plain()),
                ]),
                Line::from(Span::styled("The link will stop working.", t::muted())),
                Line::raw(""),
                key_hint(&[("y", "cancel invite"), ("n", "keep")]),
            ];
            frame.render_widget(Clear, rect);
            frame.render_widget(Paragraph::new(lines).block(modal("cancel invite")), rect);
        }
        Popup::InviteReveal {
            label,
            code,
            link_hours,
            via,
            pool,
        } => {
            let url = app.share_link(code, *via, *pool);
            let ready = crate::links::base(&app.state.runtime, *via).is_ok();
            let local_only = &(!ready
                || *via == crate::links::Via::Local
                || (*via == crate::links::Via::Auto && app.local_only()));
            let starting = matches!(app.tunnel, TunnelState::Starting);
            let mut height: u16 = if *local_only { 15 } else { 12 };
            let width = u16::try_from(url.chars().count() + 10)
                .unwrap_or(u16::MAX)
                .max(80);
            // The QR code when the terminal has room for it under the text.
            let qr = super::qr::size(&url)
                .filter(|(w, h)| area.height >= height + h + 3 && area.width >= w + 10)
                .and_then(|_| super::qr::lines(&url));
            let mut lines = vec![
                Line::from(Span::styled(
                    "Send this link to the person you are sharing with:",
                    plain(),
                )),
                Line::raw(""),
                Line::from(Span::styled(
                    format!(" {url} "),
                    Style::new()
                        .fg(t::PINK.into())
                        .bg(SELECT.into())
                        .add_modifier(Modifier::BOLD),
                )),
                Line::raw(""),
            ];
            match &qr {
                Some(rows) => {
                    height += u16::try_from(rows.len()).unwrap_or(0) + 1;
                    // Dark on light whatever the terminal's theme, as
                    // phone cameras expect.
                    let style = Style::new()
                        .fg(ratatui::style::Color::Black)
                        .bg(ratatui::style::Color::White);
                    for row in rows {
                        lines.push(Line::from(Span::styled(row.clone(), style)).centered());
                    }
                    lines.push(Line::raw(""));
                }
                None => {
                    height += 1;
                    lines.push(Line::from(Span::styled(
                        "Make the terminal larger to see the link as a QR code.",
                        t::muted(),
                    )));
                }
            }
            lines.push(Line::from(vec![
                Span::styled("◌ ", t::fg(t::ORCHID)),
                Span::styled(
                    if *pool {
                        format!(
                            "Anyone may join for {}. Joining lends their agents to your pool.",
                            super::app::link_short(*link_hours)
                        )
                    } else {
                        format!(
                            "Works once, expires in {}. Opening it gives them their own token.",
                            super::app::link_short(*link_hours)
                        )
                    },
                    t::muted(),
                ),
            ]));
            if *via == crate::links::Via::Lan {
                height += 1;
                lines.push(Line::from(Span::styled(
                    "  Plain http on this wifi: use a tunnel on a network you do not trust.",
                    t::muted(),
                )));
            }
            let rect = centered(area, width, height);
            if *local_only {
                lines.push(Line::raw(""));
                lines.push(Line::from(vec![
                    Span::styled("! ", t::bold(t::AMBER)),
                    Span::styled(
                        "No public URL: this link only works on this machine.",
                        t::fg(t::AMBER),
                    ),
                ]));
                lines.push(Line::from(Span::styled(
                    if starting {
                        format!(
                            "  {} starting tunnel… the link turns public when it is up.",
                            t::spinner(app.tick)
                        )
                    } else {
                        "  press t to make this link public".to_owned()
                    },
                    t::muted(),
                )));
            }
            lines.push(Line::raw(""));
            if *local_only && !starting {
                lines.push(key_hint(&[
                    ("c", "copy"),
                    ("t", "go public"),
                    ("enter", "done"),
                ]));
            } else {
                lines.push(key_hint(&[("c", "copy"), ("enter", "done")]));
            }
            let title = format!("Invite for {label}");
            frame.render_widget(Clear, rect);
            frame.render_widget(
                Paragraph::new(lines)
                    .wrap(Wrap { trim: false })
                    .block(modal(&title)),
                rect,
            );
        }
        Popup::Share(form) => render_share_form(frame, area, form, app.tick),
        Popup::NewToken(form) => render_token_form(frame, area, form, app.tick),
        Popup::Install(plan) => render_install(frame, area, plan),
        Popup::ConfirmSwitch { from, to } => {
            let rect = centered(area, 68, 8);
            let lines = vec![
                Line::from(vec![
                    Span::styled(capitalize(&from.label()), t::bold(t::PINK)),
                    Span::styled(" is public now.", plain()),
                ]),
                Line::from(Span::styled(
                    format!(
                        "Only one route runs at a time: stop it and start {}?",
                        to.label()
                    ),
                    t::muted(),
                )),
                Line::raw(""),
                key_hint(&[("y", "switch"), ("n", "keep it")]),
            ];
            frame.render_widget(Clear, rect);
            frame.render_widget(
                Paragraph::new(lines)
                    .wrap(Wrap { trim: false })
                    .block(modal("switch route?")),
                rect,
            );
        }
        Popup::Approval { url } => {
            let width = u16::try_from(url.chars().count() + 10)
                .unwrap_or(u16::MAX)
                .max(72);
            let rect = centered(area, width, 10);
            let lines = vec![
                Line::from(Span::styled(
                    "Tailscale asks you to approve this in your browser:",
                    plain(),
                )),
                Line::raw(""),
                Line::from(Span::styled(
                    format!(" {url} "),
                    Style::new()
                        .fg(t::PINK.into())
                        .bg(SELECT.into())
                        .add_modifier(Modifier::BOLD),
                )),
                Line::raw(""),
                Line::from(Span::styled(
                    "Hashi waits up to 60 s, then you can try again.",
                    t::muted(),
                )),
                key_hint(&[("c", "copy"), ("enter", "done")]),
            ];
            frame.render_widget(Clear, rect);
            frame.render_widget(
                Paragraph::new(lines)
                    .wrap(Wrap { trim: false })
                    .block(modal("approve in Tailscale")),
                rect,
            );
        }
        Popup::Details { action, scroll } => super::details::render(app, frame, *action, *scroll),
        other => super::panels::render(app, frame, other),
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

fn render_install(frame: &mut Frame, area: Rect, plan: &crate::install::Plan) {
    use crate::install::Plan;
    let helper = plan.helper();
    let mut lines = vec![
        Line::from(Span::styled(
            format!("{helper} is not installed."),
            strong(),
        )),
        Line::raw(""),
    ];
    let keys: &[(&str, &str)] = match plan {
        Plan::Run {
            via,
            steps,
            source,
            note,
            ..
        } => {
            lines.push(Line::from(Span::styled(
                format!("The official install ({via}), from {source}:"),
                t::muted(),
            )));
            lines.push(Line::raw(""));
            for step in steps {
                lines.push(Line::from(Span::styled(
                    format!("  {}", step.shown),
                    t::bold(t::ORCHID),
                )));
            }
            if let Some(note) = note {
                lines.push(Line::raw(""));
                lines.push(Line::from(Span::styled(
                    format!("note: {note}"),
                    t::muted(),
                )));
            }
            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled(
                "enter runs it here: the dashboard steps aside so sudo can ask for your \
                 password, then comes back.",
                t::muted(),
            )));
            &[("enter", "run it"), ("c", "copy"), ("esc", "cancel")]
        }
        Plan::Download { url, why, .. } => {
            lines.push(Line::from(Span::styled(
                format!("No command to run here: {why}."),
                t::muted(),
            )));
            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled(
                format!("  {url}"),
                t::bold(t::ORCHID),
            )));
            &[("c", "copy link"), ("esc", "close")]
        }
    };
    lines.push(Line::raw(""));
    lines.push(key_hint(keys));
    let longest = lines.iter().map(Line::width).max().unwrap_or(60);
    let width = u16::try_from(longest + 8)
        .unwrap_or(u16::MAX)
        .clamp(64, 120);
    let height = u16::try_from(lines.len() + 4).unwrap_or(20);
    let rect = centered(area, width, height);
    let title = format!("install {helper}");
    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(modal(&title)),
        rect,
    );
}

/// One form row: focus marker, label column and value.
pub(super) fn form_field(
    focused: bool,
    label: &str,
    width: usize,
    value: Vec<Span<'static>>,
) -> Line<'static> {
    let mut spans = vec![
        Span::styled(if focused { "› " } else { "  " }, t::bold(t::PINK)),
        Span::styled(
            format!("{label:<width$}"),
            if focused { strong() } else { t::muted() },
        ),
    ];
    spans.extend(value);
    Line::from(spans)
}

/// A `‹ value ›` choice.
pub(super) fn form_toggle(s: &str, focused: bool) -> Vec<Span<'static>> {
    let style = if focused { t::bold(t::ORCHID) } else { plain() };
    vec![
        Span::styled("‹ ", t::fg(t::DUSK)),
        Span::styled(s.to_owned(), style),
        Span::styled(" ›", t::fg(t::DUSK)),
    ]
}

/// A text input with a blinking cursor, or a placeholder when empty and unfocused.
pub(super) fn form_text(
    value: &str,
    focused: bool,
    placeholder: &'static str,
    tick: u64,
) -> Vec<Span<'static>> {
    if value.is_empty() && !focused {
        return vec![Span::styled(placeholder, t::fg(t::DUSK))];
    }
    let cursor = if focused && (tick / 5).is_multiple_of(2) {
        "▏"
    } else {
        " "
    };
    vec![
        Span::styled(value.to_owned(), t::bold(t::PINK)),
        Span::styled(cursor, t::fg(t::PINK)),
    ]
}

pub(super) fn form_error(error: Option<&String>, indent: usize) -> Line<'static> {
    match error {
        Some(err) => Line::from(vec![
            Span::raw(" ".repeat(indent)),
            Span::styled(format!("✗ {err}"), t::fg(t::ROSE)),
        ]),
        None => Line::raw(""),
    }
}

fn render_share_form(frame: &mut Frame, area: Rect, form: &ShareForm, tick: u64) {
    const W: usize = 16;
    let rect = centered(area, 72, 22);
    let f = |i: usize| form.field == i;
    let lines = vec![
        form_field(
            f(0),
            "label",
            W,
            form_text(&form.label, f(0), "alice", tick),
        ),
        form_error(form.error.as_ref(), W + 2),
        form_field(f(1), "agents", W, form_toggle(&form.agents.label(), f(1))),
        form_field(f(2), "session", W, form_toggle(form.mode.as_str(), f(2))),
        form_field(
            f(3),
            "daily prompts",
            W,
            form_toggle(&form.daily_label(), f(3)),
        ),
        form_field(
            f(4),
            "daily budget",
            W,
            form_toggle(&form.budget_label(), f(4)),
        ),
        form_field(
            f(ShareForm::STOP_AT),
            "stop at",
            W,
            form_toggle(&form.stop_label(), f(ShareForm::STOP_AT)),
        ),
        form_field(
            f(6),
            "token lifetime",
            W,
            form_toggle(form.lifetime_label(), f(6)),
        ),
        form_field(
            f(7),
            "link valid for",
            W,
            form_toggle(form.link_label(), f(7)),
        ),
        form_field(
            f(ShareForm::VIA),
            "link via",
            W,
            form_toggle(form.via.label(), f(ShareForm::VIA)),
        ),
        form_field(
            f(ShareForm::ACCOUNTS),
            "accounts",
            W,
            form_text(
                &form.accounts,
                f(ShareForm::ACCOUNTS),
                "default (or claude=work,personal)",
                tick,
            ),
        ),
        form_field(
            f(ShareForm::SHARE_USAGE),
            "share usage",
            W,
            form_toggle(
                share_usage_label(form.share_usage),
                f(ShareForm::SHARE_USAGE),
            ),
        ),
        form_field(
            f(ShareForm::PROJECT),
            "project",
            W,
            form_toggle(&form.project.label(), f(ShareForm::PROJECT)),
        ),
        Line::raw(""),
        Line::from(Span::styled(
            "  The link works once and creates a user token for them. Your login",
            t::muted(),
        )),
        Line::from(Span::styled(
            "  stays here; at most 3 of their prompts run at a time.",
            t::muted(),
        )),
        Line::raw(""),
        key_hint(&[
            ("↑↓", "field"),
            ("←→", "change"),
            ("enter", "create link"),
            ("esc", "cancel"),
        ]),
    ];
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(lines).block(modal("share")), rect);
}

fn render_token_form(frame: &mut Frame, area: Rect, form: &TokenForm, tick: u64) {
    const W: usize = 10;
    let rect = centered(area, 66, 17);
    let f = |i: usize| form.field == i;
    let lines = vec![
        form_field(f(0), "name", W, form_text(&form.name, f(0), "my-app", tick)),
        form_error(form.error.as_ref(), W + 2),
        form_field(f(1), "role", W, form_toggle(form.role.as_str(), f(1))),
        form_field(f(2), "session", W, form_toggle(form.mode.as_str(), f(2))),
        form_field(f(3), "agents", W, form_toggle(&form.agents.label(), f(3))),
        form_field(
            f(TokenForm::ACCOUNTS),
            "accounts",
            W,
            form_text(
                &form.accounts,
                f(TokenForm::ACCOUNTS),
                "default (or claude=work,personal)",
                tick,
            ),
        ),
        form_field(
            f(TokenForm::SHARE_USAGE),
            "usage",
            W,
            form_toggle(
                share_usage_label(form.share_usage),
                f(TokenForm::SHARE_USAGE),
            ),
        ),
        form_field(
            f(TokenForm::PROJECT),
            "project",
            W,
            form_toggle(&form.project.label(), f(TokenForm::PROJECT)),
        ),
        Line::raw(""),
        Line::from(Span::styled(
            match form.mode {
                SessionMode::Stateful => {
                    "  stateful: each agent remembers this token's conversation"
                }
                SessionMode::Stateless => "  stateless: every prompt starts a fresh conversation",
            },
            t::muted(),
        )),
        Line::raw(""),
        key_hint(&[
            ("↑↓", "field"),
            ("←→", "toggle"),
            ("enter", "create"),
            ("esc", "cancel"),
        ]),
    ];
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(lines).block(modal("new token")), rect);
}

/// The share usage toggle: whether the token sees its agents' quota
/// headroom (`GET /v1/me`), never account names or counts.
pub(super) const fn share_usage_label(share: bool) -> &'static str {
    if share {
        "shared: headroom, reset and state"
    } else {
        "not shared"
    }
}

/// Body text: inherits the terminal (or popup) foreground so it stays
/// readable on both light and dark themes.
pub(super) fn plain() -> Style {
    Style::new()
}

/// Emphasised body text.
pub(super) fn strong() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}

/// Run time for finished requests, live elapsed time for running ones.
fn elapsed_label(r: &Request) -> String {
    let ms = match (r.status, r.started_at, r.duration_ms()) {
        (_, _, Some(d)) => d,
        (RequestStatus::Running, Some(start), None) => crate::util::now_ms() - start,
        _ => return "-".to_owned(),
    };
    human_duration(Duration::from_millis(u64::try_from(ms).unwrap_or(0)))
}

fn pct(n: u64, d: u64) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "display only")]
    let v = n as f64 * 100.0 / d as f64;
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn head_cuts_on_char_boundaries() {
        assert_eq!(head("abc", 200), "abc");
        assert_eq!(head("café au lait", 4), "café");
        assert_eq!(head("橋橋橋", 2), "橋橋");
        assert_eq!(head("", 3), "");
    }

    #[test]
    fn window_keeps_the_selection_visible() {
        assert_eq!(window_offset(0, Some(0), 10, 300), 0);
        assert_eq!(window_offset(0, Some(15), 10, 300), 6);
        assert_eq!(window_offset(6, Some(9), 10, 300), 6);
        assert_eq!(window_offset(6, Some(2), 10, 300), 2);
        // A shrunk list pulls the window back.
        assert_eq!(window_offset(290, None, 10, 5), 0);
    }
}
