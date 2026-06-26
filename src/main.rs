mod agent;
mod app;
mod db;
mod ui;

use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyCode, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io;
use std::time::Duration;

use app::{App, ContextInputType, NewField, Screen};

fn main() -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let result = run_app(&mut terminal);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;

    result
}

fn run_app(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>) -> Result<()> {
    let mut app = App::new()?;

    loop {
        terminal.draw(|f| ui::draw(f, &mut app))?;

        if app.screen == Screen::AgentRunning && !app.agent_done {
            app.poll_agent();
            if event::poll(Duration::from_millis(100))? {
                if let Event::Key(key) = event::read()? {
                    handle_agent_running_key(&mut app, key)?;
                }
            }
        } else {
            if event::poll(Duration::from_millis(200))? {
                if let Event::Key(key) = event::read()? {
                    handle_key(&mut app, key)?;
                }
            }
        }

        app.clear_expired_status();

        if app.should_quit {
            break;
        }
    }

    Ok(())
}

fn handle_key(app: &mut App, key: event::KeyEvent) -> Result<()> {
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        app.should_quit = true;
        return Ok(());
    }

    match app.screen {
        Screen::EntryList => handle_entry_list_key(app, key),
        Screen::EntryDetail => handle_entry_detail_key(app, key),
        Screen::NewEntry => handle_new_entry_key(app, key),
        Screen::AgentRunning => handle_agent_running_key(app, key),
        Screen::ReviewHistory => handle_review_history_key(app, key),
        Screen::DeleteConfirm => handle_delete_confirm_key(app, key),
    }
}

fn handle_entry_list_key(app: &mut App, key: event::KeyEvent) -> Result<()> {
    if app.filtering {
        match key.code {
            KeyCode::Esc => {
                app.filtering = false;
                app.filter.clear();
                app.refresh_entries();
            }
            KeyCode::Enter => {
                app.filtering = false;
            }
            KeyCode::Char(c) => {
                app.filter.push(c);
                app.refresh_entries();
            }
            KeyCode::Backspace => {
                app.filter.pop();
                app.refresh_entries();
            }
            _ => {}
        }
        return Ok(());
    }

    match key.code {
        KeyCode::Char('q') => app.should_quit = true,
        KeyCode::Char('j') | KeyCode::Down => {
            if app.selected_index < app.entries.len().saturating_sub(1) {
                app.selected_index += 1;
            }
        }
        KeyCode::Char('k') | KeyCode::Up => {
            app.selected_index = app.selected_index.saturating_sub(1);
        }
        KeyCode::Enter => {
            app.open_entry()?;
        }
        KeyCode::Char('n') => {
            app.start_new_entry();
        }
        KeyCode::Char('/') => {
            app.filtering = true;
        }
        _ => {}
    }
    Ok(())
}

fn handle_entry_detail_key(app: &mut App, key: event::KeyEvent) -> Result<()> {
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => app.go_back(),
        KeyCode::Char('e') => {
            if let Some(entry) = app.current_entry.clone() {
                app.start_edit_entry(&entry);
            }
        }
        KeyCode::Char('r') => {
            if let Some(entry) = &app.current_entry {
                let id = entry.id;
                app.run_agent_for_entry(id)?;
            }
        }
        KeyCode::Char('h') => {
            app.open_review_history();
        }
        KeyCode::Char('d') => {
            app.confirm_delete_entry();
        }
        KeyCode::Char('j') | KeyCode::Down => {
            app.detail_scroll = app.detail_scroll.saturating_add(1);
        }
        KeyCode::Char('k') | KeyCode::Up => {
            app.detail_scroll = app.detail_scroll.saturating_sub(1);
        }
        _ => {}
    }
    Ok(())
}

