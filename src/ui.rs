use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{
        Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap,
    },
    Frame,
};

use crate::app::{truncate_chars, AgentLogEntry, App, DeleteTarget, NewField, Screen};

// ── Color Palette ──────────────────────────────────────────────
const BG: Color = Color::Rgb(22, 22, 30);
const SURFACE: Color = Color::Rgb(30, 30, 42);
const BORDER: Color = Color::Rgb(55, 55, 80);
const BORDER_ACTIVE: Color = Color::Rgb(90, 130, 230);

const TEXT: Color = Color::Rgb(210, 210, 225);
const TEXT_DIM: Color = Color::Rgb(100, 100, 125);
const TEXT_BRIGHT: Color = Color::Rgb(240, 240, 255);

const CYAN: Color = Color::Rgb(90, 195, 230);
const GREEN: Color = Color::Rgb(120, 210, 140);
const YELLOW: Color = Color::Rgb(235, 200, 90);
const RED: Color = Color::Rgb(235, 100, 100);
const PURPLE: Color = Color::Rgb(175, 130, 235);
const ORANGE: Color = Color::Rgb(235, 160, 80);
const BLUE: Color = Color::Rgb(100, 150, 235);

// ── Main Draw ──────────────────────────────────────────────────

pub fn draw(f: &mut Frame, app: &mut App) {
    let size = f.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(5),
            Constraint::Length(2),
        ])
        .split(size);

    draw_title_bar(f, app, chunks[0]);

    match app.screen {
        Screen::EntryList => draw_entry_list(f, app, chunks[1]),
        Screen::EntryDetail => draw_entry_detail(f, app, chunks[1]),
        Screen::NewEntry => draw_new_entry(f, app, chunks[1]),
        Screen::AgentRunning => draw_agent_running(f, app, chunks[1]),
        Screen::ReviewHistory => draw_review_history(f, app, chunks[1]),
        Screen::DeleteConfirm => {
            let source = app.delete_source.clone().unwrap_or(Screen::EntryDetail);
            match source {
                Screen::ReviewHistory => draw_review_history(f, app, chunks[1]),
                _ => draw_entry_detail(f, app, chunks[1]),
            }
            draw_delete_confirm(f, app, chunks[1]);
        }
    }

    draw_status_and_footer(f, app, chunks[2]);
}

// ── Title Bar ──────────────────────────────────────────────────

fn draw_title_bar(f: &mut Frame, app: &App, area: Rect) {
    let api_status = if app.api_key.is_empty() {
        Span::styled(" ○ No API Key", Style::default().fg(RED))
    } else if !app.base_url.is_empty() {
        let host = app
            .base_url
            .trim_start_matches("http://")
            .trim_start_matches("https://")
            .split('/')
            .next()
            .unwrap_or_default();
        Span::styled(format!(" ● {}", host), Style::default().fg(GREEN))
    } else {
        Span::styled(" ● Anthropic", Style::default().fg(GREEN))
    };

    let screen_label = match app.screen {
        Screen::EntryList => "Entries",
        Screen::EntryDetail => "Detail",
        Screen::NewEntry => {
            if app.editing_entry_id.is_some() {
                "Edit"
            } else {
                "New"
            }
        }
        Screen::AgentRunning => "Agent",
        Screen::ReviewHistory => "History",
        Screen::DeleteConfirm => "Delete",
    };

    let title = Paragraph::new(Line::from(vec![
        Span::raw(" "),
        Span::styled(
            "kb",
            Style::default()
                .fg(BLUE)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" ┃ ", Style::default().fg(BORDER)),
        Span::styled(
            screen_label,
            Style::default()
                .fg(TEXT_BRIGHT)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  {} entries", app.entries.len()),
            Style::default().fg(TEXT_DIM),
        ),
    ]));

    let status = Paragraph::new(Line::from(vec![api_status, Span::raw(" ")]))
        .alignment(ratatui::layout::Alignment::Right);

    f.render_widget(title, area);
    f.render_widget(status, area);
}

// ── Status + Footer ────────────────────────────────────────────

