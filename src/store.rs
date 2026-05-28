use crate::progress::{ScanPhase, ScanProgress};
use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags};
use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::Sender;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct StorePath {
    pub path: String,
    pub name: String,
    pub nar_size: u64,
    pub references: Vec<String>,
    pub is_derivation: bool,
}

const DB_PATH: &str = "/nix/var/nix/db/db.sqlite";
const PROGRESS_EVERY: usize = 4096;

pub fn parse_store_path(path: &str) -> Option<(String, String)> {
    let file_name = Path::new(path).file_name()?.to_str()?;
    let (hash, name) = file_name.split_once('-')?;
    if hash.len() != 32 || !hash.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some((hash.to_string(), name.to_string()))
}

pub fn group_key(name: &str) -> String {
    let base = name.strip_suffix(".drv").unwrap_or(name);
    base.split('-').next().unwrap_or(base).to_string()
}

fn emit(tx: &Sender<ScanProgress>, started: Instant, phase: ScanPhase, done: usize, total: usize) {
    let _ = tx.send(ScanProgress {
        phase,
        elapsed: started.elapsed(),
        done,
        total,
    });
}

/// Open the Nix store database read-only.
///
/// The daemon keeps the DB in WAL mode, so a plain read-only connection reads a
/// consistent snapshot through the existing `-wal`/`-shm` files. If that fails
/// (e.g. the daemon isn't holding the WAL open and we can't create the shared
/// memory file), fall back to `immutable=1`, which reads only the main database
/// file — fast, but may miss writes still sitting in the WAL.
fn open_db() -> Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;
    if let Ok(conn) = Connection::open_with_flags(DB_PATH, flags) {
        return Ok(conn);
    }
    let uri = format!("file:{DB_PATH}?immutable=1");
    Connection::open_with_flags(&uri, flags)
        .with_context(|| format!("failed to open Nix store database at {DB_PATH}"))
}

fn count(conn: &Connection, table: &str) -> Result<usize> {
    let n: i64 = conn
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| row.get(0))
        .with_context(|| format!("failed to count rows in {table}"))?;
    Ok(n.max(0) as usize)
}

pub fn load_store_graph(
    progress_tx: Sender<ScanProgress>,
) -> Result<(Vec<StorePath>, ScanProgress)> {
    let started = Instant::now();
    emit(&progress_tx, started, ScanPhase::OpeningDb, 0, 0);

    let conn = open_db()?;
    let path_total = count(&conn, "ValidPaths")?;
    let ref_total = count(&conn, "Refs")?;

    // Read every valid path, recording its position so reference ids can be
    // resolved to indices in a second pass.
    emit(&progress_tx, started, ScanPhase::ReadingPaths, 0, path_total);
    let mut paths: Vec<StorePath> = Vec::with_capacity(path_total);
    let mut id_to_index: HashMap<i64, usize> = HashMap::with_capacity(path_total);
    {
        let mut stmt = conn
            .prepare("SELECT id, path, narSize FROM ValidPaths")
            .context("failed to prepare ValidPaths query")?;
        let mut rows = stmt.query([]).context("failed to query ValidPaths")?;
        let mut seen = 0usize;
        while let Some(row) = rows.next().context("failed reading a ValidPaths row")? {
            let id: i64 = row.get(0)?;
            let path: String = row.get(1)?;
            let nar_size: i64 = row.get::<_, Option<i64>>(2)?.unwrap_or(0);
            let Some((_hash, name)) = parse_store_path(&path) else {
                continue;
            };
            id_to_index.insert(id, paths.len());
            paths.push(StorePath {
                is_derivation: path.ends_with(".drv"),
                path,
                name,
                nar_size: nar_size.max(0) as u64,
                references: Vec::new(),
            });
            seen += 1;
            if seen % PROGRESS_EVERY == 0 {
                emit(&progress_tx, started, ScanPhase::ReadingPaths, seen, path_total);
            }
        }
    }

    // Read the reference edges as index pairs. Working in indices avoids cloning
    // path strings while holding a borrow on `paths`.
    emit(&progress_tx, started, ScanPhase::ReadingRefs, 0, ref_total);
    let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); paths.len()];
    {
        let mut stmt = conn
            .prepare("SELECT referrer, reference FROM Refs")
            .context("failed to prepare Refs query")?;
        let mut rows = stmt.query([]).context("failed to query Refs")?;
        let mut seen = 0usize;
        while let Some(row) = rows.next().context("failed reading a Refs row")? {
            let referrer: i64 = row.get(0)?;
            let reference: i64 = row.get(1)?;
            if let (Some(&from), Some(&to)) =
                (id_to_index.get(&referrer), id_to_index.get(&reference))
            {
                adjacency[from].push(to);
            }
            seen += 1;
            if seen % PROGRESS_EVERY == 0 {
                emit(&progress_tx, started, ScanPhase::ReadingRefs, seen, ref_total);
            }
        }
    }

    // Resolve each path's references to the path strings the navigation layer
    // expects. The immutable borrow from `map`/`collect` ends before the
    // mutable assignment, so this type-checks without an extra string map.
    for from in 0..paths.len() {
        let refs: Vec<String> = adjacency[from]
            .iter()
            .map(|&to| paths[to].path.clone())
            .collect();
        paths[from].references = refs;
    }

    let progress = ScanProgress {
        phase: ScanPhase::ReadingRefs,
        elapsed: started.elapsed(),
        done: ref_total,
        total: ref_total,
    };
    Ok((paths, progress))
}
