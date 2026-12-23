// tui.rs
// Responsabilidade: interface interativa (ratatui/crossterm) para listar,
// buscar, ativar, injetar e renderizar prévias de templates.

use std::io::Write;
use std::path::Path;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, List, ListItem, ListState, Paragraph, Wrap};

use crate::service::preview;
use crate::service::yaml;
use crate::templates::config::Context;
use crate::templates::model::{ResolvedEntry, Source};
use crate::templates::registry::Registry;
use crate::ui::rich::{self, PreviewLine, TexKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Normal,
    Search,
    PromptInject,
    Help,
}

struct App {
    entries: Vec<String>,
    selected: usize,
    query: String,
    mode: Mode,
    prompt: String,
    status: String,
    status_error: bool,
    preview_scroll: u16,
    should_quit: bool,
}

impl App {
    fn new(registry: &Registry) -> Self {
        let mut app = Self {
            entries: Vec::new(),
            selected: 0,
            query: String::new(),
            mode: Mode::Normal,
            prompt: String::new(),
            status: String::new(),
            status_error: false,
            preview_scroll: 0,
            should_quit: false,
        };
        app.refresh(registry);
        app
    }

    fn refresh(&mut self, registry: &Registry) {
        if self.query.trim().is_empty() {
            self.entries = registry
                .list_sorted()
                .into_iter()
                .map(|entry| entry.entry.id)
                .collect();
        } else {
            self.entries = registry
                .search(&self.query)
                .into_iter()
                .map(|hit| hit.id)
                .collect();
        }
        if self.entries.is_empty() {
            self.selected = 0;
        } else if self.selected >= self.entries.len() {
            self.selected = self.entries.len() - 1;
        }
        self.preview_scroll = 0;
    }

    fn selected_id(&self) -> Option<String> {
        self.entries.get(self.selected).cloned()
    }

    fn selected_entry<'a>(&self, registry: &'a Registry) -> Option<&'a ResolvedEntry> {
        self.selected_id().and_then(|id| registry.get(&id))
    }

    fn set_status(&mut self, message: impl Into<String>, error: bool) {
        self.status = message.into();
        self.status_error = error;
    }
}

pub fn run(ctx: &Context, system_path: &str) -> Result<(), String> {
    let mut registry = Registry::load(ctx)?;
    let mut app = App::new(&registry);
    let mut terminal = ratatui::init();
    let mut result: Result<(), String> = Ok(());

    loop {
        if let Err(e) = terminal.draw(|frame| draw(frame, &app, &registry)) {
            result = Err(format!("erro ao desenhar TUI: {e}"));
            break;
        }
        if app.should_quit {
            break;
        }

        let event = match event::poll(Duration::from_millis(200)) {
            Ok(true) => event::read(),
            Ok(false) => continue,
            Err(e) => {
                result = Err(format!("erro ao ler eventos do terminal: {e}"));
                break;
            }
        };
        let Ok(Event::Key(key)) = event else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }

        // Ação de renderizar prévia suspende a TUI temporariamente.
        if app.mode == Mode::Normal && key.code == KeyCode::Char('r') {
            let Some(entry) = app.selected_entry(&registry).cloned() else {
                app.set_status("Nenhum template selecionado", true);
                continue;
            };
            if entry.missing {
                app.set_status(
                    format!("Arquivo do template '{}' está ausente", entry.entry.id),
                    true,
                );
                continue;
            }
            ratatui::restore();
            println!(
                "Renderizando prévia de '{}' com Quarto (pode levar alguns segundos)...",
                entry.entry.id
            );
            match preview::render_sample(system_path, &entry.path, None, true) {
                Ok(pdf) => println!("[OK] Prévia gerada: {}", pdf.display()),
                Err(e) => eprintln!("[ERROR] {e}"),
            }
            print!("Pressione Enter para voltar à TUI...");
            let _ = std::io::stdout().flush();
            let mut line = String::new();
            let _ = std::io::stdin().read_line(&mut line);
            terminal = ratatui::init();
            app.set_status(format!("Prévia de '{}' concluída", entry.entry.id), false);
            continue;
        }

        handle_key(&mut app, &mut registry, key);
    }

    ratatui::restore();
    result
}

