use crate::cli::Args;
use crate::format::{bar, bytes, percent};
use crate::graph::StoreGraph;
use crate::progress::{ScanPhase, ScanProgress};
use crate::tree::{EntryKind, Navigator};
use crate::ui::ScanEvent;
use crossterm::event::KeyCode;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Gauge, List, ListItem, ListState, Paragraph},
    Frame,
};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Instant;

enum SortMode {
    SizeDesc,
    SizeAsc,
    NameAsc,
    NameDesc,
}

pub struct App {
    args: Args,
    rx: Receiver<ScanEvent>,
    graph: Option<Arc<StoreGraph>>,
    navigator: Option<Navigator>,
    list_state: ListState,
    sort: SortMode,
    show_graph: bool,
    show_counts: bool,
    show_help: bool,
    started: Instant,
    scan_progress: ScanProgress,
    pub should_quit: bool,
    pub load_error: Option<String>,
}

impl App {
    pub fn new(args: Args, rx: Receiver<ScanEvent>) -> Self {
        let mut list_state = ListState::default();
        list_state.select(Some(0));
        Self {
            args,
            rx,
            graph: None,
            navigator: None,
            list_state,
            sort: SortMode::SizeDesc,
            show_graph: true,
            show_counts: true,
            show_help: false,
            started: Instant::now(),
            scan_progress: ScanProgress {
                phase: ScanPhase::OpeningDb,
                elapsed: std::time::Duration::ZERO,
                done: 0,
                total: 0,
            },
            should_quit: false,
            load_error: None,
        }
    }

    pub fn poll_load(&mut self) {
        if self.graph.is_some() {
            return;
        }
        while let Ok(event) = self.rx.try_recv() {
            match event {
                ScanEvent::Progress(progress) => self.scan_progress = progress,
                ScanEvent::Complete(result) => match result {
                    Ok(graph) => {
                        let nav = Navigator::new(Arc::clone(&graph), self.args.root.as_deref());
                        self.graph = Some(graph);
                        self.navigator = Some(nav);
                    }
                    Err(e) => {
                        self.load_error = Some(e.to_string());
                        self.should_quit = true;
                    }
                },
            }
        }
    }

    pub fn handle_key(&mut self, code: KeyCode) {
        if self.show_help {
            if matches!(code, KeyCode::Esc | KeyCode::Char('?')) {
                self.show_help = false;
            }
            return;
        }

        match code {
            KeyCode::Char('?') => self.show_help = true,
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::PageUp => self.move_selection(-10),
            KeyCode::PageDown => self.move_selection(10),
            KeyCode::Home => {
                if let Some(nav) = &self.navigator {
                    if !nav.current().entries.is_empty() {
                        self.list_state.select(Some(0));
                    }
                }
            }
            KeyCode::End => {
                if let Some(nav) = &self.navigator {
                    let len = nav.current().entries.len();
                    if len > 0 {
                        self.list_state.select(Some(len - 1));
                    }
                }
            }
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => self.enter_selection(),
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Backspace => self.go_up(),
            KeyCode::Char('s') => self.toggle_size_sort(),
            KeyCode::Char('n') => self.toggle_name_sort(),
            KeyCode::Char('g') => self.show_graph = !self.show_graph,
            KeyCode::Char('c') => self.show_counts = !self.show_counts,
            _ => {}
        }
    }

    fn move_selection(&mut self, delta: i32) {
        let Some(nav) = &self.navigator else { return };
        let len = nav.current().entries.len();
        if len == 0 {
            return;
        }
        let current = self.list_state.selected().unwrap_or(0) as i32;
        let next = (current + delta).clamp(0, len as i32 - 1) as usize;
        self.list_state.select(Some(next));
    }

    fn enter_selection(&mut self) {
        let Some(nav) = &mut self.navigator else { return };
        if let Some(i) = self.list_state.selected() {
            nav.enter(i);
            self.resort_current();
            self.list_state.select(Some(0));
        }
    }

