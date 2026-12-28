//! Keeps progress events to 10 per second per document.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use pagemelt_core::document::{DocumentId, JobState};

const MIN_GAP: Duration = Duration::from_millis(100);

#[derive(Debug, Default)]
pub struct Throttle {
    last: HashMap<DocumentId, Instant>,
}

impl Throttle {
    /// Whether to emit now. Converting updates are dropped inside the gap; every other
    /// state is final for its step and always passes, so the UI never ends on stale progress.
    pub fn allow(&mut self, id: DocumentId, state: &JobState, now: Instant) -> bool {
        if !matches!(state, JobState::Converting { .. }) {
            self.last.remove(&id);
            return true;
        }
        match self.last.get(&id) {
            Some(&t) if now.duration_since(t) < MIN_GAP => false,
            _ => {
                self.last.insert(id, now);
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn converting(done: u32) -> JobState {
        JobState::Converting { done, total: 9 }
    }

    #[test]
    fn drops_converting_updates_inside_the_gap() {
        let mut t = Throttle::default();
        let id = DocumentId(1);
        let t0 = Instant::now();
        assert!(t.allow(id, &converting(1), t0));
        assert!(!t.allow(id, &converting(2), t0 + Duration::from_millis(40)));
        assert!(t.allow(id, &converting(3), t0 + Duration::from_millis(120)));
    }

    #[test]
    fn final_states_always_pass_and_documents_are_independent() {
        let mut t = Throttle::default();
        let t0 = Instant::now();
        assert!(t.allow(DocumentId(1), &converting(1), t0));
        assert!(t.allow(DocumentId(2), &converting(1), t0));
        assert!(t.allow(DocumentId(1), &JobState::Ready, t0));
    }
}