fn handle_key(app: &mut App, registry: &mut Registry, key: KeyEvent) {
    match app.mode {
        Mode::Help => {
            app.mode = Mode::Normal;
        }
        Mode::Search => match key.code {
            KeyCode::Esc | KeyCode::Enter => {
                app.mode = Mode::Normal;
            }
            KeyCode::Backspace => {
                app.query.pop();
                app.selected = 0;
                app.refresh(registry);
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                app.query.clear();
                app.selected = 0;
                app.refresh(registry);
            }
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && !key.modifiers.contains(KeyModifiers::ALT) =>
            {
                app.query.push(c);
                app.selected = 0;
                app.refresh(registry);
            }
            _ => {}
        },
        Mode::PromptInject => match key.code {
            KeyCode::Esc => {
                app.mode = Mode::Normal;
                app.prompt.clear();
            }
            KeyCode::Backspace => {
                app.prompt.pop();
            }
            KeyCode::Enter => {
                let path = app.prompt.trim().to_string();
                if path.is_empty() {
                    app.set_status("Informe o caminho do arquivo .qmd", true);
                } else if let Some(entry) = app.selected_entry(registry).cloned() {
                    match yaml::inject_template_into_file(Path::new(&path), &entry.path) {
                        Ok(written) => {
                            app.set_status(
                                format!(
                                    "Template '{}' injetado em '{}' (template = {})",
                                    entry.entry.id, path, written
                                ),
                                false,
                            );
                            app.mode = Mode::Normal;
                            app.prompt.clear();
                        }
                        Err(e) => app.set_status(e, true),
                    }
                } else {
                    app.set_status("Nenhum template selecionado", true);
                }
            }
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && !key.modifiers.contains(KeyModifiers::ALT) =>
            {
                app.prompt.push(c);
            }
            _ => {}
        },
        Mode::Normal => match key.code {
            KeyCode::Char('q') => {
                app.should_quit = true;
            }
            KeyCode::Esc => {
                if !app.query.is_empty() {
                    app.query.clear();
                    app.selected = 0;
                    app.refresh(registry);
                } else {
                    app.should_quit = true;
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if app.selected > 0 {
                    app.selected -= 1;
                    app.preview_scroll = 0;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if app.selected + 1 < app.entries.len() {
                    app.selected += 1;
                    app.preview_scroll = 0;
                }
            }
            KeyCode::PageUp => {
                app.preview_scroll = app.preview_scroll.saturating_sub(5);
            }
            KeyCode::PageDown => {
                app.preview_scroll = app.preview_scroll.saturating_add(5);
            }
            KeyCode::Char('/') => {
                app.mode = Mode::Search;
            }
            KeyCode::Char('i') => {
                app.mode = Mode::PromptInject;
                app.prompt.clear();
            }
            KeyCode::Char('?') => {
                app.mode = Mode::Help;
            }
            KeyCode::Char('u') => {
                if let Some(id) = app.selected_id() {
                    match registry.set_active(&id) {
                        Ok(active) => app.set_status(format!("Template ativo: {active}"), false),
                        Err(e) => app.set_status(e, true),
                    }
                }
            }
            _ => {}
        },
    }
}

fn draw(frame: &mut Frame, app: &App, registry: &Registry) {
    let area = frame.area();
    let chunks = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(2),
    ])
    .split(area);

    draw_header(frame, chunks[0], registry);
    let main = Layout::horizontal([Constraint::Percentage(38), Constraint::Percentage(62)])
        .split(chunks[1]);
    draw_list(frame, main[0], app, registry);
    draw_preview(frame, main[1], app, registry);
    draw_footer(frame, chunks[2], app);

    if app.mode == Mode::Help {
        draw_help(frame, area);
    }
}

