//! The history of a run, so that the page can step back or jump to any step the run has reached.
//!
//! A copy of every state would take too much memory on a long run, so the timeline keeps a copy
//! of the run every `gap` steps (the gap doubles whenever more than [`MARKS`] such copies pile up)
//! and a copy at every change of the rules, which is never dropped.  A step between two copies is
//! replayed from the copy before it; since the run is deterministic, that is the step it was.

/// At most this many copies, besides those at a change of the rules.
pub const MARKS: usize = 256;

pub struct Timeline<S> {
    /// (step, kept at a change of the rules, the run at that step), by step.
    marks: Vec<(u64, bool, S)>,
    gap: u64,
    /// The furthest step the run has reached: the end of the timeline.
    pub reached: u64,
}

impl<S: Clone> Timeline<S> {
    /// A timeline that starts with the run `s` at step 0.
    pub fn new(s: &S) -> Timeline<S> {
        Timeline { marks: vec![(0, true, s.clone())], gap: 64, reached: 0 }
    }

    /// The run `s` has made a step past the end of the timeline: step `at`.
    pub fn reach(&mut self, at: u64, s: &S) {
        self.reached = at;
        if at % self.gap != 0 {
            return;
        }
        self.marks.push((at, false, s.clone()));
        if self.marks.iter().filter(|m| !m.1).count() > MARKS {
            self.gap *= 2;
            let gap = self.gap;
            self.marks.retain(|m| m.1 || m.0 % gap == 0);
        }
    }

    /// The rules changed at step `at`, where the run now is: the steps after it are forgotten
    /// (they followed the old rules), and the timeline goes on from the run `s`.
    pub fn change(&mut self, at: u64, s: &S) {
        self.marks.retain(|m| m.0 < at);
        self.marks.push((at, true, s.clone()));
        self.reached = at;
    }

    /// The latest copy at step `to` or before it, and its step.
    pub fn before(&self, to: u64) -> (u64, &S) {
        let i = self.marks.partition_point(|m| m.0 <= to).max(1);
        let m = &self.marks[i - 1];
        (m.0, &m.2)
    }

    /// The copy kept where the rules changed at step `at`, if they did.
    pub fn changed_at(&self, at: u64) -> Option<&S> {
        match self.marks.binary_search_by_key(&at, |m| m.0) {
            Ok(i) if self.marks[i].1 && at > 0 => Some(&self.marks[i].2),
            _ => None,
        }
    }

    /// How many copies the timeline holds (for the tests).
    #[cfg(test)]
    pub fn copies(&self) -> usize {
        self.marks.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_stay_few_and_close_together() {
        // the "run" is its own step count
        let mut t = Timeline::new(&0u64);
        for at in 1..=1_000_000u64 {
            t.reach(at, &at);
        }
        assert_eq!(t.reached, 1_000_000);
        assert!(t.copies() <= MARKS + 1, "{} copies", t.copies());
        for to in [0, 1, 63, 64, 999_999, 1_000_000, 123_457] {
            let (at, &s) = t.before(to);
            assert!(at == s && at <= to && to - at <= 1 << 13, "to {}: copy at {}", to, at);
        }
    }

    #[test]
    fn a_change_forgets_what_follows_and_is_kept() {
        let mut t = Timeline::new(&0u64);
        for at in 1..=500u64 {
            t.reach(at, &at);
        }
        t.change(130, &1130);
        assert_eq!(t.reached, 130);
        assert_eq!(t.before(400), (130, &1130));
        assert_eq!(t.before(129), (128, &128));
        assert_eq!(t.changed_at(130), Some(&1130));
        assert_eq!(t.changed_at(128), None);
        // the copy at the change survives the thinning
        for at in 131..=2_000_000u64 {
            t.reach(at, &at);
        }
        assert_eq!(t.changed_at(130), Some(&1130));
        assert!(t.copies() <= MARKS + 2);
    }
}
