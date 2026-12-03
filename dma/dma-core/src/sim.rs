//! The DMA run (ported from `dma-simulator/js/dma.js`).  Φ is a lookup
//! table; the agent carries a pebble counter that Φ cannot read.

use crate::graph::Graph;
use crate::phi::{Act, Phi};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Termination {
    Never,
    AllPebbled,
    ReturnToStart,
    Exhausted,
}

impl Termination {
    pub const ALL: [Termination; 4] = [Termination::Never, Termination::AllPebbled, Termination::ReturnToStart, Termination::Exhausted];
    pub fn name(self) -> &'static str {
        match self {
            Termination::Never => "never",
            Termination::AllPebbled => "all-pebbled",
            Termination::ReturnToStart => "return-to-start",
            Termination::Exhausted => "exhausted",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Termination::Never => "Never",
            Termination::AllPebbled => "All pebbled",
            Termination::ReturnToStart => "Return to start (all pebbled)",
            Termination::Exhausted => "Pebble budget exhausted",
        }
    }
    pub fn parse(s: &str) -> Option<Termination> {
        Termination::ALL.into_iter().find(|t| t.name() == s)
    }
}

/// What one step did, for the status panel.
#[derive(Clone, Debug, PartialEq)]
pub struct StepResult {
    pub status: &'static str,
    pub action: String,
    pub exit_port: Option<i64>,
    pub input: Option<String>,
    pub terminated: bool,
    pub halt: Option<&'static str>,
}

#[derive(Clone, Debug)]
pub struct Sim {
    /// Shared, not copied, by the copies of the run that the timeline keeps.
    pub graph: Rc<Graph>,
    pub phi: Phi,
    pub termination: Termination,
    /// `None` = infinitely many pebbles.
    pub budget: Option<u64>,
    pub pebbles: Vec<bool>,
    pub visited: Vec<bool>,
    pub cur: usize,
    pub start: usize,
    /// `None` before the first move (the input `(⊥, ξ)`).
    pub entry: Option<usize>,
    pub carried: Option<u64>,
    pub initialized: bool,
    pub terminated: bool,
    pub halt: Option<&'static str>,
    pub steps: u64,
    pub moves: u64,
    pub last_edge: Option<(usize, usize)>,
    pub last: Option<StepResult>,
}

impl Sim {
    pub fn new(graph: impl Into<Rc<Graph>>, phi: Phi, budget: Option<u64>, termination: Termination) -> Sim {
        let graph = graph.into();
        let n = graph.n;
        let start = graph.root;
        let mut s = Sim {
            graph,
            phi,
            termination,
            budget,
            pebbles: vec![false; n],
            visited: vec![false; n],
            cur: start,
            start,
            entry: None,
            carried: budget,
            initialized: false,
            terminated: false,
            halt: None,
            steps: 0,
            moves: 0,
            last_edge: None,
            last: None,
        };
        s.reset();
        s
    }

    /// Back to the start vertex, no pebbles placed, the budget in hand.
    pub fn reset(&mut self) {
        self.pebbles.iter_mut().for_each(|b| *b = false);
        self.visited.iter_mut().for_each(|b| *b = false);
        self.start = self.graph.root;
        self.cur = self.start;
        self.visited[self.cur] = true;
        self.entry = None;
        self.carried = self.budget;
        self.initialized = false;
        self.terminated = false;
        self.halt = None;
        self.steps = 0;
        self.moves = 0;
        self.last_edge = None;
        self.last = None;
    }

    pub fn placed(&self) -> usize {
        self.pebbles.iter().filter(|&&b| b).count()
    }

    pub fn step(&mut self) -> StepResult {
        let r = self.step_inner();
        self.last = Some(r.clone());
        r
    }

