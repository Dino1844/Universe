use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;

use crate::db::{ContextItem, TokenUsage};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentTask {
    pub prompt: String,
    pub context: Vec<ContextItem>,
    #[serde(rename = "apiKey")]
    pub api_key: String,
    #[serde(rename = "baseUrl")]
    pub base_url: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Knowledge {
    pub title: String,
    pub summary: String,
    pub key_points: Vec<String>,
    pub details: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentResult {
    pub knowledge: Knowledge,
    #[serde(rename = "tokenUsage")]
    pub token_usage: TokenUsage,
    #[serde(rename = "durationMs")]
    pub duration_ms: i64,
}

#[derive(Debug, Clone)]
pub enum AgentEvent {
    Stream(String),
    ToolCall {
        name: String,
        args: serde_json::Value,
    },
    ToolResult {
        name: String,
        summary: String,
        is_error: bool,
    },
    Done(AgentResult),
    Error(String),
}

#[derive(Debug, Deserialize)]
struct RawEvent {
    #[serde(rename = "type")]
    event_type: String,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    args: Option<serde_json::Value>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default, rename = "isError")]
    is_error: Option<bool>,
    #[serde(default)]
    result: Option<AgentResult>,
    #[serde(default)]
    message: Option<String>,
}

fn agent_script_path() -> PathBuf {
    let exe = std::env::current_exe().expect("cannot get exe path");
    let plugin_dir = exe
        .parent()
        .and_then(|p| {
            if p.ends_with("debug") || p.ends_with("release") {
                p.parent()
            } else {
                Some(p)
            }
        })
        .and_then(|p| p.parent())
        .expect("cannot find plugin root");
    plugin_dir.join("agent").join("dist").join("index.js")
}

pub struct AgentProcess {
    child: Child,
}

impl AgentProcess {
    pub fn spawn(task: &AgentTask) -> Result<(Self, mpsc::Receiver<AgentEvent>)> {
        let script = agent_script_path();
        if !script.exists() {
            anyhow::bail!(
                "Agent script not found at {}. Run `cd agent && npm install && npm run build` first.",
                script.display()
            );
        }

        let mut child = Command::new("node")
            .arg(script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("failed to spawn node agent process")?;

        let task_json = serde_json::to_string(task)?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(task_json.as_bytes())?;
            drop(stdin);
        }

        let (tx, rx) = mpsc::channel();
        let stdout = child.stdout.take().expect("stdout not captured");

        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                let line = match line {
                    Ok(l) => l,
                    Err(_) => break,
                };
                if line.trim().is_empty() {
                    continue;
                }
                let raw: RawEvent = match serde_json::from_str(&line) {
                    Ok(r) => r,
                    Err(_) => continue,
                };
                let event = match raw.event_type.as_str() {
                    "stream" => AgentEvent::Stream(raw.text.unwrap_or_default()),
                    "tool_call" => AgentEvent::ToolCall {
                        name: raw.name.unwrap_or_default(),
                        args: raw.args.unwrap_or(serde_json::Value::Null),
                    },
                    "tool_result" => AgentEvent::ToolResult {
                        name: raw.name.unwrap_or_default(),
                        summary: raw.summary.unwrap_or_default(),
                        is_error: raw.is_error.unwrap_or(false),
                    },
                    "done" => {
                        if let Some(result) = raw.result {
                            let _ = tx.send(AgentEvent::Done(result));
                        }
                        break;
                    }
                    "error" => {
                        let _ = tx.send(AgentEvent::Error(raw.message.unwrap_or_default()));
                        break;
                    }
                    _ => continue,
                };
                if tx.send(event).is_err() {
                    break;
                }
            }
        });

        Ok((Self { child }, rx))
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for AgentProcess {
    fn drop(&mut self) {
        self.kill();
    }
}
