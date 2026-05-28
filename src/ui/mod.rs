mod app;

use crate::cli::Args;
use crate::graph::StoreGraph;
use crate::progress::ScanProgress;
use anyhow::Result;
use app::App;
use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io;
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

pub enum ScanEvent {
    Progress(ScanProgress),
    Complete(Result<Arc<StoreGraph>>),
}

pub fn run(args: Args) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let started = Instant::now();
        let result = (|| -> Result<Arc<StoreGraph>> {
            let (progress_tx, progress_rx) = mpsc::channel();
            let forward_tx = tx.clone();
            thread::spawn(move || {
                while let Ok(progress) = progress_rx.recv() {
                    let _ = forward_tx.send(ScanEvent::Progress(progress));
                }
            });

            let (paths, last_progress) =
                crate::store::load_store_graph(progress_tx.clone())?;
            let graph = StoreGraph::new_with_progress(
                paths,
                Some(progress_tx),
                started,
                last_progress,
            );
            Ok(Arc::new(graph))
        })();
        let _ = tx.send(ScanEvent::Complete(result));
    });

    let mut app = App::new(args, rx);

    loop {
        terminal.draw(|frame| app.draw(frame))?;

        if event::poll(std::time::Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => break,
                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => break,
                    _ => app.handle_key(key.code),
                }
            }
        }

        app.poll_load();
        if app.should_quit {
            break;
        }
    }

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    if let Some(err) = app.load_error {
        anyhow::bail!(err);
    }

    Ok(())
}
