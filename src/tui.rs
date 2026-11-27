//! `toolbook tui`: the status table, filled in live, with a detail pane and a guarded update.

use crate::kinds;
use crate::manifest::Tool;
use crate::pretty::SPINNER;
use crate::status::{self, Row};
use crate::update::{self, Plan};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::{DefaultTerminal, Frame};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

const VERSION_WIDTH: usize = 12;
const STATE_WIDTH: usize = 10;
const LOG_HEIGHT: u16 = 7;
const LOG_LIMIT: usize = 500;
const HINTS: &str = " j/k move  ⏎ details  u update  r refresh  q quit";

/// One manifest tool and, once its lookups finish, its row.
struct Entry {
    tool: Tool,
    row: Option<Row>,
}

/// Something a background thread reports back.
pub enum Msg {
    Row { epoch: u64, idx: usize, row: Row },
    Line(String),
    Done { idx: usize, code: u8 },
}

/// What the event loop must do after a key or a message.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Quit,
    /// Every row was reset; check them all again.
    Refresh,
    /// The user confirmed: run this tool's update.
    Update(usize),
    /// An update finished; check this tool again.
    Recheck(usize),
}

struct Confirm {
    idx: usize,
    command: String,
}

pub struct App {
    entries: Vec<Entry>,
    manifest: String,
    outdated_only: bool,
    /// Position in `visible()`.
    selected: usize,
    detail: bool,
    confirm: Option<Confirm>,
    log: Vec<String>,
    log_title: String,
    updating: Option<usize>,
    notice: Option<String>,
    epoch: u64,
    tick: usize,
}

impl App {
    pub fn new(mut tools: Vec<Tool>, manifest: String) -> Self {
        tools.sort_by(|a, b| a.name.cmp(&b.name));
        Self {
            entries: tools
                .into_iter()
                .map(|tool| Entry { tool, row: None })
                .collect(),
            manifest,
            outdated_only: false,
            selected: 0,
            detail: false,
            confirm: None,
            log: Vec::new(),
            log_title: String::new(),
            updating: None,
            notice: None,
            epoch: 0,
            tick: 0,
        }
    }

    fn tools(&self) -> Vec<Tool> {
        self.entries.iter().map(|e| e.tool.clone()).collect()
    }

    /// Entry indexes on screen: all of them, or only the outdated ones.
    fn visible(&self) -> Vec<usize> {
        (0..self.entries.len())
            .filter(|&i| {
                !self.outdated_only
                    || self.entries[i]
                        .row
                        .as_ref()
                        .is_some_and(|r| r.state == "outdated")
            })
            .collect()
    }

    fn selected_entry(&self) -> Option<usize> {
        self.visible().get(self.selected).copied()
    }

    fn clamp(&mut self) {
        let len = self.visible().len();
        self.selected = self.selected.min(len.saturating_sub(1));
    }

    fn pending(&self) -> usize {
        self.entries.iter().filter(|e| e.row.is_none()).count()
    }

