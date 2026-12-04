//! The DMA run (ported from `dma-simulator/js/dma.js`).  Φ is a lookup
//! table; the agent carries a pebble counter that Φ cannot read.

use crate::graph::Graph;
use crate::phi::{Act, Phi};
use crate::temporal::Dynamics;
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
pub struct Agent {
    pub cur: usize,
    pub start: usize,
    /// None before the first successful move (the input `(⊥, ξ)`).
    pub entry: Option<usize>,
    pub carried: Option<u64>,
    pub halt: Option<&'static str>,
}

impl Agent {
    fn new(start: usize, budget: Option<u64>) -> Self {
        Self { cur: start, start, entry: None, carried: budget, halt: None }
    }
}

#[derive(Clone, Debug)]
pub struct Sim {
    /// Shared, not copied, by the copies of the run that the timeline keeps.
    pub graph: Rc<Graph>,
    pub phi: Phi,
    pub termination: Termination,
    /// Per-agent budget. `None` means infinitely many pebbles.
    pub budget: Option<u64>,
    pub pebbles: Vec<bool>,
    pub visited: Vec<bool>,
    pub agents: Vec<Agent>,
    pub last_agent: usize,
    next_agent: usize,
    round: u64,
    pub(crate) dynamics: Dynamics,
    pub terminated: bool,
    pub halt: Option<&'static str>,
    pub steps: u64,
    pub moves: u64,
    pub last_edge: Option<(usize, usize)>,
    pub last: Option<StepResult>,
}

// The existing single-agent snapshot and renderer use the last active agent.
impl std::ops::Deref for Sim {
    type Target = Agent;

    fn deref(&self) -> &Agent {
        &self.agents[self.last_agent]
    }
}

impl Sim {
    pub fn new(graph: Graph, phi: Phi, budget: Option<u64>, termination: Termination) -> Self {
        let start = graph.root;
        Self::with_modes(graph, phi, budget, termination, &[start], Dynamics::Static)
    }

