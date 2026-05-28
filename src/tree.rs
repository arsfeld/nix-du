use crate::graph::StoreGraph;
use crate::store::{group_key, StorePath};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub enum EntryKind {
    Group,
    Derivation,
    StorePath,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub label: String,
    pub path: Option<String>,
    pub size: u64,
    pub kind: EntryKind,
    pub child_count: usize,
}

#[derive(Debug, Clone)]
pub struct View {
    pub title: String,
    pub entries: Vec<Entry>,
    pub total_size: u64,
}

pub struct Navigator {
    graph: Arc<StoreGraph>,
    stack: Vec<NavFrame>,
}

#[derive(Debug, Clone)]
struct NavFrame {
    title: String,
    entries: Vec<Entry>,
}

impl Navigator {
    pub fn new(graph: Arc<StoreGraph>, root: Option<&str>) -> Self {
        let mut nav = Self {
            graph,
            stack: Vec::new(),
        };

        if let Some(root) = root {
            nav.push_references(root);
        } else {
            nav.push_derivation_groups();
        }
        nav
    }

    pub fn current(&self) -> View {
        let frame = self.stack.last().expect("navigator has no frames");
        let total_size = frame.entries.iter().map(|e| e.size).sum();
        View {
            title: frame.title.clone(),
            entries: frame.entries.clone(),
            total_size,
        }
    }

    pub fn can_go_up(&self) -> bool {
        self.stack.len() > 1
    }

    pub fn go_up(&mut self) {
        if self.stack.len() > 1 {
            self.stack.pop();
        }
    }

    pub fn enter(&mut self, index: usize) {
        let Some(entry) = self.stack.last().and_then(|f| f.entries.get(index)).cloned() else {
            return;
        };

        match entry.kind {
            EntryKind::Group => {
                self.push_group_members(&entry.label);
            }
            EntryKind::Derivation | EntryKind::StorePath => {
                if let Some(path) = entry.path {
                    self.push_references(&path);
                }
            }
        }
    }

    fn push_derivation_groups(&mut self) {
        let groups = crate::graph::build_group_sizes(&self.graph);
        let mut entries: Vec<Entry> = groups
            .into_iter()
            .map(|(name, (size, count))| Entry {
                label: name,
                path: None,
                size,
                kind: EntryKind::Group,
                child_count: count,
            })
            .collect();
        entries.sort_by_key(|e| std::cmp::Reverse(e.size));
        self.stack.push(NavFrame {
            title: "Derivations by name".to_string(),
            entries,
        });
    }

    fn push_group_members(&mut self, group: &str) {
        let mut entries: Vec<Entry> = self
            .graph
            .derivations()
            .filter(|d| group_key(&d.name) == group)
            .map(|d| derivation_entry(&self.graph, d))
            .collect();
        entries.sort_by_key(|e| std::cmp::Reverse(e.size));
        self.stack.push(NavFrame {
            title: format!("{group}/*"),
            entries,
        });
    }

    pub fn resort_current(&mut self, by_name: bool, descending: bool) {
        if let Some(frame) = self.stack.last_mut() {
            sort_entries(&mut frame.entries, by_name, descending);
        }
    }

    fn push_references(&mut self, path: &str) {
        let Some(store_path) = self.graph.get(path) else {
            return;
        };

        let mut entries: Vec<Entry> = store_path
            .references
            .iter()
            .filter_map(|r| self.graph.get(r))
            .map(|p| store_path_entry(&self.graph, p))
            .collect();
        entries.sort_by_key(|e| std::cmp::Reverse(e.size));

        let label = store_path.name.strip_suffix(".drv").unwrap_or(&store_path.name);
        self.stack.push(NavFrame {
            title: label.to_string(),
            entries,
        });
    }
}

fn derivation_entry(graph: &StoreGraph, path: &StorePath) -> Entry {
    Entry {
        label: path.name.strip_suffix(".drv").unwrap_or(&path.name).to_string(),
        path: Some(path.path.clone()),
        size: graph.closure_size_of(&path.path),
        kind: EntryKind::Derivation,
        child_count: path.references.len(),
    }
}

fn store_path_entry(graph: &StoreGraph, path: &StorePath) -> Entry {
    Entry {
        label: path.name.clone(),
        path: Some(path.path.clone()),
        size: graph.closure_size_of(&path.path),
        kind: EntryKind::StorePath,
        child_count: path.references.len(),
    }
}

pub fn sort_entries(entries: &mut [Entry], by_name: bool, descending: bool) {
    if by_name {
        entries.sort_by(|a, b| {
            let ord = a.label.to_lowercase().cmp(&b.label.to_lowercase());
            if descending { ord.reverse() } else { ord }
        });
    } else if descending {
        entries.sort_by_key(|e| std::cmp::Reverse(e.size));
    } else {
        entries.sort_by_key(|e| e.size);
    }
}