fn draw_header(frame: &mut Frame, area: Rect, registry: &Registry) {
    let active = registry
        .active_id()
        .unwrap_or_else(|| "(nenhum)".to_string());
    let line = Line::from(vec![
        Span::styled(
            " ABNT Engine",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" — Templates  "),
        Span::styled(
            format!("ATIVO: {active} "),
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ),
    ]);
    frame.render_widget(Paragraph::new(line), area);
}

fn draw_list(frame: &mut Frame, area: Rect, app: &App, registry: &Registry) {
    let outer = Block::bordered().title(" Templates ");
    let inner = outer.inner(area);
    frame.render_widget(outer, area);

    let rows = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).split(inner);

    let search_line = match app.mode {
        Mode::Search => Line::from(vec![
            Span::styled(
                "Busca: ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(app.query.clone()),
            Span::styled("█", Style::default().fg(Color::Cyan)),
        ]),
        _ if !app.query.is_empty() => Line::from(vec![
            Span::styled("/ ", Style::default().fg(Color::DarkGray)),
            Span::raw(app.query.clone()),
            Span::styled("  (Esc limpa)", Style::default().fg(Color::DarkGray)),
        ]),
        _ => Line::from(Span::styled(
            "Pressione '/' para buscar",
            Style::default().fg(Color::DarkGray),
        )),
    };
    frame.render_widget(Paragraph::new(search_line), rows[0]);

    let active_id = registry.active_id();
    let items: Vec<ListItem> = app
        .entries
        .iter()
        .filter_map(|id| registry.get(id))
        .map(|entry| {
            let e = &entry.entry;
            let is_active = active_id
                .as_deref()
                .map(|a| a.eq_ignore_ascii_case(&e.id))
                .unwrap_or(false);
            let marker = if is_active {
                Span::styled("● ", Style::default().fg(Color::Green))
            } else if entry.missing {
                Span::styled("! ", Style::default().fg(Color::Red))
            } else {
                Span::raw("  ")
            };
            let badge = match (entry.source, entry.shadows) {
                (Source::Builtin, _) => Span::styled("[b]", Style::default().fg(Color::Cyan)),
                (Source::User, true) => Span::styled("[s]", Style::default().fg(Color::Yellow)),
                (Source::User, false) => Span::styled("[u]", Style::default().fg(Color::Magenta)),
            };
            let line = Line::from(vec![
                marker,
                Span::styled(e.id.clone(), Style::default().add_modifier(Modifier::BOLD)),
                Span::raw(" "),
                badge,
                Span::raw(" "),
                Span::styled(e.name.clone(), Style::default().fg(Color::Gray)),
            ]);
            ListItem::new(line)
        })
        .collect();

    let mut state = ListState::default();
    if !app.entries.is_empty() {
        state.select(Some(app.selected.min(app.entries.len() - 1)));
    }
    let list = List::new(items)
        .block(Block::bordered().title(format!(" {} template(s) ", app.entries.len())))
        .highlight_style(
            Style::default()
                .bg(Color::Indexed(238))
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");
    frame.render_stateful_widget(list, rows[1], &mut state);
}

fn preview_line_to_line(line: PreviewLine) -> Line<'static> {
    match line {
        PreviewLine::Heading(text) => Line::from(Span::styled(
            format!("── {text} ──"),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )),
        PreviewLine::Field(key, value) => Line::from(vec![
            Span::styled(format!("{key}: "), Style::default().fg(Color::Cyan)),
            Span::raw(value),
        ]),
        PreviewLine::Text(text) => {
            Line::from(Span::styled(text, Style::default().fg(Color::DarkGray)))
        }
        PreviewLine::Blank => Line::from(""),
        PreviewLine::Code(text) => {
            let spans: Vec<Span> = rich::tex_spans(&text)
                .into_iter()
                .map(|(chunk, kind)| match kind {
                    TexKind::Normal => Span::raw(chunk),
                    TexKind::Command => Span::styled(chunk, Style::default().fg(Color::Cyan)),
                    TexKind::Variable => Span::styled(chunk, Style::default().fg(Color::Yellow)),
                    TexKind::Comment => Span::styled(chunk, Style::default().fg(Color::DarkGray)),
                })
                .collect();
            Line::from(spans)
        }
    }
}