    pub fn tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
    }

    fn push_log(&mut self, line: &str) {
        self.log.push(sanitize(line));
        if self.log.len() > LOG_LIMIT {
            self.log.remove(0);
        }
    }

    /// Applies one background message.
    pub fn apply(&mut self, msg: Msg) -> Action {
        match msg {
            Msg::Row { epoch, idx, row } => {
                if epoch == self.epoch {
                    self.entries[idx].row = Some(row);
                    self.clamp();
                }
                Action::None
            }
            Msg::Line(line) => {
                self.push_log(&line);
                Action::None
            }
            Msg::Done { idx, code } => {
                self.updating = None;
                self.log_title = format!("update {} · exit {code}", self.entries[idx].tool.name);
                self.entries[idx].row = None;
                Action::Recheck(idx)
            }
        }
    }

    /// Applies one key press.
    pub fn on_key(&mut self, key: KeyEvent) -> Action {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Action::Quit;
        }
        self.notice = None;
        if let Some(confirm) = self.confirm.take() {
            return match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => self.start_update(&confirm),
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                    let name = &self.entries[confirm.idx].tool.name;
                    self.notice = Some(format!("update of {name} cancelled"));
                    Action::None
                }
                _ => {
                    self.confirm = Some(confirm);
                    Action::None
                }
            };
        }
        match key.code {
            KeyCode::Char('q') => self.quit(),
            KeyCode::Esc if self.detail => {
                self.detail = false;
                Action::None
            }
            KeyCode::Esc => self.quit(),
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Home | KeyCode::Char('g') => self.step(isize::MIN / 2),
            KeyCode::End | KeyCode::Char('G') => self.step(isize::MAX / 2),
            KeyCode::Enter => {
                self.detail = !self.detail && self.selected_entry().is_some();
                Action::None
            }
            KeyCode::Char('o') => self.toggle_outdated(),
            KeyCode::Char('u') => self.ask_update(),
            KeyCode::Char('r') => {
                self.epoch += 1;
                self.entries.iter_mut().for_each(|e| e.row = None);
                self.clamp();
                Action::Refresh
            }
            _ => Action::None,
        }
    }

    fn quit(&mut self) -> Action {
        if self.updating.is_some() {
            self.notice = Some("an update is running: wait for it, or Ctrl-C to quit now".into());
            Action::None
        } else {
            Action::Quit
        }
    }

    fn step(&mut self, delta: isize) -> Action {
        let last = self.visible().len().saturating_sub(1) as isize;
        self.selected = (self.selected as isize)
            .saturating_add(delta)
            .clamp(0, last) as usize;
        Action::None
    }

    fn toggle_outdated(&mut self) -> Action {
        let current = self.selected_entry();
        self.outdated_only = !self.outdated_only;
        let visible = self.visible();
        self.selected = current
            .and_then(|c| visible.iter().position(|&i| i == c))
            .unwrap_or(self.selected);
        self.clamp();
        Action::None
    }

    fn ask_update(&mut self) -> Action {
        let Some(idx) = self.selected_entry() else {
            return Action::None;
        };
        let tool = &self.entries[idx].tool;
        if self.updating.is_some() {
            self.notice = Some("an update is already running".into());
            return Action::None;
        }
        match update::plan(tool) {
            Plan::Held(reason) => self.notice = Some(update::held_line(tool, &reason)),
            Plan::NoCommand => {
                self.notice = Some(format!(
                    "{} has no update command in the manifest",
                    tool.name
                ));
            }
            Plan::Run(command) => self.confirm = Some(Confirm { idx, command }),
        }
        Action::None
    }

    fn start_update(&mut self, confirm: &Confirm) -> Action {
        self.updating = Some(confirm.idx);
        self.log.clear();
        self.log_title = format!("update {}", self.entries[confirm.idx].tool.name);
        Action::Update(confirm.idx)
    }
}