fn draw_status_and_footer(f: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(area);

    if let Some(msg) = &app.status_msg {
        let (icon, color) = if msg.contains("error")
            || msg.contains("Error")
            || msg.contains("not set")
            || msg.contains("cannot")
            || msg.contains("empty")
        {
            ("✗", RED)
        } else {
            ("✓", GREEN)
        };
        let status = Paragraph::new(Line::from(vec![
            Span::raw(" "),
            Span::styled(format!("{} ", icon), Style::default().fg(color)),
            Span::styled(msg.clone(), Style::default().fg(color)),
        ]));
        f.render_widget(status, chunks[0]);
    } else {
        let hint = match app.screen {
            Screen::NewEntry => {
                let action = if app.editing_entry_id.is_some() {
                    "save"
                } else {
                    "submit"
                };
                if app.context_input {
                    format!(
                        " Adding context: ↑↓ type · Enter confirm · Esc cancel · p {}",
                        action
                    )
                } else {
                    let field = if app.new_field == NewField::Prompt {
                        "Prompt"
                    } else {
                        "Context"
                    };
                    format!(
                        " Tab switch · a add context · d remove · p {} · editing: {}",
                        action, field
                    )
                }
            }
            _ => String::new(),
        };
        if hint.is_empty() {
            let sep = Paragraph::new(Line::from(Span::styled(
                format!(" {}", "─".repeat(area.width.saturating_sub(2) as usize)),
                Style::default().fg(BORDER),
            )));
            f.render_widget(sep, chunks[0]);
        } else {
            let hint_line = Paragraph::new(Line::from(Span::styled(
                format!(" {}", hint),
                Style::default().fg(TEXT_DIM),
            )));
            f.render_widget(hint_line, chunks[0]);
        }
    }

    let keys = get_footer_keys(app);
    let spans: Vec<Span> = keys
        .iter()
        .enumerate()
        .flat_map(|(i, (key, desc))| {
            let mut s = vec![
                Span::styled(
                    format!(" {}", key),
                    Style::default()
                        .fg(YELLOW)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!(" {} ", desc), Style::default().fg(TEXT_DIM)),
            ];
            if i < keys.len() - 1 {
                s.push(Span::styled("·", Style::default().fg(BORDER)));
            }
            s
        })
        .collect();

    let footer = Paragraph::new(Line::from(spans));
    f.render_widget(footer, chunks[1]);
}

fn get_footer_keys(app: &App) -> Vec<(&'static str, &'static str)> {
    match app.screen {
        Screen::EntryList => {
            if app.filtering {
                vec![("Enter", "confirm"), ("Esc", "clear")]
            } else {
                vec![
                    ("↑↓", "nav"),
                    ("Enter", "open"),
                    ("n", "new"),
                    ("/", "search"),
                    ("q", "quit"),
                ]
            }
        }
        Screen::EntryDetail => vec![
            ("↑↓", "scroll"),
            ("e", "edit"),
            ("r", "re-run"),
            ("h", "history"),
            ("d", "delete"),
            ("Esc", "back"),
        ],
        Screen::NewEntry => {
            let action: &'static str = if app.editing_entry_id.is_some() {
                "save"
            } else {
                "submit"
            };
            if app.context_input {
                vec![
                    ("↑↓", "type"),
                    ("Enter", "confirm"),
                    ("Tab", "field"),
                    ("p", action),
                    ("Esc", "cancel add"),
                ]
            } else if app.new_field == NewField::Context {
                vec![
                    ("↑↓", "nav"),
                    ("a", "add"),
                    ("d", "remove"),
                    ("Tab", "field"),
                    ("p", action),
                    ("Esc", "back"),
                ]
            } else {
                vec![("Tab", "to context"), ("p", action), ("Esc", "back")]
            }
        }
        Screen::AgentRunning => {
            if app.agent_done {
                vec![("Enter", "result"), ("↑↓", "scroll"), ("Esc", "back")]
            } else if app.agent_auto_scroll {
                vec![("↑↓", "manual scroll"), ("^C", "abort")]
            } else {
                vec![("↑↓", "scroll"), ("End", "auto"), ("^C", "abort")]
            }
        }
        Screen::ReviewHistory => vec![("↑↓", "nav"), ("d", "delete"), ("Esc", "back")],
        Screen::DeleteConfirm => vec![("y", "yes"), ("n/Esc", "cancel")],
    }
}

