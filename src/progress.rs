use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanPhase {
    OpeningDb,
    ReadingPaths,
    ReadingRefs,
    ComputingClosures,
}

#[derive(Debug, Clone)]
pub struct ScanProgress {
    pub phase: ScanPhase,
    pub elapsed: Duration,
    pub done: usize,
    pub total: usize,
}

impl ScanProgress {
    pub fn fraction(&self) -> Option<f64> {
        if self.phase == ScanPhase::OpeningDb || self.total == 0 {
            return None;
        }
        Some((self.done as f64 / self.total as f64).min(1.0))
    }

    pub fn phase_label(&self) -> &'static str {
        match self.phase {
            ScanPhase::OpeningDb => "Opening Nix database",
            ScanPhase::ReadingPaths => "Reading store paths",
            ScanPhase::ReadingRefs => "Reading references",
            ScanPhase::ComputingClosures => "Computing closure sizes",
        }
    }
}