/// Drops terminal control sequences and control characters from a line of command output,
/// so a tool's colours or progress bars cannot corrupt the screen.
fn sanitize(line: &str) -> String {
    let line = line.trim_end_matches('\r');
    let line = line.rsplit('\r').next().unwrap_or(line); // a progress bar: keep its last frame
    let mut out = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.next() {
                Some('[') => {
                    for n in chars.by_ref() {
                        if ('\x40'..='\x7e').contains(&n) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    while let Some(n) = chars.next() {
                        if n == '\x07' || (n == '\x1b' && chars.next() == Some('\\')) {
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\t' => out.push_str("    "),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn dim() -> Style {
    Style::new().add_modifier(Modifier::DIM)
}

/// One accent for the selection; ANSI colours so the terminal theme decides the shade.
fn accent() -> Style {
    Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
}

fn bold() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}

fn state_style(state: &str) -> Style {
    Style::new().fg(match state {
        "current" => Color::Green,
        "outdated" => Color::Yellow,
        "held" => Color::Blue,
        _ => Color::Red,
    })
}

/// Pads or cuts `s` to exactly `width` cells.
fn fit(s: &str, width: usize) -> String {
    let n = s.chars().count();
    if n <= width {
        format!("{s}{}", " ".repeat(width - n))
    } else {
        let head: String = s.chars().take(width.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

/// Cuts `s` from the left to fit `max` cells, so the end of a path stays visible.
fn clip_left(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_string();
    }
    let tail: String = s.chars().skip(n - max.saturating_sub(1)).collect();
    format!("…{tail}")
}

fn row_line(app: &App, idx: usize, name_w: usize, kind_w: usize, selected: bool) -> Line<'static> {
    let entry = &app.entries[idx];
    let marker = Span::styled(if selected { "▸ " } else { "  " }, accent());
    let name = Span::styled(
        fit(&entry.tool.name, name_w + 2),
        if selected { accent() } else { bold() },
    );
    let kind = Span::styled(fit(&entry.tool.kind, kind_w + 2), dim());
    let Some(row) = &entry.row else {
        let spin = SPINNER[(app.tick + idx) % SPINNER.len()];
        return Line::from(vec![
            marker,
            name,
            kind,
            Span::styled(fit("", 2 * (VERSION_WIDTH + 2)), dim()),
            Span::styled(format!("{spin} checking"), dim()),
        ]);
    };
    let dash = |s: &str| {
        if s.is_empty() {
            "-".to_string()
        } else {
            s.to_string()
        }
    };
    let latest_style = if row.state == "outdated" {
        Style::new().fg(Color::Yellow)
    } else {
        Style::new()
    };
    let detail = match row.state.as_str() {
        "unknown" if !row.reason.is_empty() => &row.reason,
        "held" if !row.hold.is_empty() => &row.hold,
        _ => &row.repo,
    };
    Line::from(vec![
        marker,
        name,
        kind,
        Span::raw(fit(&dash(&row.installed), VERSION_WIDTH + 2)),
        Span::styled(fit(&dash(&row.latest), VERSION_WIDTH + 2), latest_style),
        Span::styled(fit(&row.state, STATE_WIDTH), state_style(&row.state)),
        Span::styled(detail.clone(), dim()),
    ])
}

fn head_line(app: &App) -> Line<'static> {
    let mut spans = vec![Span::styled(" toolbook", accent()), Span::raw("  ")];
    let pending = app.pending();
    if pending > 0 {
        let total = app.entries.len();
        spans.push(Span::styled(SPINNER[app.tick % SPINNER.len()], accent()));
        spans.push(Span::raw(format!(" checking {}/{total}", total - pending)));
    } else {
        let states = app
            .entries
            .iter()
            .filter_map(|e| e.row.as_ref().map(|r| r.state.as_str()));
        let parts = status::summary_parts(app.entries.len(), states);
        for (i, (text, state)) in parts.into_iter().enumerate() {
            if i > 0 {
                spans.push(Span::styled(" · ", dim()));
            }
            spans.push(Span::styled(
                text,
                if state.is_empty() {
                    bold()
                } else {
                    state_style(state)
                },
            ));
        }
    }
    if app.outdated_only {
        spans.push(Span::styled("  [outdated only]", accent()));
    }
    Line::from(spans)
}

fn detail_lines(app: &App, idx: usize) -> Vec<Line<'static>> {
    let entry = &app.entries[idx];
    let tool = &entry.tool;
    let field = |label: &str, value: String, style: Style| {
        Line::from(vec![
            Span::styled(format!(" {label:<11}"), dim()),
            Span::styled(value, style),
        ])
    };
    let plain = Style::new();
    let mut lines = vec![field("kind", tool.kind.clone(), plain)];
    for (label, value) in [
        ("package", tool.package()),
        ("repo", tool.repo()),
        ("path", tool.path()),
    ] {
        if !value.is_empty() {
            lines.push(field(label, value.to_string(), plain));
        }
    }
    let cmd = |c: Option<String>| c.unwrap_or_else(|| "none".to_string());
    lines.push(field("installed", cmd(kinds::installed_cmd(tool)), plain));
    lines.push(field("latest", cmd(kinds::latest_cmd(tool)), plain));
    lines.push(field("update", cmd(kinds::update_cmd(tool)), plain));
    if let Some(check) = tool.check_cmd() {
        lines.push(field("check", check.to_string(), plain));
    }
    if let Some(notes) = tool
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        lines.push(field("notes", notes.to_string(), plain));
    }
    if let Some(reason) = tool.hold_reason() {
        lines.push(field("hold", reason.to_string(), state_style("held")));
    }
    if let Some(row) = entry.row.as_ref().filter(|r| !r.reason.is_empty()) {
        lines.push(field("problem", row.reason.clone(), state_style("unknown")));
    }
    lines
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width: width.min(area.width),
        height: height.min(area.height),
    }
}

pub fn draw(frame: &mut Frame, app: &App) {
    let visible = app.visible();
    let detail = app
        .detail
        .then(|| visible.get(app.selected).copied())
        .flatten();
    let detail_lines = detail.map(|i| detail_lines(app, i)).unwrap_or_default();
    let detail_h = if detail_lines.is_empty() {
        0
    } else {
        detail_lines.len() as u16 + 1
    };
    let log_h = if app.log.is_empty() && app.log_title.is_empty() {
        0
    } else {
        LOG_HEIGHT
    };
    // The table is as tall as its rows, so the detail and log panes sit right under it.
    let room = frame.area().height.saturating_sub(3 + detail_h + log_h);
    let body_h = (visible.len().max(1) as u16).min(room.max(3));
    let [head, columns, body, detail_area, log_area, _, hints] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(body_h),
        Constraint::Length(detail_h),
        Constraint::Length(log_h),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    frame.render_widget(Paragraph::new(head_line(app)), head);
    let used = head_line(app).width() as u16;
    let room = head.width.saturating_sub(used + 2) as usize;
    frame.render_widget(
        Paragraph::new(Line::styled(clip_left(&app.manifest, room), dim()))
            .alignment(Alignment::Right),
        head,
    );

    let name_w = app
        .entries
        .iter()
        .map(|e| e.tool.name.chars().count())
        .max()
        .unwrap_or(4)
        .max(4);
    let kind_w = app
        .entries
        .iter()
        .map(|e| e.tool.kind.chars().count())
        .max()
        .unwrap_or(4)
        .max(4);
    frame.render_widget(
        Paragraph::new(Line::styled(
            format!(
                "  {}{}{}{}{}DETAIL",
                fit("NAME", name_w + 2),
                fit("KIND", kind_w + 2),
                fit("INSTALLED", VERSION_WIDTH + 2),
                fit("LATEST", VERSION_WIDTH + 2),
                fit("STATE", STATE_WIDTH),
            ),
            dim(),
        )),
        columns,
    );

    if visible.is_empty() {
        let text = if app.pending() > 0 {
            "  checking tools…"
        } else if app.outdated_only {
            "  nothing is outdated  ·  o shows every tool"
        } else {
            "  no tools in the manifest"
        };
        frame.render_widget(Paragraph::new(Line::styled(text, dim())), body);
    } else {
        let height = body.height as usize;
        let offset = (app.selected + 1).saturating_sub(height.max(1));
        let lines: Vec<Line> = visible
            .iter()
            .enumerate()
            .skip(offset)
            .take(height)
            .map(|(pos, &i)| row_line(app, i, name_w, kind_w, pos == app.selected))
            .collect();
        frame.render_widget(Paragraph::new(lines), body);
    }

    if let Some(i) = detail {
        let tool = &app.entries[i].tool;
        let block = Block::new()
            .borders(Borders::TOP)
            .border_style(dim())
            .title(Span::styled(format!(" {} ", tool.name), bold()));
        let inner = block.inner(detail_area);
        frame.render_widget(block, detail_area);
        frame.render_widget(Paragraph::new(detail_lines), inner);
    }

    if log_h > 0 {
        let title = if let Some(i) = app.updating {
            let spin = SPINNER[app.tick % SPINNER.len()];
            format!(" {spin} updating {} ", app.entries[i].tool.name)
        } else {
            format!(" {} ", app.log_title)
        };
        let block = Block::new()
            .borders(Borders::TOP)
            .border_style(dim())
            .title(Span::styled(title, dim()));
        let inner = block.inner(log_area);
        frame.render_widget(block, log_area);
        let keep = inner.height as usize;
        let start = app.log.len().saturating_sub(keep);
        let lines: Vec<Line> = app.log[start..]
            .iter()
            .map(|l| Line::raw(format!(" {l}")))
            .collect();
        frame.render_widget(Paragraph::new(lines), inner);
    }

    let hint = match &app.notice {
        Some(n) => Line::styled(format!(" {n}"), Style::new().fg(Color::Yellow)),
        None => {
            let o = if app.outdated_only {
                "o all tools"
            } else {
                "o outdated only"
            };
            Line::styled(format!("{HINTS}  {o}"), dim())
        }
    };
    frame.render_widget(Paragraph::new(hint), hints);

    if let Some(confirm) = &app.confirm {
        let name = &app.entries[confirm.idx].tool.name;
        let width = (confirm.command.chars().count() as u16 + 6)
            .max(40)
            .min(frame.area().width);
        let area = centered(frame.area(), width, 6);
        let inner_w = area.width.saturating_sub(4) as usize;
        let block = Block::bordered()
            .border_style(accent())
            .title(Span::styled(" Confirm update ", accent()));
        let inner = block.inner(area);
        frame.render_widget(Clear, area);
        frame.render_widget(block, area);
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(vec![
                    Span::raw(" "),
                    Span::styled(format!("Update {name}?"), bold()),
                    Span::styled("  y/n", accent()),
                ]),
                Line::raw(""),
                Line::from(vec![
                    Span::styled(" $ ", dim()),
                    Span::raw(
                        fit(&confirm.command, inner_w.saturating_sub(2))
                            .trim_end()
                            .to_string(),
                    ),
                ]),
                Line::styled(" y yes  ·  n no", dim()),
            ]),
            inner,
        );
    }
}