// ── Entry List ─────────────────────────────────────────────────

fn draw_entry_list(f: &mut Frame, app: &App, area: Rect) {
    if app.entries.is_empty() {
        let msg_text = if app.filter.is_empty() {
            "  No entries yet. Press n to create your first knowledge entry."
        } else {
            "  No entries match the current filter."
        };
        let msg = Paragraph::new(Line::from(Span::styled(msg_text, Style::default().fg(TEXT_DIM))))
            .block(panel_block(
                if app.filter.is_empty() {
                    "Welcome"
                } else {
                    "Search"
                },
                BORDER,
            ));
        f.render_widget(msg, area);
        return;
    }

    let items: Vec<ListItem> = app
        .entries
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            let is_selected = i == app.selected_index;
            let prompt_preview = truncate_chars(&entry.prompt, 55);
            let ctx_count = entry.context.len();

            let marker = if is_selected {
                Span::styled("▸ ", Style::default().fg(CYAN).add_modifier(Modifier::BOLD))
            } else {
                Span::styled("  ", Style::default().fg(TEXT_DIM))
            };

            let date = format_date(&entry.created_at);

            let mut spans = vec![
                marker,
                Span::styled(format!("{} ", date), Style::default().fg(TEXT_DIM)),
                Span::styled(
                    prompt_preview,
                    if is_selected {
                        Style::default()
                            .fg(TEXT_BRIGHT)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(TEXT)
                    },
                ),
            ];

            if ctx_count > 0 {
                spans.push(Span::styled(
                    format!(" [{} ctx]", ctx_count),
                    Style::default().fg(PURPLE),
                ));
            }

            ListItem::new(Line::from(spans))
        })
        .collect();

    let title = if app.filtering {
        format!(" Search: {}▌ ", app.filter)
    } else if !app.filter.is_empty() {
        format!(" Filter: \"{}\" ", app.filter)
    } else {
        format!(" {} entries ", app.entries.len())
    };

    let list = List::new(items).block(panel_block(&title, BORDER));

    let mut state = ListState::default();
    state.select(Some(app.selected_index));
    f.render_stateful_widget(list, area, &mut state);
}

// ── Entry Detail ───────────────────────────────────────────────

fn draw_entry_detail(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(entry) = &app.current_entry else {
        return;
    };

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(38), Constraint::Percentage(62)])
        .split(area);

    // ── Upper: Entry info ──
    let mut lines = vec![
        Line::from(vec![header_tag("PROMPT", CYAN)]),
        Line::from(Span::styled(
            format!("  {}", entry.prompt),
            Style::default().fg(TEXT_BRIGHT),
        )),
        Line::from(""),
    ];

    if !entry.context.is_empty() {
        lines.push(Line::from(vec![header_tag("CONTEXT", PURPLE)]));
        for ctx in &entry.context {
            let badge = context_badge(&ctx.kind);
            lines.push(Line::from(vec![
                Span::raw("    "),
                badge,
                Span::styled(format!(" {}", ctx.value), Style::default().fg(TEXT)),
            ]));
        }
        lines.push(Line::from(""));
    }

    lines.push(Line::from(Span::styled(
        format!("  {} {}", "Created:", entry.created_at),
        Style::default().fg(TEXT_DIM),
    )));

    let entry_panel = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .block(panel_block("Entry", CYAN));
    f.render_widget(entry_panel, chunks[0]);

    // ── Lower: Latest review ──
    if let Some(review) = app.current_reviews.first() {
        let review_lines = render_review_content(&review.agent_output);
        let max_scroll = review_lines.len().saturating_sub(1);
        let scroll = app.detail_scroll.min(max_scroll);
        let review_panel = Paragraph::new(review_lines)
            .wrap(Wrap { trim: false })
            .scroll((scroll as u16, 0))
            .block(panel_block(
                &format!(
                    "Review #{}  {} ",
                    app.current_reviews.len(),
                    format_date(&review.created_at),
                ),
                GREEN,
            ));
        f.render_widget(review_panel, chunks[1]);
    } else {
        let msg = Paragraph::new(Line::from(Span::styled(
            "  No reviews yet. Press r to run the agent.",
            Style::default().fg(TEXT_DIM),
        )))
        .block(panel_block("Reviews", BORDER));
        f.render_widget(msg, chunks[1]);
    }
}