    fn go_up(&mut self) {
        let Some(nav) = &mut self.navigator else { return };
        if nav.can_go_up() {
            nav.go_up();
            self.resort_current();
            self.list_state.select(Some(0));
        }
    }

    fn toggle_size_sort(&mut self) {
        self.sort = match self.sort {
            SortMode::SizeDesc => SortMode::SizeAsc,
            _ => SortMode::SizeDesc,
        };
        self.resort_current();
    }

    fn toggle_name_sort(&mut self) {
        self.sort = match self.sort {
            SortMode::NameAsc => SortMode::NameDesc,
            _ => SortMode::NameAsc,
        };
        self.resort_current();
    }

    fn resort_current(&mut self) {
        let Some(nav) = &mut self.navigator else { return };
        let (by_name, descending) = match self.sort {
            SortMode::SizeDesc => (false, true),
            SortMode::SizeAsc => (false, false),
            SortMode::NameAsc => (true, false),
            SortMode::NameDesc => (true, true),
        };
        nav.resort_current(by_name, descending);
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        if self.show_help {
            self.draw_help(frame);
            return;
        }

        if self.navigator.is_none() {
            self.draw_loading(frame);
            return;
        }

        let area = frame.area();
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1),
                Constraint::Min(3),
                Constraint::Length(2),
                Constraint::Length(1),
            ])
            .split(area);

        let nav = self.navigator.as_ref().unwrap();
        let view = nav.current();
        let selected = self
            .list_state
            .selected()
            .and_then(|i| view.entries.get(i));

        let title = format!(" nix-ncdu — {} ", view.title);
        frame.render_widget(
            Paragraph::new(title).style(Style::default().add_modifier(Modifier::BOLD)),
            chunks[0],
        );

        let max_size = view.entries.iter().map(|e| e.size).max().unwrap_or(1).max(1);
        let selected_idx = self.list_state.selected();
        let items: Vec<ListItem> = view
            .entries
            .iter()
            .enumerate()
            .map(|(idx, entry)| {
                let pct = percent(entry.size, view.total_size);
                let size_str = format!("{:>8}", bytes(entry.size));
                let graph = if self.show_graph {
                    format!(" {} ", bar(entry.size as f64 / max_size as f64, 10))
                } else {
                    " ".repeat(12)
                };
                let count = if self.show_counts && entry.child_count > 0 {
                    format!(" [{:>5}]", entry.child_count)
                } else {
                    " ".repeat(8)
                };
                let prefix = match entry.kind {
                    EntryKind::Group => "/",
                    EntryKind::Derivation => "D",
                    EntryKind::StorePath => " ",
                };
                let is_selected = selected_idx == Some(idx);
                let name_style = if is_selected {
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                ListItem::new(Line::from(vec![
                    Span::raw(format!("{prefix} ")),
                    Span::styled(size_str, Style::default().fg(Color::Cyan)),
                    Span::raw(graph),
                    Span::raw(pct),
                    Span::raw(count),
                    Span::raw("  "),
                    Span::styled(entry.label.clone(), name_style),
                ]))
            })
            .collect();

        let list = List::new(items)
            .highlight_style(
                Style::default()
                    .bg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD),
            )
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" NAR closure size "),
            );
        frame.render_stateful_widget(list, chunks[1], &mut self.list_state);

        let selected_path = selected.map_or(String::new(), |e| {
            e.path
                .as_deref()
                .map(|path| format!("Path: {path}"))
                .unwrap_or_default()
        });
        let footer1 = format!(
            "Items: {}   Total: {}   Sort: {}   {}",
            view.entries.len(),
            bytes(view.total_size),
            sort_label(&self.sort),
            selected_path
        );
        frame.render_widget(Paragraph::new(footer1), chunks[2]);

        let footer2 =
            "↑↓/jk move  Enter/l open  h back  s size  n name  g graph  c counts  ? help  q quit";
        frame.render_widget(
            Paragraph::new(footer2).style(Style::default().fg(Color::DarkGray)),
            chunks[3],
        );
    }

    fn draw_loading(&self, frame: &mut Frame) {
        let area = centered_rect(70, 30, frame.area());
        let block = Block::default().borders(Borders::ALL).title(" Loading ");
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(2),
                Constraint::Length(3),
                Constraint::Length(4),
                Constraint::Min(1),
            ])
            .split(inner);

        let progress = &self.scan_progress;
        let elapsed = self.started.elapsed().as_secs();

        frame.render_widget(
            Paragraph::new(format!(
                "Scanning Nix store — {}",
                progress.phase_label()
            ))
            .style(Style::default().add_modifier(Modifier::BOLD)),
            chunks[0],
        );

        let gauge = if let Some(fraction) = progress.fraction() {
            Gauge::default()
                .gauge_style(Style::default().fg(Color::Cyan))
                .ratio(fraction)
                .label(format!("{:.0}%", fraction * 100.0))
        } else {
            let spinner = spinner_frame(elapsed);
            Gauge::default()
                .gauge_style(Style::default().fg(Color::DarkGray))
                .ratio((elapsed % 2) as f64 / 2.0)
                .label(spinner)
        };
        frame.render_widget(
            gauge.block(Block::default().borders(Borders::ALL).title(" Progress ")),
            chunks[1],
        );

        let detail = match progress.phase {
            ScanPhase::OpeningDb => {
                format!("Reading {} ({elapsed}s)", "/nix/var/nix/db/db.sqlite")
            }
            ScanPhase::ReadingPaths => format!(
                "Read {} / {} store paths",
                progress.done, progress.total
            ),
            ScanPhase::ReadingRefs => format!(
                "Read {} / {} references",
                progress.done, progress.total
            ),
            ScanPhase::ComputingClosures => format!(
                "Computed closure sizes for {} / {} paths",
                progress.done, progress.total
            ),
        };

        frame.render_widget(Paragraph::new(vec![Line::from(detail)]), chunks[2]);

        frame.render_widget(
            Paragraph::new("Press q to cancel").style(Style::default().fg(Color::DarkGray)),
            chunks[3],
        );
    }

    fn draw_help(&self, frame: &mut Frame) {
        let text = vec![
            Line::from("nix-ncdu — ncdu-like browser for Nix store derivations"),
            Line::from(""),
            Line::from("Sizes shown are NAR closure sizes (includes all dependencies)."),
            Line::from("Group totals sum derivations and may double-count shared deps."),
            Line::from(""),
            Line::from("Keys:"),
            Line::from("  ↑ ↓, j k     Move cursor"),
            Line::from("  Enter, l     Open selected item / references"),
            Line::from("  h, Backspace Go to parent"),
            Line::from("  s            Sort by size (toggle asc/desc)"),
            Line::from("  n            Sort by name (toggle asc/desc)"),
            Line::from("  g            Toggle size bar graph"),
            Line::from("  c            Toggle child/reference counts"),
            Line::from("  ?            This help"),
            Line::from("  q, Esc       Quit"),
        ];
        frame.render_widget(
            Paragraph::new(text).block(Block::default().borders(Borders::ALL).title(" Help ")),
            centered_rect(70, 60, frame.area()),
        );
    }
}

fn spinner_frame(elapsed: u64) -> String {
    const FRAMES: [&str; 4] = ["⠋", "⠙", "⠹", "⠸"];
    format!("{} working", FRAMES[(elapsed as usize / 1) % FRAMES.len()])
}

fn sort_label(sort: &SortMode) -> &'static str {
    match sort {
        SortMode::SizeDesc => "size ↓",
        SortMode::SizeAsc => "size ↑",
        SortMode::NameAsc => "name ↑",
        SortMode::NameDesc => "name ↓",
    }
}

fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}