fn handle_new_entry_key(app: &mut App, key: event::KeyEvent) -> Result<()> {
    if app.context_input {
        match key.code {
            KeyCode::Esc => {
                app.context_value.clear();
                app.context_input = false;
            }
            KeyCode::Enter => {
                app.add_context_item();
                app.context_input = false;
            }
            KeyCode::Tab => {
                app.context_input = false;
                app.new_field = NewField::Prompt;
            }
            KeyCode::Char(c) => {
                app.context_value.push(c);
            }
            KeyCode::Backspace => {
                app.context_value.pop();
            }
            KeyCode::Down => {
                app.context_type = app.context_type.next();
            }
            KeyCode::Up => {
                app.context_type = app.context_type.prev();
            }
            _ => {}
        }
        return Ok(());
    }

    match key.code {
        KeyCode::Esc => {
            app.go_back();
        }
        KeyCode::Tab => {
            app.new_field = match app.new_field {
                NewField::Prompt => NewField::Context,
                NewField::Context => NewField::Prompt,
            };
        }
        _ if app.new_field == NewField::Prompt => match key.code {
            KeyCode::Char(c) => app.new_prompt.push(c),
            KeyCode::Backspace => {
                app.new_prompt.pop();
            }
            _ => {}
        },
        _ if app.new_field == NewField::Context => match key.code {
            KeyCode::Char('p') => {
                app.submit_entry()?;
            }
            KeyCode::Char('a') | KeyCode::Char('n') => {
                app.context_input = true;
                app.context_value.clear();
                app.context_type = ContextInputType::Url;
            }
            KeyCode::Char('d') => {
                if !app.new_context.is_empty() && app.context_selected < app.new_context.len() {
                    app.new_context.remove(app.context_selected);
                    if app.context_selected >= app.new_context.len() && app.context_selected > 0 {
                        app.context_selected -= 1;
                    }
                    app.set_status("Context item removed");
                }
            }
            KeyCode::Char('j') | KeyCode::Down => {
                if app.context_selected < app.new_context.len().saturating_sub(1) {
                    app.context_selected += 1;
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                app.context_selected = app.context_selected.saturating_sub(1);
            }
            _ => {}
        },
        _ => {}
    }

    Ok(())
}

fn handle_agent_running_key(app: &mut App, key: event::KeyEvent) -> Result<()> {
    app.poll_agent();

    match key.code {
        KeyCode::Char('j') | KeyCode::Down => {
            app.agent_scroll = app.agent_scroll.saturating_add(1);
            app.agent_auto_scroll = false;
        }
        KeyCode::Char('k') | KeyCode::Up => {
            app.agent_scroll = app.agent_scroll.saturating_sub(1);
            app.agent_auto_scroll = false;
        }
        KeyCode::End => {
            let total: usize = app.agent_log.iter().map(|e| e.visual_lines()).sum();
            app.agent_scroll = total.saturating_sub(1);
            app.agent_auto_scroll = true;
        }
        KeyCode::Enter if app.agent_done => {
            app.finish_agent_view();
        }
        KeyCode::Esc if app.agent_done => {
            app.finish_agent_view();
        }
        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            if let Some(mut proc) = app.agent_process.take() {
                proc.kill();
            }
            app.agent_events
                .push("[ABORTED] Agent killed by user".to_string());
            app.agent_log
                .push(app::AgentLogEntry::Aborted("Agent killed by user".to_string()));
            app.agent_done = true;
        }
        _ => {}
    }
    Ok(())
}

fn handle_review_history_key(app: &mut App, key: event::KeyEvent) -> Result<()> {
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => app.go_back(),
        KeyCode::Char('j') | KeyCode::Down => {
            if app.review_index < app.current_reviews.len().saturating_sub(1) {
                app.review_index += 1;
            }
        }
        KeyCode::Char('k') | KeyCode::Up => {
            app.review_index = app.review_index.saturating_sub(1);
        }
        KeyCode::Char('d') => {
            app.confirm_delete_review();
        }
        _ => {}
    }
    Ok(())
}

fn handle_delete_confirm_key(app: &mut App, key: event::KeyEvent) -> Result<()> {
    match key.code {
        KeyCode::Char('y') => {
            app.execute_delete()?;
        }
        KeyCode::Char('n') | KeyCode::Esc => {
            app.cancel_delete();
        }
        _ => {}
    }
    Ok(())
}