// ── New Entry Form ─────────────────────────────────────────────

fn draw_new_entry(f: &mut Frame, app: &App, area: Rect) {
    let ctx_count = app.new_context.len();

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(8),
            Constraint::Min(6),
        ])
        .split(area);

    // ── Prompt field ──
    let prompt_active = app.new_field == NewField::Prompt;
    let prompt_border = if prompt_active { BORDER_ACTIVE } else { BORDER };
    let prompt_marker = if prompt_active { "▸ " } else { "  " };

    let prompt_widget = Paragraph::new(Line::from(vec![
        Span::styled(
            prompt_marker,
            Style::default().fg(if prompt_active { BORDER_ACTIVE } else { TEXT_DIM }),
        ),
        Span::styled(
            format!("{}{}", app.new_prompt, if prompt_active { "▌" } else { "" }),
            Style::default().fg(if prompt_active { TEXT_BRIGHT } else { TEXT }),
        ),
    ]))
    .wrap(Wrap { trim: false })
    .block(panel_block(
        if prompt_active { "Prompt ●" } else { "Prompt" },
        prompt_border,
    ));
    f.render_widget(prompt_widget, chunks[0]);

    // ── Context section ──
    let ctx_active = app.new_field == NewField::Context;
    let ctx_border = if ctx_active { BORDER_ACTIVE } else { BORDER };
    let mut ctx_lines: Vec<Line> = Vec::new();

    for (i, (t, v)) in app.new_context.iter().enumerate() {
        let is_selected = ctx_active && !app.context_input && i == app.context_selected;
        let marker = if is_selected {
            Span::styled("▸ ", Style::default().fg(CYAN).add_modifier(Modifier::BOLD))
        } else {
            Span::styled("  ", Style::default().fg(TEXT_DIM))
        };

        let value_style = if is_selected {
            Style::default().fg(TEXT_BRIGHT)
        } else {
            Style::default().fg(TEXT)
        };

        ctx_lines.push(Line::from(vec![
            Span::raw("  "),
            marker,
            Span::styled(
                format!("{}", i + 1),
                Style::default().fg(TEXT_DIM),
            ),
            Span::styled(". ", Style::default().fg(TEXT_DIM)),
            context_badge(&t.to_db_type()),
            Span::styled(format!(" {}", v), value_style),
        ]));
    }

    if app.new_context.is_empty() && !app.context_input {
        ctx_lines.push(Line::from(Span::styled(
            "    (empty)",
            Style::default().fg(TEXT_DIM),
        )));
    }

    if !ctx_lines.is_empty() {
        ctx_lines.push(Line::from(""));
    }

    if app.context_input {
        let type_color = match app.context_type {
            crate::app::ContextInputType::Url => BLUE,
            crate::app::ContextInputType::Repo => GREEN,
            crate::app::ContextInputType::Path => ORANGE,
        };

        ctx_lines.push(Line::from(vec![
            Span::styled("  ┌ Add ", Style::default().fg(BORDER_ACTIVE)),
            Span::styled(
                "─".repeat((area.width.saturating_sub(14)) as usize),
                Style::default().fg(BORDER_ACTIVE),
            ),
            Span::styled("┐", Style::default().fg(BORDER_ACTIVE)),
        ]));

        ctx_lines.push(Line::from(vec![
            Span::styled("  │ ", Style::default().fg(BORDER_ACTIVE)),
            Span::styled("Type", Style::default().fg(TEXT_DIM)),
            Span::styled(
                format!(" {} ", app.context_type.label()),
                Style::default()
                    .fg(type_color)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("↑↓", Style::default().fg(TEXT_DIM)),
            Span::styled(
                " ".repeat((area.width.saturating_sub(24)) as usize),
                Style::default(),
            ),
            Span::styled("│", Style::default().fg(BORDER_ACTIVE)),
        ]));

        ctx_lines.push(Line::from(vec![
            Span::styled("  │ ", Style::default().fg(BORDER_ACTIVE)),
            Span::styled("▸ ", Style::default().fg(BORDER_ACTIVE)),
            Span::styled(
                format!("{}▌", app.context_value),
                Style::default().fg(TEXT_BRIGHT),
            ),
        ]));

        ctx_lines.push(Line::from(vec![
            Span::styled("  └", Style::default().fg(BORDER_ACTIVE)),
            Span::styled(
                "─".repeat((area.width.saturating_sub(8)) as usize),
                Style::default().fg(BORDER_ACTIVE),
            ),
            Span::styled("┘", Style::default().fg(BORDER_ACTIVE)),
        ]));
    } else if ctx_active {
        ctx_lines.push(Line::from(vec![
            Span::styled("  ", Style::default()),
            Span::styled("+ ", Style::default().fg(GREEN).add_modifier(Modifier::BOLD)),
            Span::styled("press ", Style::default().fg(TEXT_DIM)),
            Span::styled("a", Style::default().fg(YELLOW).add_modifier(Modifier::BOLD)),
            Span::styled(" to add context", Style::default().fg(TEXT_DIM)),
        ]));
    }

    let ctx_widget = Paragraph::new(ctx_lines)
        .block(panel_block(
            &format!("Context ({})", ctx_count),
            ctx_border,
        ));
    f.render_widget(ctx_widget, chunks[1]);
}