fn draw_preview(frame: &mut Frame, area: Rect, app: &App, registry: &Registry) {
    let outer = Block::bordered().title(" Preview ");
    let inner = outer.inner(area);
    frame.render_widget(outer, area);

    let Some(entry) = app.selected_entry(registry) else {
        frame.render_widget(
            Paragraph::new("Nenhum template selecionado")
                .style(Style::default().fg(Color::DarkGray)),
            inner,
        );
        return;
    };

    let preview = rich::build_preview(entry, registry.active_id().as_deref());
    let lines: Vec<Line> = preview.into_iter().map(preview_line_to_line).collect();
    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((app.preview_scroll, 0));
    frame.render_widget(paragraph, inner);
}

fn draw_footer(frame: &mut Frame, area: Rect, app: &App) {
    let rows = Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).split(area);

    let hints = Line::from(Span::styled(
        " ↑↓/jk mover · / buscar · u ativar · i injetar em .qmd · r prévia PDF · PgUp/PgDn rolar · ? ajuda · q sair",
        Style::default().fg(Color::DarkGray),
    ));
    frame.render_widget(Paragraph::new(hints), rows[0]);

    let second = if app.mode == Mode::PromptInject {
        Line::from(vec![
            Span::styled(
                "Injetar em (.qmd): ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(app.prompt.clone()),
            Span::styled("█", Style::default().fg(Color::Yellow)),
            Span::styled(
                "  (Enter confirma · Esc cancela)",
                Style::default().fg(Color::DarkGray),
            ),
        ])
    } else if !app.status.is_empty() {
        let style = if app.status_error {
            Style::default().fg(Color::Red)
        } else {
            Style::default().fg(Color::Green)
        };
        Line::from(Span::styled(format!(" {}", app.status), style))
    } else {
        Line::from(Span::styled(
            " O template ativo é usado quando o .qmd não define format.pdf.template.",
            Style::default().fg(Color::DarkGray),
        ))
    };
    frame.render_widget(Paragraph::new(second), rows[1]);
}

fn draw_help(frame: &mut Frame, area: Rect) {
    let vertical = Layout::vertical([
        Constraint::Percentage(20),
        Constraint::Percentage(60),
        Constraint::Percentage(20),
    ])
    .split(area);
    let horizontal = Layout::horizontal([
        Constraint::Percentage(25),
        Constraint::Percentage(50),
        Constraint::Percentage(25),
    ])
    .split(vertical[1]);
    let popup = horizontal[1];

    frame.render_widget(Clear, popup);
    let block = Block::bordered().title(" Ajuda — teclas ");
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let lines = vec![
        Line::from("↑/k, ↓/j        mover seleção"),
        Line::from("/               buscar (full-text + metadados)"),
        Line::from("Enter/Esc       confirmar/cancelar busca"),
        Line::from("u               definir template ativo (persistente)"),
        Line::from("i               injetar template selecionado em um .qmd"),
        Line::from("r               renderizar prévia real em PDF (Quarto)"),
        Line::from("PgUp/PgDn       rolar preview"),
        Line::from("?               abrir/fechar esta ajuda"),
        Line::from("q               sair"),
        Line::from(""),
        Line::from("Qualquer tecla fecha a ajuda."),
    ];
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    #[test]
    fn draw_nao_entra_em_panico() {
        let mut user_dir = std::env::temp_dir();
        user_dir.push(format!("abnt_tui_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&user_dir);
        std::fs::create_dir_all(&user_dir).unwrap();
        let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let ctx = Context::with_dirs(Some(repo), user_dir);
        let registry = Registry::load(&ctx).unwrap();
        let app = App::new(&registry);

        let backend = TestBackend::new(120, 40);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| draw(frame, &app, &registry)).unwrap();
    }
}