fn spawn_checks(app: &App, tx: &Sender<Msg>) {
    let (epoch, tx) = (app.epoch, tx.clone());
    status::spawn_each(&app.tools(), move |idx, row| {
        let _ = tx.send(Msg::Row { epoch, idx, row });
    });
}

fn spawn_recheck(app: &App, idx: usize, tx: &Sender<Msg>) {
    let (epoch, tx, tool) = (app.epoch, tx.clone(), app.entries[idx].tool.clone());
    std::thread::spawn(move || {
        let _ = tx.send(Msg::Row {
            epoch,
            idx,
            row: status::row_for(&tool),
        });
    });
}

fn spawn_update(app: &App, idx: usize, dir: &Path, tx: &Sender<Msg>) {
    let (tx, tool, dir) = (tx.clone(), app.entries[idx].tool.clone(), dir.to_path_buf());
    std::thread::spawn(move || {
        let code = update::execute(
            &tool,
            &dir,
            &mut |_, line| {
                let _ = tx.send(Msg::Line(line.to_string()));
            },
            true,
        );
        let _ = tx.send(Msg::Done { idx, code });
    });
}

/// Runs the browser until the user quits. The terminal is restored on quit, error and panic.
pub fn run(tools: Vec<Tool>, manifest: &Path) -> io::Result<()> {
    let dir: PathBuf = manifest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let mut app = App::new(tools, manifest.display().to_string());
    let (tx, rx) = mpsc::channel();
    spawn_checks(&app, &tx);
    let mut terminal = ratatui::init(); // also installs a panic hook that restores the terminal
    let result = event_loop(&mut terminal, &mut app, &dir, &tx, &rx);
    ratatui::restore();
    result
}