    pub(crate) fn with_modes(graph: Graph, phi: Phi, budget: Option<u64>, termination: Termination, starts: &[usize], dynamics: Dynamics) -> Self {
        let n = graph.n;
        let mut s = Self {
            graph: Rc::new(graph), phi, termination, budget, dynamics,
            pebbles: vec![false; n],
            visited: vec![false; n],
            agents: starts.iter().map(|&start| Agent::new(start, budget)).collect(),
            last_agent: 0,
            next_agent: 0,
            round: 0,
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

    /// Back to the start vertices, no pebbles placed, each budget in hand.
    pub fn reset(&mut self) {
        self.pebbles.fill(false);
        self.visited.fill(false);
        for agent in &mut self.agents {
            *agent = Agent::new(agent.start, self.budget);
            self.visited[agent.start] = true;
        }
        self.last_agent = 0;
        self.next_agent = 0;
        self.round = 0;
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
        while self.agents[self.next_agent].halt.is_some() {
            self.advance_scheduler();
        }
        self.last_agent = self.next_agent;
        let round = self.round;
        self.advance_scheduler();
        self.steps += 1;
        let a = &mut self.agents[self.last_agent];
        let u = a.cur;
        let d = self.graph.degree(u);
        let full = self.pebbles[u];
        let (op, input) = if let Some(p) = a.entry {
            let input = format!("({}, {}, {})", p, d, if full { 'f' } else { 'e' });
            match self.phi.trans.get(&(d, p, full)) {
                Some(&op) => (op, input),
                None => return self.retire("No transition", "Halt".into(), None, input, "Φ undefined"),
            }
        } else {
            (self.phi.start, format!("(⊥, {})", d))
        };
        let half = usize::try_from(op.port).ok().and_then(|port| {
            // Legacy graphs check against degree. Directed custom exits may
            // have sparse labels and can be named explicitly in the table.
            let valid = port < d || self.graph.edges.iter().any(|e| e.directed && e.u == u && e.port_u == port);
            valid.then(|| self.graph.adj[u].iter().find(|h| h.port == port).copied()).flatten()
        });
        if let Some(h) = half {
            if !self.dynamics.available(h.edge, round) {
                self.last_edge = None;
                return StepResult { status: "Edge unavailable", action: "blocked".into(), exit_port: Some(op.port), input: Some(input), terminated: false, halt: None };
            }
        }

        let mut action = op.act.name().to_string();
        match op.act {
            Act::Drop => {
                if !full && a.carried != Some(0) {
                    self.pebbles[u] = true;
                    if let Some(c) = a.carried.as_mut() {
                        *c -= 1;
                    }
                } else {
                    action = if full { "drop (no-op: full)" } else { "drop (no-op: no pebble)" }.into();
                }
            }
            Act::Pick => {
                if full {
                    self.pebbles[u] = false;
                    if let Some(c) = a.carried.as_mut() {
                        *c = c.saturating_add(1);
                    }
                } else {
                    action = "pick (no-op: empty)".into();
                }
            }
            Act::Abstain => {}
        }

        let Some(h) = half else {
            return self.retire("Invalid port", action, Some(op.port), input, "Invalid port");
        };
        a.cur = h.neighbor;
        a.entry = Some(h.neighbor_port);
        self.visited[a.cur] = true;
        self.moves += 1;
        self.last_edge = Some((u, h.neighbor));

        let status = if full { "Full" } else { "Empty" };
        if self.termination == Termination::Exhausted && matches!(self.budget, Some(b) if b > 0) && self.carried == Some(0) {
            return self.retire(status, action, Some(op.port), input, "Pebble budget exhausted");
        }
        let reason = self.goal_reached();
        if let Some(reason) = reason {
            self.terminated = true;
            self.halt = Some(reason);
        }
        StepResult { status, action, exit_port: Some(op.port), input: Some(input), terminated: self.terminated, halt: reason }
    }

    fn advance_scheduler(&mut self) {
        self.next_agent += 1;
        if self.next_agent == self.agents.len() {
            self.next_agent = 0;
            self.round += 1;
        }
    }

    fn goal_reached(&self) -> Option<&'static str> {
        match self.termination {
            Termination::AllPebbled if self.pebbles.iter().all(|&b| b) => Some("All nodes pebbled"),
            Termination::ReturnToStart
                if self.pebbles.iter().all(|&b| b)
                    && self.agents.iter().any(|a| a.halt.is_none())
                    && self.agents.iter().all(|a| a.halt.is_some() || a.cur == a.start) =>
            {
                Some("Returned to start with all pebbled")
            }
            _ => None,
        }
    }

    fn retire(&mut self, status: &'static str, action: String, exit_port: Option<i64>, input: String, reason: &'static str) -> StepResult {
        self.agents[self.last_agent].halt = Some(reason);
        let goal = self.goal_reached();
        if let Some(goal) = goal {
            self.terminated = true;
            self.halt = Some(goal);
        } else if self.agents.iter().all(|a| a.halt.is_some()) {
            self.terminated = true;
            self.halt = Some(if self.agents.len() == 1 { reason } else { "All agents halted" });
        }
        StepResult { status, action, exit_port, input: Some(input), terminated: self.terminated, halt: goal.or(Some(reason)) }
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

#[cfg(test)]
mod multi_tests {
    use super::*;
    use crate::{graph, phi};

    #[test]
    fn a_retired_agent_does_not_halt_its_peer() {
        let g = graph::build("custom", &[("n".into(), 3)], "0.0->1.0,1.0->0.0").unwrap();
        let p = phi::build("basic", &g.degrees(), &[]).unwrap();
        let mut s = Sim::with_modes(g, p, Some(0), Termination::Never, &[2, 0], Dynamics::Static);
        assert_eq!(s.step().status, "Invalid port");
        assert!(!s.terminated);
        assert_eq!(s.agents[0].halt, Some("Invalid port"));
        s.step();
        s.step();
        assert_eq!(s.last_agent, 1);
        assert_eq!(s.moves, 2);
        assert_eq!(s.agents[1].cur, 0);
    }

    #[test]
    fn all_agents_share_the_same_temporal_round() {
        let g = graph::build("custom", &[("n".into(), 2)], "0-1").unwrap();
        let p = phi::build("basic", &g.degrees(), &[]).unwrap();
        let dynamics = Dynamics::parse(&g, None, &["0-1:2:1".into()]).unwrap();
        let mut s = Sim::with_modes(g, p, Some(0), Termination::Never, &[0, 0], dynamics);
        for _ in 0..2 {
            assert_eq!(s.step().status, "Edge unavailable");
        }
        for id in 0..2 {
            assert_eq!(s.step().status, "Empty");
            assert_eq!(s.agents[id].cur, 1);
        }
        s.reset();
        assert_eq!(s.step().status, "Edge unavailable");
    }

    #[test]
    fn retirement_checks_both_pebble_goals() {
        let g = graph::build("custom", &[("n".into(), 1)], "").unwrap();
        let p = phi::build("basicPebble", &g.degrees(), &[]).unwrap();
        let mut s = Sim::new(g, p, None, Termination::AllPebbled);
        assert_eq!(s.step().halt, Some("All nodes pebbled"));

        let g = graph::build("custom", &[("n".into(), 2)], "0-1").unwrap();
        let p = phi::build("basic", &g.degrees(), &[]).unwrap();
        let mut s = Sim::with_modes(g, p, None, Termination::ReturnToStart, &[0, 1], Dynamics::Static);
        s.pebbles.fill(true);
        s.agents[0].cur = 1;
        s.phi.start.port = 7;
        assert_eq!(s.step().halt, Some("Returned to start with all pebbled"));
        assert_eq!(s.agents[0].halt, Some("Invalid port"));
    }

}
