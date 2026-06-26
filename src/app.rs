use anyhow::Result;
use std::sync::mpsc;

use crate::agent::{AgentEvent, AgentProcess, AgentResult, AgentTask};
use crate::db::{ContextItem, Database, Entry, Review};

#[derive(Debug, Clone, PartialEq)]
pub enum Screen {
    EntryList,
    EntryDetail,
    NewEntry,
    AgentRunning,
    ReviewHistory,
    DeleteConfirm,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DeleteTarget {
    Entry(i64),
    Review(i64),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ContextInputType {
    Url,
    Repo,
    Path,
}

impl ContextInputType {
    pub fn label(&self) -> &str {
        match self {
            Self::Url => "URL",
            Self::Repo => "Repo",
            Self::Path => "Path",
        }
    }

    pub fn to_db_type(&self) -> String {
        match self {
            Self::Url => "url".to_string(),
            Self::Repo => "repo".to_string(),
            Self::Path => "path".to_string(),
        }
    }

    pub fn from_db_type(s: &str) -> Self {
        match s {
            "repo" => Self::Repo,
            "path" => Self::Path,
            _ => Self::Url,
        }
    }

    pub fn next(&self) -> Self {
        match self {
            Self::Url => Self::Repo,
            Self::Repo => Self::Path,
            Self::Path => Self::Url,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            Self::Url => Self::Path,
            Self::Repo => Self::Url,
            Self::Path => Self::Repo,
        }
    }
}

struct ClaudeSettings {
    api_key: String,
    base_url: String,
    model: String,
}

impl Default for ClaudeSettings {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            base_url: String::new(),
            model: "claude-sonnet-4-20250514".to_string(),
        }
    }
}

pub enum AgentLogEntry {
    AiText(String),
    ToolCall { name: String, args: String },
    ToolResult { content: String, is_error: bool },
    Done(String),
    Error(String),
    Aborted(String),
    Info(String),
}

impl AgentLogEntry {
    pub fn visual_lines(&self) -> usize {
        match self {
            Self::AiText(t) => t.lines().count().max(1),
            Self::ToolCall { .. } => 1,
            Self::ToolResult { content, .. } => content.lines().count().max(1),
            Self::Done(_) | Self::Error(_) | Self::Aborted(_) | Self::Info(_) => 1,
        }
    }
}

pub struct App {
    pub db: Database,
    pub screen: Screen,
    pub entries: Vec<Entry>,
    pub selected_index: usize,
    pub filter: String,
    pub filtering: bool,

    pub current_entry: Option<Entry>,
    pub current_reviews: Vec<Review>,
    pub review_index: usize,
    pub detail_scroll: usize,

    pub new_prompt: String,
    pub new_context: Vec<(ContextInputType, String)>,
    pub new_field: NewField,
    pub editing_entry_id: Option<i64>,
    pub context_type: ContextInputType,
    pub context_value: String,
    pub context_input: bool,
    pub context_selected: usize,

    pub agent_events: Vec<String>,
    pub agent_log: Vec<AgentLogEntry>,
    pub agent_scroll: usize,
    pub agent_auto_scroll: bool,
    pub agent_process: Option<AgentProcess>,
    pub agent_rx: Option<mpsc::Receiver<AgentEvent>>,
    pub agent_result: Option<AgentResult>,
    pub agent_done: bool,

    pub delete_target: Option<DeleteTarget>,
    pub delete_source: Option<Screen>,

    pub status_msg: Option<String>,
    pub status_time: Option<std::time::Instant>,

    pub api_key: String,
    pub base_url: String,
    pub model: String,
    pub should_quit: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NewField {
    Prompt,
    Context,
}

pub fn truncate_chars(s: &str, max: usize) -> String {
    let mut count = 0usize;
    let mut last_boundary = 0usize;
    for (i, ch) in s.char_indices() {
        if count >= max {
            return format!("{}...", &s[..last_boundary]);
        }
        count += 1;
        last_boundary = i + ch.len_utf8();
    }
    s.to_string()
}

pub fn flatten_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last_was_ws = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !last_was_ws && !out.is_empty() {
                out.push(' ');
                last_was_ws = true;
            }
        } else {
            out.push(ch);
            last_was_ws = false;
        }
    }
    out.trim().to_string()
}