fn event_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    dir: &Path,
    tx: &Sender<Msg>,
    rx: &Receiver<Msg>,
) -> io::Result<()> {
    loop {
        while let Ok(msg) = rx.try_recv() {
            let action = app.apply(msg);
            handle(app, action, dir, tx);
        }
        terminal.draw(|f| draw(f, app))?;
        if event::poll(Duration::from_millis(80))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            match app.on_key(key) {
                Action::Quit => return Ok(()),
                action => handle(app, action, dir, tx),
            }
        }
        app.tick();
    }
}

fn handle(app: &App, action: Action, dir: &Path, tx: &Sender<Msg>) {
    match action {
        Action::Refresh => spawn_checks(app, tx),
        Action::Update(idx) => spawn_update(app, idx, dir, tx),
        Action::Recheck(idx) => spawn_recheck(app, idx, tx),
        Action::None | Action::Quit => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn tool(name: &str, kind: &str, update: Option<&str>, hold: Option<&str>) -> Tool {
        Tool {
            name: name.into(),
            kind: kind.into(),
            package: None,
            repo: Some(format!("example/{name}")),
            path: None,
            installed: Some(format!("{name} --version")),
            latest: Some("echo latest".into()),
            update: update.map(str::to_string),
            check: None,
            hold: hold.map(str::to_string),
            notes: None,
        }
    }

    fn row(name: &str, installed: &str, latest: &str, state: &str) -> Row {
        Row {
            name: name.into(),
            kind: "custom".into(),
            installed: installed.into(),
            latest: latest.into(),
            repo: format!("example/{name}"),
            state: state.into(),
            reason: String::new(),
            hold: if state == "held" {
                "pinned for the release".into()
            } else {
                String::new()
            },
        }
    }

    /// git current, npm outdated, uv outdated, zed held; names sort in that order.
    fn sample() -> App {
        let mut app = App::new(
            vec![
                tool(
                    "zed",
                    "custom",
                    Some("zed up"),
                    Some("pinned for the release"),
                ),
                tool("uv", "custom", Some("uv self update"), None),
                tool("npm", "npm", Some("npm i -g npm@latest"), None),
                tool("git", "custom", None, None),
            ],
            "tools.toml".into(),
        );
        for (name, installed, latest, state) in [
            ("git", "2.56.1", "2.56.1", "current"),
            ("npm", "11.19.1", "12.2.3", "outdated"),
            ("uv", "0.13.9", "0.13.10", "outdated"),
            ("zed", "1.0.0", "2.0.0", "held"),
        ] {
            let idx = app
                .entries
                .iter()
                .position(|e| e.tool.name == name)
                .unwrap();
            let msg = Msg::Row {
                epoch: 0,
                idx,
                row: row(name, installed, latest, state),
            };
            app.apply(msg);
        }
        app
    }

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::from(c)
    }

    fn press(app: &mut App, keys: &str) -> Action {
        let mut last = Action::None;
        for c in keys.chars() {
            last = app.on_key(key(KeyCode::Char(c)));
        }
        last
    }

    fn names(app: &App) -> Vec<&str> {
        app.visible()
            .iter()
            .map(|&i| app.entries[i].tool.name.as_str())
            .collect()
    }

    fn screen(width: u16, height: u16, app: &App) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| draw(f, app)).unwrap();
        let buf = terminal.backend().buffer();
        buf.content()
            .chunks((width as usize).max(1))
            .map(|row| row.iter().map(|c| c.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn entries_are_sorted_by_name_and_start_pending() {
        let app = App::new(
            vec![
                tool("uv", "custom", None, None),
                tool("git", "custom", None, None),
            ],
            "m".into(),
        );
        assert_eq!(names(&app), ["git", "uv"]);
        assert_eq!(app.pending(), 2);
    }

    #[test]
    fn outdated_filter_keeps_only_outdated_rows_and_the_selection() {
        let mut app = sample();
        press(&mut app, "jj"); // uv
        press(&mut app, "o");
        assert_eq!(names(&app), ["npm", "uv"]);
        assert_eq!(
            app.selected_entry()
                .map(|i| app.entries[i].tool.name.as_str()),
            Some("uv")
        );
        press(&mut app, "o");
        assert_eq!(names(&app).len(), 4);
        assert_eq!(
            app.selected_entry()
                .map(|i| app.entries[i].tool.name.as_str()),
            Some("uv")
        );
    }

    #[test]
    fn filter_hides_pending_rows_and_clamps_the_selection() {
        let mut app = sample();
        press(&mut app, "G");
        assert_eq!(app.selected, 3);
        press(&mut app, "o");
        assert_eq!(
            app.selected, 1,
            "zed is gone; the last visible row is selected"
        );
        press(&mut app, "r");
        assert!(names(&app).is_empty(), "a refresh makes every row pending");
        assert_eq!(app.selected, 0);
    }

    #[test]
    fn movement_clamps_at_both_ends() {
        let mut app = sample();
        press(&mut app, "k");
        assert_eq!(app.selected, 0);
        press(&mut app, "jjjjjj");
        assert_eq!(app.selected, 3);
        app.on_key(key(KeyCode::Home));
        assert_eq!(app.selected, 0);
        app.on_key(key(KeyCode::End));
        assert_eq!(app.selected, 3);
        app.on_key(key(KeyCode::Up));
        assert_eq!(app.selected, 2);
    }

    #[test]
    fn enter_toggles_the_detail_pane_and_esc_closes_it_before_quitting() {
        let mut app = sample();
        app.on_key(key(KeyCode::Enter));
        assert!(app.detail);
        assert_eq!(app.on_key(key(KeyCode::Esc)), Action::None);
        assert!(!app.detail);
        assert_eq!(app.on_key(key(KeyCode::Esc)), Action::Quit);
    }

    #[test]
    fn update_confirm_flow_yes_starts_it_and_no_cancels() {
        let mut app = sample();
        press(&mut app, "j"); // npm
        assert_eq!(press(&mut app, "u"), Action::None);
        let confirm = app.confirm.as_ref().expect("a confirm is open");
        assert_eq!(confirm.command, "npm i -g npm@latest");

        press(&mut app, "x"); // other keys keep the question open
        assert!(app.confirm.is_some());
        assert_eq!(press(&mut app, "n"), Action::None);
        assert!(app.confirm.is_none() && app.updating.is_none());
        assert!(app.notice.as_deref().unwrap().contains("cancelled"));

        press(&mut app, "u");
        let idx = app.selected_entry().unwrap();
        assert_eq!(press(&mut app, "y"), Action::Update(idx));
        assert_eq!(app.updating, Some(idx));
        assert!(app.log.is_empty());

        press(&mut app, "u");
        assert!(app.confirm.is_none(), "a second update waits for the first");
        assert!(app.notice.as_deref().unwrap().contains("already running"));
    }

    #[test]
    fn a_held_tool_or_one_without_a_command_refuses_with_its_reason() {
        let mut app = sample();
        press(&mut app, "G"); // zed, held
        press(&mut app, "u");
        assert!(app.confirm.is_none());
        let notice = app.notice.clone().unwrap();
        assert!(
            notice.contains("zed is held: pinned for the release"),
            "{notice}"
        );

        press(&mut app, "g"); // git has no update command
        press(&mut app, "u");
        assert!(app.confirm.is_none());
        assert!(app.notice.as_deref().unwrap().contains("no update command"));
    }

    #[test]
    fn finishing_an_update_rechecks_the_tool_and_frees_quit() {
        let mut app = sample();
        press(&mut app, "ju");
        press(&mut app, "y");
        assert_eq!(
            press(&mut app, "q"),
            Action::None,
            "quit waits for the update"
        );
        assert!(app.notice.as_deref().unwrap().contains("update is running"));

        app.apply(Msg::Line("\x1b[32mdownloading\x1b[0m".into()));
        assert_eq!(app.log, ["downloading"]);
        let idx = app.updating.unwrap();
        assert_eq!(app.apply(Msg::Done { idx, code: 0 }), Action::Recheck(idx));
        assert!(app.entries[idx].row.is_none() && app.updating.is_none());
        assert!(app.log_title.ends_with("exit 0"));
        assert_eq!(press(&mut app, "q"), Action::Quit);
    }

    #[test]
    fn rows_from_before_a_refresh_are_ignored() {
        let mut app = sample();
        press(&mut app, "r");
        assert_eq!(app.epoch, 1);
        app.apply(Msg::Row {
            epoch: 0,
            idx: 0,
            row: row("git", "1", "1", "current"),
        });
        assert!(app.entries[0].row.is_none());
        app.apply(Msg::Row {
            epoch: 1,
            idx: 0,
            row: row("git", "1", "1", "current"),
        });
        assert!(app.entries[0].row.is_some());
    }

    #[test]
    fn ctrl_c_quits_even_during_a_confirm() {
        let mut app = sample();
        press(&mut app, "u");
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(app.on_key(ctrl_c), Action::Quit);
    }

    #[test]
    fn sanitize_strips_escapes_controls_and_progress_frames() {
        assert_eq!(sanitize("\x1b[1;32mok\x1b[0m done"), "ok done");
        assert_eq!(sanitize("10%\r55%\r100%"), "100%");
        assert_eq!(sanitize("a\tb\x07"), "a    b");
        assert_eq!(sanitize("\x1b]0;title\x07text"), "text");
        assert_eq!(sanitize("line\r"), "line");
    }

    #[test]
    fn render_shows_rows_states_summary_and_hints() {
        let app = sample();
        let text = screen(110, 20, &app);
        for want in [
            "toolbook",
            "4 tools · 2 outdated · 1 held",
            "NAME",
            "INSTALLED",
            "▸ git",
            "11.19.1",
            "12.2.3",
            "outdated",
            "current",
            "pinned for the release",
            "j/k move",
            "q quit",
            "tools.toml",
        ] {
            assert!(text.contains(want), "missing {want:?} in:\n{text}");
        }
    }

    #[test]
    fn render_marks_pending_rows_and_progress() {
        let mut app = sample();
        press(&mut app, "r");
        app.apply(Msg::Row {
            epoch: 1,
            idx: 0,
            row: row("git", "2", "2", "current"),
        });
        let text = screen(110, 20, &app);
        assert!(text.contains("checking 1/4"), "{text}");
        assert!(text.contains("checking"), "{text}");
        assert!(text.contains("current"), "{text}");
    }

    #[test]
    fn render_detail_pane_lists_the_manifest_fields() {
        let mut app = sample();
        press(&mut app, "G"); // zed
        app.on_key(key(KeyCode::Enter));
        let text = screen(110, 24, &app);
        for want in [
            " zed ",
            "kind",
            "repo",
            "example/zed",
            "installed",
            "zed --version",
            "latest",
            "echo latest",
            "update",
            "zed up",
            "hold",
            "pinned for the release",
        ] {
            assert!(text.contains(want), "missing {want:?} in:\n{text}");
        }
    }

    #[test]
    fn render_confirm_dialog_names_the_tool_and_the_command() {
        let mut app = sample();
        press(&mut app, "ju");
        let text = screen(110, 20, &app);
        for want in [
            "Confirm update",
            "Update npm?",
            "y/n",
            "$ npm i -g npm@latest",
        ] {
            assert!(text.contains(want), "missing {want:?} in:\n{text}");
        }
    }

    #[test]
    fn render_log_pane_streams_the_update() {
        let mut app = sample();
        press(&mut app, "juy");
        app.apply(Msg::Line("$ npm i -g npm@latest".into()));
        app.apply(Msg::Line("added 1 package".into()));
        let text = screen(110, 24, &app);
        assert!(text.contains("updating npm"), "{text}");
        assert!(text.contains("added 1 package"), "{text}");
        let idx = app.updating.unwrap();
        app.apply(Msg::Done { idx, code: 1 });
        assert!(screen(110, 24, &app).contains("update npm · exit 1"));
    }

    #[test]
    fn render_filter_states_and_empty_messages() {
        let mut app = sample();
        press(&mut app, "o");
        let text = screen(110, 20, &app);
        assert!(
            text.contains("[outdated only]") && text.contains("o all tools"),
            "{text}"
        );
        assert!(!text.contains("pinned for the release"), "{text}");

        let mut current = App::new(vec![tool("git", "custom", None, None)], "m".into());
        current.apply(Msg::Row {
            epoch: 0,
            idx: 0,
            row: row("git", "1", "1", "current"),
        });
        press(&mut current, "o");
        assert!(screen(110, 20, &current).contains("nothing is outdated"));
        assert!(
            screen(110, 20, &App::new(vec![], "m".into())).contains("no tools in the manifest")
        );
    }

    #[test]
    fn render_survives_a_tiny_terminal_with_every_pane_open() {
        let mut app = sample();
        press(&mut app, "juy");
        app.apply(Msg::Line("x".into()));
        app.on_key(key(KeyCode::Enter));
        for (w, h) in [(20, 5), (1, 1), (60, 8), (0, 0)] {
            let _ = screen(w, h, &app);
        }
        press(&mut app, "u");
        let _ = screen(30, 6, &app);
    }
}
