use crate::progress::{ScanPhase, ScanProgress};
use crate::store::StorePath;
use indexmap::IndexMap;
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct StoreGraph {
    pub paths: Vec<StorePath>,
    index: IndexMap<String, usize>,
    nar_size: Vec<u64>,
    refs: Vec<Vec<u32>>,
    pub closure_size: Vec<u64>,
}

impl StoreGraph {
    pub fn new(paths: Vec<StorePath>) -> Self {
        Self::new_with_progress(paths, None, Instant::now(), ScanProgress {
            phase: ScanPhase::ComputingClosures,
            elapsed: Duration::ZERO,
            done: 0,
            total: 0,
        })
    }

    pub fn new_with_progress(
        mut paths: Vec<StorePath>,
        progress_tx: Option<Sender<ScanProgress>>,
        started: Instant,
        mut base: ScanProgress,
    ) -> Self {
        paths.sort_by(|a, b| a.path.cmp(&b.path));
        let index: IndexMap<String, usize> = paths
            .iter()
            .enumerate()
            .map(|(i, p)| (p.path.clone(), i))
            .collect();

        let mut nar_size = Vec::with_capacity(paths.len());
        let mut refs = Vec::with_capacity(paths.len());
        for path in &paths {
            nar_size.push(path.nar_size);
            refs.push(
                path.references
                    .iter()
                    .filter_map(|r| index.get(r).copied())
                    .map(|i| i as u32)
                    .collect(),
            );
        }

        base.phase = ScanPhase::ComputingClosures;
        base.total = paths.len();
        base.done = 0;
        if let Some(tx) = &progress_tx {
            emit_progress(tx, started, base.clone());
        }

        let closure_size = compute_closure_sizes(&nar_size, &refs, |done| {
            if let Some(tx) = &progress_tx {
                base.done = done;
                emit_progress(tx, started, base.clone());
            }
        });

        Self {
            paths,
            index,
            nar_size,
            refs,
            closure_size,
        }
    }

    pub fn index_of(&self, path: &str) -> Option<usize> {
        self.index.get(path).copied()
    }

    pub fn get(&self, path: &str) -> Option<&StorePath> {
        self.index_of(path).map(|i| &self.paths[i])
    }

    pub fn closure_size_of(&self, path: &str) -> u64 {
        self.index_of(path)
            .map(|i| self.closure_size[i])
            .unwrap_or(0)
    }

    pub fn derivations(&self) -> impl Iterator<Item = &StorePath> {
        self.paths.iter().filter(|p| p.is_derivation)
    }
}

fn emit_progress(tx: &Sender<ScanProgress>, started: Instant, mut progress: ScanProgress) {
    progress.elapsed = started.elapsed();
    let _ = tx.send(progress);
}

fn compute_closure_sizes(
    nar_size: &[u64],
    refs: &[Vec<u32>],
    mut on_progress: impl FnMut(usize),
) -> Vec<u64> {
    let n = nar_size.len();
    let mut closure = vec![0u64; n];
    let mut seen = vec![0u32; n];
    let mut stack = Vec::new();
    let report_every = (n / 200).clamp(1, 10_000);

    for start in 0..n {
        let generation = start as u32 + 1;
        stack.clear();
        stack.push(start as u32);
        seen[start] = generation;
        let mut total = 0u64;

        while let Some(i) = stack.pop() {
            let i = i as usize;
            total += nar_size[i];
            for &r in &refs[i] {
                let r = r as usize;
                if seen[r] != generation {
                    seen[r] = generation;
                    stack.push(r as u32);
                }
            }
        }

        closure[start] = total;

        if start % report_every == 0 || start + 1 == n {
            on_progress(start + 1);
        }
    }

    closure
}

pub fn build_group_sizes(graph: &StoreGraph) -> HashMap<String, (u64, usize)> {
    let mut groups: HashMap<String, (u64, usize)> = HashMap::new();
    for drv in graph.derivations() {
        let key = crate::store::group_key(&drv.name);
        let entry = groups.entry(key).or_insert((0, 0));
        entry.0 += graph.closure_size_of(&drv.path);
        entry.1 += 1;
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{group_key, parse_store_path};

    #[test]
    fn parse_store_path_works() {
        let (hash, name) = parse_store_path(
            "/nix/store/0009k295vpq8lrrf9c5h3dp55mx6s0v2-utf8proc-2.11.0.drv",
        )
        .unwrap();
        assert_eq!(hash, "0009k295vpq8lrrf9c5h3dp55mx6s0v2");
        assert_eq!(name, "utf8proc-2.11.0.drv");
        assert_eq!(group_key(&name), "utf8proc");
    }

    #[test]
    fn closure_size_sums_dependencies() {
        let paths = vec![
            StorePath {
                path: "/nix/store/a-leaf".into(),
                name: "leaf".into(),
                nar_size: 10,
                references: vec![],
                is_derivation: false,
            },
            StorePath {
                path: "/nix/store/b-root".into(),
                name: "root".into(),
                nar_size: 5,
                references: vec!["/nix/store/a-leaf".into()],
                is_derivation: true,
            },
        ];
        let graph = StoreGraph::new(paths);
        assert_eq!(graph.closure_size_of("/nix/store/a-leaf"), 10);
        assert_eq!(graph.closure_size_of("/nix/store/b-root"), 15);
    }
}