impl App {
    pub fn new() -> Result<Self> {
        let db = Database::open()?;
        let entries = db.list_entries(None)?;

        let settings = Self::load_claude_settings();
        let api_key = std::env::var("ANTHROPIC_API_KEY")
            .or_else(|_| std::env::var("ANTHROPIC_AUTH_TOKEN"))
            .unwrap_or_else(|_| settings.api_key.clone());
        let base_url = std::env::var("ANTHROPIC_BASE_URL")
            .unwrap_or(settings.base_url);
        let model = std::env::var("KB_MODEL")
            .or_else(|_| std::env::var("ANTHROPIC_MODEL"))
            .unwrap_or(settings.model);

        Ok(Self {
            db,
            screen: Screen::EntryList,
            entries,
            selected_index: 0,
            filter: String::new(),
            filtering: false,
            current_entry: None,
            current_reviews: Vec::new(),
            review_index: 0,
            detail_scroll: 0,
            new_prompt: String::new(),
            new_context: Vec::new(),
            new_field: NewField::Prompt,
            editing_entry_id: None,
            context_type: ContextInputType::Url,
            context_value: String::new(),
            context_input: false,
            context_selected: 0,
            agent_events: Vec::new(),
            agent_log: Vec::new(),
            agent_scroll: 0,
            agent_auto_scroll: true,
            agent_process: None,
            agent_rx: None,
            agent_result: None,
            agent_done: false,
            delete_target: None,
            delete_source: None,
            status_msg: None,
            status_time: None,
            api_key,
            base_url,
            model,
            should_quit: false,
        })
    }