// ── Agent Running ──────────────────────────────────────────────

fn draw_agent_running(f: &mut Frame, app: &App, area: Rect) {
    let mut lines: Vec<Line> = Vec::new();

    for entry in &app.agent_log {
        match entry {
            AgentLogEntry::AiText(text) => {
                for line in text.lines() {
                    if line.is_empty() {
                        lines.push(Line::from(""));
                    } else {
                        lines.push(Line::from(Span::styled(
                            line.to_string(),
                            Style::default().fg(TEXT).add_modifier(Modifier::ITALIC),
                        )));
                    }
                }
            }
            AgentLogEntry::ToolCall { name, args } => {
                lines.push(Line::from(vec![
                    Span::styled("▸ ", Style::default().fg(BLUE)),
                    Span::styled(
                        name.clone(),
                        Style::default().fg(BLUE).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled("(", Style::default().fg(TEXT_DIM)),
                    Span::styled(args.clone(), Style::default().fg(PURPLE)),
                    Span::styled(")", Style::default().fg(TEXT_DIM)),
                ]));
            }
            AgentLogEntry::ToolResult {
                content,
                is_error,
            } => {
                let (bar, style) = if *is_error {
                    ("│", Style::default().fg(RED))
                } else {
                    ("│", Style::default().fg(GREEN))
                };
                let content_style = Style::default()
                    .fg(if *is_error { RED } else { TEXT_DIM });
                let content_lines: Vec<&str> = content.lines().collect();
                let content_lines = if content_lines.is_empty() {
                    vec![""]
                } else {
                    content_lines
                };
                for cl in content_lines {
                    lines.push(Line::from(vec![
                        Span::styled(format!(" {} ", bar), style),
                        Span::styled(cl.to_string(), content_style),
                    ]));
                }
            }
            AgentLogEntry::Done(msg) => {
                lines.push(Line::from(""));
                lines.push(Line::from(vec![
                    Span::styled("  ✓ ", Style::default().fg(GREEN)),
                    Span::styled(
                        msg.clone(),
                        Style::default()
                            .fg(GREEN)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]));
            }
            AgentLogEntry::Error(msg) => {
                lines.push(Line::from(vec![
                    Span::styled("  ✗ ", Style::default().fg(RED)),
                    Span::styled(msg.clone(), Style::default().fg(RED)),
                ]));
            }
            AgentLogEntry::Aborted(msg) => {
                lines.push(Line::from(vec![
                    Span::styled("  ■ ", Style::default().fg(RED)),
                    Span::styled(
                        msg.clone(),
                        Style::default()
                            .fg(RED)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]));
            }
            AgentLogEntry::Info(msg) => {
                lines.push(Line::from(vec![
                    Span::styled("  ℹ ", Style::default().fg(YELLOW)),
                    Span::styled(msg.clone(), Style::default().fg(YELLOW)),
                ]));
            }
        }
    }

    if app.agent_log.is_empty() {
        lines.push(Line::from(Span::styled(
            "  waiting for agent…",
            Style::default().fg(TEXT_DIM),
        )));
    }

    let (title, border_color) = if app.agent_done {
        let token_info = app
            .agent_result
            .as_ref()
            .map(|r| {
                format!(
                    "{} / {} tok  {:.1}s",
                    r.token_usage.input, r.token_usage.output, r.duration_ms as f64 / 1000.0
                )
            })
            .unwrap_or_default();
        (format!(" Complete  {} ", token_info), GREEN)
    } else {
        let indicator = if app.agent_auto_scroll {
            "● auto-scroll"
        } else {
            "○ manual"
        };
        (format!(" Running  {} ", indicator), YELLOW)
    };

    let total_lines: usize = app.agent_log.iter().map(|e| e.visual_lines()).sum();
    let viewport = area.height as usize;
    let max_scroll = total_lines.saturating_sub(viewport);
    let scroll = app.agent_scroll.min(max_scroll);
    let output = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((scroll as u16, 0))
        .block(panel_block(&title, border_color));
    f.render_widget(output, area);
}

// ── Review History ─────────────────────────────────────────────

fn draw_review_history(f: &mut Frame, app: &mut App, area: Rect) {
    if app.current_reviews.is_empty() {
        let msg = Paragraph::new(Line::from(Span::styled(
            "  No reviews for this entry.",
            Style::default().fg(TEXT_DIM),
        )))
        .block(panel_block("Reviews", BORDER));
        f.render_widget(msg, area);
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(28), Constraint::Min(20)])
        .split(area);

    let items: Vec<ListItem> = app
        .current_reviews
        .iter()
        .enumerate()
        .map(|(i, review)| {
            let is_selected = i == app.review_index;
            let marker = if is_selected { "▸ " } else { "  " };
            let date = format_datetime(&review.created_at);
            let dur = review
                .duration_ms
                .map(|d| format!(" {}s", d / 1000))
                .unwrap_or_default();

            let style = if is_selected {
                Style::default()
                    .fg(CYAN)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(TEXT)
            };

            ListItem::new(Line::from(vec![
                Span::styled(
                    marker,
                    if is_selected {
                        Style::default().fg(CYAN).add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(TEXT_DIM)
                    },
                ),
                Span::styled(date, style),
                Span::styled(dur, Style::default().fg(TEXT_DIM)),
            ]))
        })
        .collect();

    let list = List::new(items).block(panel_block(
        &format!(" {} reviews ", app.current_reviews.len()),
        BORDER,
    ));
    let mut state = ListState::default();
    state.select(Some(app.review_index));
    f.render_stateful_widget(list, chunks[0], &mut state);

    if let Some(review) = app.current_reviews.get(app.review_index) {
        let lines = render_review_content(&review.agent_output);
        let usage_info = review
            .token_usage
            .as_ref()
            .map(|u| format!(" {} / {} tok ", u.input, u.output))
            .unwrap_or_default();
        let detail = Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(panel_block(
                &format!("Content{}", usage_info),
                GREEN,
            ));
        f.render_widget(detail, chunks[1]);
    }
}

// ── Delete Confirm ─────────────────────────────────────────────

fn draw_delete_confirm(f: &mut Frame, app: &App, area: Rect) {
    let popup_area = centered_rect(48, 28, area);
    f.render_widget(Clear, popup_area);

    let (icon, msg) = match &app.delete_target {
        Some(DeleteTarget::Entry(id)) => (
            "Entry",
            format!("Delete entry #{} and all its reviews?", id),
        ),
        Some(DeleteTarget::Review(id)) => ("Review", format!("Delete review #{}?", id)),
        None => ("Item", "Delete?".to_string()),
    };

    let popup = Paragraph::new(vec![
        Line::from(""),
        Line::from(vec![
            Span::raw("  "),
            Span::styled("⚠ ", Style::default().fg(RED)),
            Span::styled(&msg, Style::default().fg(TEXT_BRIGHT)),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::raw("    "),
            key_span("y"),
            Span::styled(" confirm   ", Style::default().fg(TEXT_DIM)),
            key_span("n"),
            Span::styled(" / ", Style::default().fg(TEXT_DIM)),
            key_span("Esc"),
            Span::styled(" cancel", Style::default().fg(TEXT_DIM)),
        ]),
    ])
    .block(
        Block::default()
            .title(format!(" {} ", icon))
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(RED))
            .style(Style::default().bg(SURFACE)),
    );
    f.render_widget(popup, popup_area);
}

// ── Review Content Renderer ────────────────────────────────────

fn render_review_content(text: &str) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let mut in_code_block = false;

    for line in text.lines() {
        if line.starts_with("```") {
            in_code_block = !in_code_block;
            lines.push(Line::from(Span::styled(
                format!("  {}", line),
                Style::default().fg(PURPLE),
            )));
        } else if in_code_block {
            lines.push(Line::from(Span::styled(
                format!("  │ {}", line),
                Style::default().fg(PURPLE),
            )));
        } else if let Some(heading) = line.strip_prefix("# ") {
            lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(
                    heading,
                    Style::default()
                        .fg(CYAN)
                        .add_modifier(Modifier::BOLD),
                ),
            ]));
        } else if let Some(heading) = line.strip_prefix("## ") {
            lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(
                    heading,
                    Style::default()
                        .fg(YELLOW)
                        .add_modifier(Modifier::BOLD),
                ),
            ]));
        } else if let Some(heading) = line.strip_prefix("### ") {
            lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(
                    heading,
                    Style::default()
                        .fg(ORANGE)
                        .add_modifier(Modifier::BOLD),
                ),
            ]));
        } else if let Some(item) = line.strip_prefix("- ") {
            lines.push(Line::from(vec![
                Span::styled("    • ", Style::default().fg(GREEN)),
                Span::styled(item, Style::default().fg(TEXT)),
            ]));
        } else if let Some(item) = line.strip_prefix("* ") {
            lines.push(Line::from(vec![
                Span::styled("    • ", Style::default().fg(GREEN)),
                Span::styled(item, Style::default().fg(TEXT)),
            ]));
        } else if line.starts_with("> ") {
            lines.push(Line::from(Span::styled(
                format!("  {}", line),
                Style::default().fg(BLUE),
            )));
        } else if line.trim().is_empty() {
            lines.push(Line::from(""));
        } else {
            lines.push(Line::from(Span::styled(
                format!("  {}", line),
                Style::default().fg(TEXT),
            )));
        }
    }
    lines
}