    fn step_inner(&mut self) -> StepResult {
        if self.terminated {
            return StepResult { status: "Terminated", action: "Halt".into(), exit_port: None, input: None, terminated: true, halt: self.halt };
        }
        self.steps += 1;
        let u = self.cur;
        let d = self.graph.degree(u);
        let full = self.pebbles[u];
        let (op, input) = if !self.initialized {
            self.initialized = true;
            (self.phi.start, format!("(⊥, {})", d))
        } else {
            let p = self.entry.unwrap_or(0);
            let input = format!("({}, {}, {})", p, d, if full { 'f' } else { 'e' });
            match self.phi.trans.get(&(d, p, full)) {
                Some(&op) => (op, input),
                None => {
                    self.terminated = true;
                    self.halt = Some("Φ undefined");
                    return StepResult { status: "No transition", action: "Halt".into(), exit_port: None, input: Some(input), terminated: true, halt: self.halt };
                }
            }
        };

        // the action on the current vertex, before moving
        let mut action = op.act.name().to_string();
        match op.act {
            Act::Drop => {
                if !self.pebbles[u] && self.carried != Some(0) {
                    self.pebbles[u] = true;
                    if let Some(c) = self.carried.as_mut() {
                        *c -= 1;
                    }
                } else {
                    action = if self.pebbles[u] { "drop (no-op: full)" } else { "drop (no-op: no pebble)" }.into();
                }
            }
            Act::Pick => {
                if self.pebbles[u] {
                    self.pebbles[u] = false;
                    if let Some(c) = self.carried.as_mut() {
                        *c += 1;
                    }
                } else {
                    action = "pick (no-op: empty)".into();
                }
            }
            Act::Abstain => {}
        }

        // the move
        let half = if op.port >= 0 && (op.port as usize) < d { self.graph.adj[u].iter().find(|h| h.port as i64 == op.port).copied() } else { None };
        let Some(h) = half else {
            self.terminated = true;
            self.halt = Some("Invalid port");
            return StepResult { status: "Invalid port", action, exit_port: Some(op.port), input: Some(input), terminated: true, halt: self.halt };
        };
        self.cur = h.neighbor;
        self.entry = Some(h.neighbor_port);
        self.visited[self.cur] = true;
        self.moves += 1;
        self.last_edge = Some((u, h.neighbor));

        let mut r = StepResult { status: if full { "Full" } else { "Empty" }, action, exit_port: Some(op.port), input: Some(input), terminated: false, halt: None };
        self.apply_termination(&mut r);
        r
    }

    fn apply_termination(&mut self, r: &mut StepResult) {
        let all = self.pebbles.iter().all(|&b| b);
        let exhausted = matches!(self.budget, Some(b) if b > 0) && self.carried == Some(0);
        let at_start = self.cur == self.start;
        let reason = match self.termination {
            Termination::Never => None,
            Termination::AllPebbled if all => Some("All nodes pebbled"),
            Termination::ReturnToStart if all && at_start => Some("Returned to start with all pebbled"),
            Termination::Exhausted if exhausted => Some("Pebble budget exhausted"),
            _ => None,
        };
        if let Some(reason) = reason {
            self.terminated = true;
            self.halt = Some(reason);
            r.terminated = true;
            r.halt = Some(reason);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{graph, phi};

    fn sim(kind: &str, strategy: &str, budget: Option<u64>, t: Termination) -> Sim {
        let g = graph::build(kind, &[], "").unwrap();
        let p = phi::build(strategy, &g.degrees(), &[]).unwrap();
        Sim::new(g, p, budget, t)
    }

    #[test]
    fn basic_walk_on_a_cycle_goes_round() {
        let mut s = sim("cycle", "basic", Some(0), Termination::Never);
        // start: abstain, port 0 → vertex 1, entered by its port 0; then (0,2,e) → port 1 → vertex 2 …
        for i in 1..=8 {
            let r = s.step();
            assert_eq!(s.cur, i % 8, "{:?}", r);
        }
        assert!(s.visited.iter().all(|&b| b));
    }

    #[test]
    fn infinite_pebbles_cover_a_path_and_halt() {
        let mut s = sim("path", "basicPebble", None, Termination::AllPebbled);
        let mut guard = 0;
        while !s.terminated && guard < 10_000 {
            s.step();
            guard += 1;
        }
        assert_eq!(s.halt, Some("All nodes pebbled"));
        assert_eq!(s.placed(), 10);
        assert_eq!(s.carried, None);
    }

    #[test]
    fn budget_exhausts() {
        let mut s = sim("path", "basicPebble", Some(1), Termination::Exhausted);
        let r = s.step();
        assert!(r.terminated);
        assert_eq!(r.halt, Some("Pebble budget exhausted"));
        assert_eq!(r.action, "drop");
        assert_eq!(s.carried, Some(0));
        // stepping a halted run reports it
        assert_eq!(s.step().status, "Terminated");
    }

    #[test]
    fn drop_without_pebbles_is_a_noop() {
        let mut s = sim("path", "basicPebble", Some(0), Termination::Never);
        assert_eq!(s.step().action, "drop (no-op: no pebble)");
    }

    #[test]
    fn invalid_port_halts() {
        let mut s = sim("path", "basic", Some(0), Termination::Never);
        s.phi.start.port = 5;
        let r = s.step();
        assert_eq!(r.status, "Invalid port");
        assert!(s.terminated);
    }
}