    fn load_claude_settings() -> ClaudeSettings {
        let path = dirs::home_dir()
            .map(|h| h.join(".claude").join("settings.json"));
        let Some(path) = path else {
            return ClaudeSettings::default();
        };
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return ClaudeSettings::default();
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) else {
            return ClaudeSettings::default();
        };
        let env = json.get("env").cloned().unwrap_or_default();
        ClaudeSettings {
            api_key: env.get("ANTHROPIC_API_KEY")
                .or_else(|| env.get("ANTHROPIC_AUTH_TOKEN"))
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            base_url: env.get("ANTHROPIC_BASE_URL")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            model: json.get("model")
                .or_else(|| env.get("ANTHROPIC_MODEL"))
                .and_then(|v| v.as_str())
                .unwrap_or("claude-sonnet-4-20250514")
                .to_string(),
        }
    }

    pub fn set_status(&mut self, msg: &str) {
        self.status_msg = Some(msg.to_string());
        self.status_time = Some(std::time::Instant::now());
    }

    pub fn clear_expired_status(&mut self) {
        if let Some(t) = self.status_time {
            if t.elapsed().as_secs() > 3 {
                self.status_msg = None;
                self.status_time = None;
            }
        }
    }

    pub fn refresh_entries(&mut self) {
        let q = if self.filter.is_empty() {
            None
        } else {
            Some(self.filter.as_str())
        };
        self.entries = self.db.list_entries(q).unwrap_or_default();
        if self.selected_index >= self.entries.len() {
            self.selected_index = self.entries.len().saturating_sub(1);
        }
    }

    pub fn open_entry(&mut self) -> Result<()> {
        if let Some(entry) = self.entries.get(self.selected_index) {
            let entry = self.db.get_entry(entry.id)?.unwrap();
            let reviews = self.db.list_reviews(entry.id)?;
            self.current_entry = Some(entry);
            self.current_reviews = reviews;
            self.review_index = 0;
            self.detail_scroll = 0;
            self.screen = Screen::EntryDetail;
        }
        Ok(())
    }

    pub fn start_new_entry(&mut self) {
        self.new_prompt.clear();
        self.new_context.clear();
        self.new_field = NewField::Prompt;
        self.context_type = ContextInputType::Url;
        self.context_value.clear();
        self.context_input = false;
        self.context_selected = 0;
        self.editing_entry_id = None;
        self.screen = Screen::NewEntry;
    }

    pub fn start_edit_entry(&mut self, entry: &Entry) {
        self.new_prompt = entry.prompt.clone();
        self.new_context = entry
            .context
            .iter()
            .map(|c| {
                (
                    ContextInputType::from_db_type(&c.kind),
                    c.value.clone(),
                )
            })
            .collect();
        self.new_field = NewField::Prompt;
        self.context_type = ContextInputType::Url;
        self.context_value.clear();
        self.context_input = false;
        self.context_selected = 0;
        self.editing_entry_id = Some(entry.id);
        self.screen = Screen::NewEntry;
    }

    pub fn add_context_item(&mut self) {
        if !self.context_value.trim().is_empty() {
            self.new_context
                .push((self.context_type.clone(), self.context_value.trim().to_string()));
            self.context_value.clear();
            self.set_status("Context item added");
        }
    }

    pub fn submit_entry(&mut self) -> Result<()> {
        if self.new_prompt.trim().is_empty() {
            self.set_status("Prompt cannot be empty");
            return Ok(());
        }

        let context_items: Vec<ContextItem> = self
            .new_context
            .iter()
            .map(|(t, v)| ContextItem {
                kind: t.to_db_type(),
                value: v.clone(),
            })
            .collect();

        if let Some(id) = self.editing_entry_id.take() {
            self.db
                .update_entry(id, self.new_prompt.trim(), &context_items)?;
            self.refresh_entries();
            if let Some(updated) = self.db.get_entry(id)? {
                self.current_entry = Some(updated);
            }
            self.current_reviews = self.db.list_reviews(id).unwrap_or_default();
            self.set_status("Entry updated");
            self.screen = Screen::EntryDetail;
            return Ok(());
        }

        if self.api_key.is_empty() {
            self.set_status("ANTHROPIC_API_KEY not set");
            return Ok(());
        }

        let entry_id = self.db.insert_entry(self.new_prompt.trim(), &context_items)?;
        self.run_agent_for_entry(entry_id)?;
        Ok(())
    }

    pub fn run_agent_for_entry(&mut self, entry_id: i64) -> Result<()> {
        let entry = self.db.get_entry(entry_id)?;
        let Some(entry) = entry else {
            self.set_status("Entry not found");
            return Ok(());
        };

        let task = AgentTask {
            prompt: entry.prompt.clone(),
            context: entry.context.clone(),
            api_key: self.api_key.clone(),
            base_url: self.base_url.clone(),
            model: self.model.clone(),
        };

        let (process, rx) = AgentProcess::spawn(&task)?;
        self.agent_process = Some(process);
        self.agent_rx = Some(rx);
        self.agent_events.clear();
        self.agent_log.clear();
        self.agent_scroll = 0;
        self.agent_auto_scroll = true;
        self.agent_result = None;
        self.agent_done = false;
        self.current_entry = Some(entry);
        self.screen = Screen::AgentRunning;
        Ok(())
    }

    pub fn poll_agent(&mut self) {
        let rx = match &self.agent_rx {
            Some(rx) => rx,
            None => return,
        };

        let mut got_new = false;
        loop {
            match rx.try_recv() {
                Ok(event) => {
                    got_new = true;
                    match event {
                        AgentEvent::Stream(text) => {
                            self.agent_events.push(format!("[AI] {}", text));
                            self.agent_log.push(AgentLogEntry::AiText(text));
                        }
                        AgentEvent::ToolCall { name, args } => {
                            let args_str = serde_json::to_string(&args).unwrap_or_default();
                            let flat = flatten_ws(&args_str);
                            self.agent_events
                                .push(format!("[TOOL] {}({})", name, flat));
                            self.agent_log.push(AgentLogEntry::ToolCall {
                                name: name.clone(),
                                args: flat,
                            });
                        }
                        AgentEvent::ToolResult {
                            name,
                            summary,
                            is_error,
                        } => {
                            let prefix = if is_error { "ERROR" } else { "OK" };
                            self.agent_events
                                .push(format!("[{}] {} => {}", prefix, name, summary));
                            self.agent_log.push(AgentLogEntry::ToolResult {
                                content: summary,
                                is_error,
                            });
                        }
                        AgentEvent::Done(result) => {
                            let done_msg = format!(
                                "{}  ·  {} / {} tok  ·  {:.1}s",
                                result.knowledge.title,
                                result.token_usage.input,
                                result.token_usage.output,
                                result.duration_ms as f64 / 1000.0,
                            );
                            self.agent_events.push(format!("[DONE] {}", done_msg));
                            self.agent_log.push(AgentLogEntry::Done(done_msg));
                            self.agent_done = true;
                            if let Some(entry) = &self.current_entry {
                                let _ = self.db.insert_review(
                                    entry.id,
                                    &format!(
                                        "# {}\n\n{}\n\n## Key Points\n{}\n\n## Details\n{}",
                                        result.knowledge.title,
                                        result.knowledge.summary,
                                        result
                                            .knowledge
                                            .key_points
                                            .iter()
                                            .map(|p| format!("- {}", p))
                                            .collect::<Vec<_>>()
                                            .join("\n"),
                                        result.knowledge.details,
                                    ),
                                    Some(&crate::db::TokenUsage {
                                        input: result.token_usage.input,
                                        output: result.token_usage.output,
                                    }),
                                    Some(result.duration_ms),
                                );
                                self.current_reviews =
                                    self.db.list_reviews(entry.id).unwrap_or_default();
                            }
                            self.agent_result = Some(result);
                            self.agent_process = None;
                        }
                        AgentEvent::Error(msg) => {
                            self.agent_events.push(format!("[ERROR] {}", msg));
                            self.agent_log.push(AgentLogEntry::Error(msg));
                            self.agent_done = true;
                            self.agent_process = None;
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    if !self.agent_done {
                        self.agent_events
                            .push("[WARN] Agent disconnected".to_string());
                        self.agent_log
                            .push(AgentLogEntry::Info("Agent disconnected".to_string()));
                        self.agent_done = true;
                        self.agent_process = None;
                        got_new = true;
                    }
                    break;
                }
            }
        }

        if got_new && self.agent_auto_scroll {
            let total_lines: usize = self.agent_log.iter().map(|e| e.visual_lines()).sum();
            self.agent_scroll = total_lines.saturating_sub(1);
        }
    }

    pub fn finish_agent_view(&mut self) {
        self.detail_scroll = 0;
        self.screen = Screen::EntryDetail;
    }

    pub fn open_review_history(&mut self) {
        self.review_index = 0;
        self.screen = Screen::ReviewHistory;
    }

    pub fn confirm_delete_entry(&mut self) {
        if let Some(entry) = &self.current_entry {
            self.delete_target = Some(DeleteTarget::Entry(entry.id));
            self.delete_source = Some(self.screen.clone());
            self.screen = Screen::DeleteConfirm;
        }
    }

    pub fn confirm_delete_review(&mut self) {
        if let Some(review) = self.current_reviews.get(self.review_index) {
            self.delete_target = Some(DeleteTarget::Review(review.id));
            self.delete_source = Some(self.screen.clone());
            self.screen = Screen::DeleteConfirm;
        }
    }

    pub fn execute_delete(&mut self) -> Result<()> {
        match &self.delete_target {
            Some(DeleteTarget::Entry(id)) => {
                self.db.delete_entry(*id)?;
                self.set_status("Entry deleted");
                self.current_entry = None;
                self.current_reviews.clear();
                self.refresh_entries();
                self.screen = Screen::EntryList;
            }
            Some(DeleteTarget::Review(id)) => {
                self.db.delete_review(*id)?;
                self.set_status("Review deleted");
                if let Some(entry) = &self.current_entry {
                    self.current_reviews =
                        self.db.list_reviews(entry.id).unwrap_or_default();
                    if self.review_index >= self.current_reviews.len() {
                        self.review_index = self.current_reviews.len().saturating_sub(1);
                    }
                }
                self.screen = self
                    .delete_source
                    .clone()
                    .unwrap_or(Screen::ReviewHistory);
            }
            None => {}
        }
        self.delete_target = None;
        self.delete_source = None;
        Ok(())
    }

    pub fn cancel_delete(&mut self) {
        self.screen = self
            .delete_source
            .clone()
            .unwrap_or(Screen::EntryDetail);
        self.delete_target = None;
        self.delete_source = None;
    }

    pub fn go_back(&mut self) {
        match self.screen {
            Screen::EntryDetail => {
                self.current_entry = None;
                self.current_reviews.clear();
                self.screen = Screen::EntryList;
            }
            Screen::NewEntry => {
                let editing = self.editing_entry_id.take().is_some();
                if editing && self.current_entry.is_some() {
                    self.screen = Screen::EntryDetail;
                } else {
                    self.screen = Screen::EntryList;
                }
            }
            Screen::AgentRunning if self.agent_done => {
                self.detail_scroll = 0;
                self.screen = Screen::EntryDetail;
            }
            Screen::ReviewHistory => {
                self.screen = Screen::EntryDetail;
            }
            Screen::DeleteConfirm => {
                self.cancel_delete();
            }
            _ => {}
        }
    }
}