// ── Helpers ────────────────────────────────────────────────────

fn panel_block<'a>(title: &str, border_color: Color) -> Block<'a> {
    Block::default()
        .title(format!(" {} ", title))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(BG))
}

fn header_tag(label: &str, color: Color) -> Span<'_> {
    Span::styled(
        format!("  ■ {} ", label),
        Style::default()
            .fg(color)
            .add_modifier(Modifier::BOLD),
    )
}

fn context_badge(kind: &str) -> Span<'static> {
    let (label, color) = match kind {
        "url" => ("URL", BLUE),
        "repo" => ("Repo", GREEN),
        "path" => ("Path", ORANGE),
        other => (other, TEXT_DIM),
    };
    Span::styled(
        format!(" {} ", label),
        Style::default().fg(color).add_modifier(Modifier::BOLD),
    )
}

fn key_span(key: &str) -> Span<'_> {
    Span::styled(
        format!(" {} ", key),
        Style::default()
            .fg(YELLOW)
            .add_modifier(Modifier::BOLD),
    )
}

fn format_date(dt: &str) -> String {
    if dt.len() >= 10 && dt.is_char_boundary(10) {
        dt[..10].to_string()
    } else {
        dt.chars().take(10).collect()
    }
}

fn format_datetime(dt: &str) -> String {
    if dt.len() >= 16 && dt.is_char_boundary(16) {
        dt[..16].to_string()
    } else {
        dt.chars().take(16).collect()
    }
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}
