//! Treasure hunt by exploration sequences of doubling size (Ta-Shma and Zwick).
//!
//! In the phases N = 1, 2, 4, 8, ... the agent follows the exploration sequence
//! for size N from where it stands: having entered its vertex by port p, with
//! term x it leaves by port (p + x) mod deg.  At the start it has entered by no
//! port and acts as if it had entered by port 0.  It stops on the treasure.

use crate::graph::Graph;
use std::collections::BTreeSet;
use std::rc::Rc;

/// A 32-bit integer hash, the same as the atlas simulator's (so a seed gives the same terms).
pub fn mix(a: u32) -> u32 {
    let mut a = a ^ (a >> 16);
    a = a.wrapping_mul(0x7feb_352d);
    a ^= a >> 15;
    a = a.wrapping_mul(0x846c_a68b);
    a ^ (a >> 16)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SeqKind {
    /// The example's short illustrative sequences for N ≤ 8, then random ones of length N³.
    Example,
    N3,
    N2,
}

impl SeqKind {
    pub const ALL: [SeqKind; 3] = [SeqKind::Example, SeqKind::N3, SeqKind::N2];
    pub fn name(self) -> &'static str {
        match self {
            SeqKind::Example => "example",
            SeqKind::N3 => "n3",
            SeqKind::N2 => "n2",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            SeqKind::Example => "Simple example's (N ≤ 8), then random N³",
            SeqKind::N3 => "Random, length N³",
            SeqKind::N2 => "Random, length N²",
        }
    }
    pub fn parse(s: &str) -> Option<SeqKind> {
        match s {
            "example" => Some(SeqKind::Example),
            "n3" => Some(SeqKind::N3),
            "n2" => Some(SeqKind::N2),
            _ => None,
        }
    }
}

/// The figure's sequences: illustrative, not universal.
const EXAMPLE: [(u64, &[u32]); 4] = [(1, &[2]), (2, &[1, 2]), (4, &[1, 1, 2, 0]), (8, &[1, 2, 1, 1, 1, 1, 2, 2])];

/// The sequence for size N: a fixed list, or seeded random terms in 0 .. N-1 computed on demand.
#[derive(Clone, Debug)]
pub struct Sequence {
    pub size: u64,
    pub len: u64,
    fixed: Option<&'static [u32]>,
    base: u32,
}

impl Sequence {
    pub fn new(kind: SeqKind, size: u64, seed: u32) -> Sequence {
        if kind == SeqKind::Example {
            if let Some(&(_, s)) = EXAMPLE.iter().find(|e| e.0 == size) {
                return Sequence { size, len: s.len() as u64, fixed: Some(s), base: 0 };
            }
        }
        let len = if kind == SeqKind::N2 { size * size } else { size * size * size };
        let base = mix(mix(seed) ^ (size as u32).wrapping_mul(0x9e37_79b1));
        Sequence { size, len, fixed: None, base }
    }
    pub fn term(&self, i: u64) -> u32 {
        match self.fixed {
            Some(s) => s[i as usize],
            None => mix(self.base ^ mix((i + 1) as u32)) % self.size as u32,
        }
    }
    pub fn illustrative(&self) -> bool {
        self.fixed.is_some()
    }
}

/// One move: from `from`, entered by `p`, term `x`, out by `exit` = (p + x) mod `degree`, into `to` by `arrive`.
#[derive(Clone, Debug)]
pub struct Move {
    pub from: usize,
    pub to: usize,
    pub p: usize,
    pub x: u32,
    pub degree: usize,
    pub exit: usize,
    pub arrive: usize,
    pub size: u64,
    pub term: u64,
    pub phase_ended: bool,
}

/// Moves made in one phase.
#[derive(Clone, Debug)]
pub struct PhaseLog {
    pub size: u64,
    pub len: u64,
    pub moves: u64,
}

pub const MAX_MOVES: u64 = 5_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveMode {
    Forward,
    Bounce,
    Random,
}

impl MoveMode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Forward => "forward",
            Self::Bounce => "bounce",
            Self::Random => "random",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TreasureMotion {
    pub delay: u64,
    pub movement: Option<(u64, MoveMode)>,
}

impl TreasureMotion {
    pub fn parse_movement(text: &str) -> Result<Option<(u64, MoveMode)>, String> {
        if text == "none" {
            return Ok(None);
        }
        let bad = "treasure_move: expected <positive period>:<forward|bounce|random> or none";
        let (period, mode) = text.split_once(':').ok_or(bad)?;
        let period = period.parse().ok().filter(|&p| p > 0).ok_or(bad)?;
        let mode = match mode {
            "forward" | "port0" => MoveMode::Forward,
            "bounce" => MoveMode::Bounce,
            "random" => MoveMode::Random,
            _ => return Err(bad.into()),
        };
        Ok(Some((period, mode)))
    }

    /// The treasure is first visible at delay. Its first relocation is one full period later.
    pub fn departure(&self, tick: u64) -> Option<(u64, MoveMode)> {
        let elapsed = tick.checked_sub(self.delay)?;
        let (period, mode) = self.movement?;
        (elapsed > 0 && elapsed % period == 0).then_some((elapsed / period, mode))
    }

    pub fn enabled(&self) -> bool {
        self.delay > 0 || self.movement.is_some()
    }
}

#[derive(Clone)]
pub struct Run {
    /// Shared, not copied, by the copies of the run that the timeline keeps.
    pub graph: Rc<Graph>,
    pub start: usize,
    pub treasure: usize,
    pub initial_treasure: usize,
    pub motion: TreasureMotion,
    treasure_entry: Option<usize>,
    pub kind: SeqKind,
    pub seed: u32,
    pub cur: usize,
    /// The port the agent entered by (0 at the start, by convention).
    pub p: usize,
    pub seq: Sequence,
    /// Index of the next term in the current phase.
    pub i: u64,
    pub moves: u64,
    pub found: bool,
    pub stopped: bool,
    pub found_phase: Option<u64>,
    pub last: Option<Move>,
    pub phase_edges: BTreeSet<(usize, usize)>,
    pub phase_nodes: BTreeSet<usize>,
    pub log: Vec<PhaseLog>,
    pub d: usize,
    pub ed: usize,
}

impl Run {
    pub fn new(graph: impl Into<Rc<Graph>>, start: usize, treasure: usize, kind: SeqKind, seed: u32) -> Run {
        Self::with_motion(graph, start, treasure, kind, seed, TreasureMotion::default())
    }

    pub fn with_motion(graph: impl Into<Rc<Graph>>, start: usize, treasure: usize, kind: SeqKind, seed: u32, motion: TreasureMotion) -> Self {
        let graph = graph.into();
        let dist = graph.distances(start);
        let d = dist[treasure];
        let ed = graph.e_of(&dist, d);
        let seq = Sequence::new(kind, 1, seed);
        let mut r = Run {
            graph,
            start,
            treasure,
            initial_treasure: treasure,
            motion,
            treasure_entry: None,
            kind,
            seed,
            cur: start,
            p: 0,
            seq,
            i: 0,
            moves: 0,
            found: false,
            stopped: false,
            found_phase: None,
            last: None,
            phase_edges: BTreeSet::new(),
            phase_nodes: BTreeSet::new(),
            log: Vec::new(),
            d,
            ed,
        };
        r.reset();
        r
    }

    pub fn reset(&mut self) {
        self.cur = self.start;
        self.p = 0;
        self.seq = Sequence::new(self.kind, 1, self.seed);
        self.i = 0;
        self.moves = 0;
        self.treasure = self.initial_treasure;
        self.treasure_entry = None;
        self.found = self.motion.delay == 0 && self.start == self.treasure;
        self.found_phase = if self.found { Some(1) } else { None };
        self.stopped = false;
        self.last = None;
        self.phase_edges.clear();
        self.phase_nodes = BTreeSet::from([self.start]);
        self.log = vec![PhaseLog { size: 1, len: self.seq.len, moves: 0 }];
    }

    pub fn done(&self) -> bool {
        self.found || self.stopped
    }

    /// One move; None when the run is over.
    pub fn step(&mut self) -> Option<Move> {
        if self.done() {
            return None;
        }
        if self.moves >= MAX_MOVES {
            self.stopped = true;
            return None;
        }
        let v = self.cur;
        let degree = self.graph.degree(v);
        let x = self.seq.term(self.i);
        let exit = if degree == 0 { 0 } else { (self.p + x as usize) % degree };
        let (to, arrive) = self.graph.adj[v].get(exit).copied().unwrap_or((v, 0));
        let mut mv = Move { from: v, to, p: self.p, x, degree, exit, arrive, size: self.seq.size, term: self.i, phase_ended: false };
        self.cur = to;
        self.p = arrive;
        self.moves += 1;
        self.i += 1;
        self.phase_nodes.insert(to);
        if degree > 0 {
            self.phase_edges.insert((v.min(to), v.max(to)));
        }
        if let Some(l) = self.log.last_mut() {
            l.moves += 1;
        }
        if let Some((index, mode)) = self.motion.departure(self.moves) {
            self.move_treasure(index, mode);
        }
        if self.moves >= self.motion.delay && to == self.treasure {
            self.found = true;
            self.found_phase = Some(self.seq.size);
        } else if self.i >= self.seq.len {
            let size = self.seq.size * 2;
            self.seq = Sequence::new(self.kind, size, self.seed);
            self.i = 0;
            self.phase_edges.clear();
            self.phase_nodes = BTreeSet::from([to]);
            self.log.push(PhaseLog { size, len: self.seq.len, moves: 0 });
            mv.phase_ended = true;
        }
        self.last = Some(mv.clone());
        Some(mv)
    }

    fn move_treasure(&mut self, index: u64, mode: MoveMode) {
        let ports = &self.graph.adj[self.treasure];
        if ports.is_empty() {
            return;
        }
        let exit = match mode {
            MoveMode::Forward => 0,
            MoveMode::Bounce => self.treasure_entry.unwrap_or(0),
            MoveMode::Random => mix(self.seed ^ mix(index as u32)) as usize % ports.len(),
        };
        let (vertex, entry) = ports[exit];
        self.treasure = vertex;
        self.treasure_entry = Some(entry);
    }

    /// The first phase with N ≥ n: from there a universal sequence must reach the treasure.
    pub fn guaranteed_phase(&self) -> u64 {
        let mut s = 1u64;
        while (s as usize) < self.graph.n {
            s *= 2;
        }
        s
    }
}

#[cfg(test)]
mod motion_tests {
    use super::*;
    use crate::graph;

    #[test]
    fn a_treasure_at_start_is_found_only_after_its_delay() {
        let g = graph::build("path", &[("n".into(), 2)], "").unwrap();
        let mut run = Run::with_motion(g, 0, 0, SeqKind::Example, 1, TreasureMotion { delay: 2, movement: None });
        assert!(!run.found);
        run.step();
        assert!(!run.found);
        run.step();
        assert!(run.found);
        assert_eq!(run.moves, 2);
    }

    #[test]
    fn motion_is_seeded_and_uses_valid_graph_edges() {
        let g = graph::build("cycle", &[], "").unwrap();
        let motion = TreasureMotion { delay: 2, movement: Some((3, MoveMode::Random)) };
        assert_eq!(motion.departure(2), None);
        assert_eq!(motion.departure(4), None);
        assert_eq!(motion.departure(5), Some((1, MoveMode::Random)));
        let mut first = Run::with_motion(g.clone(), 0, 4, SeqKind::Example, 7, motion);
        let mut second = Run::with_motion(g, 0, 4, SeqKind::Example, 7, motion);
        for index in 1..20 {
            let from = first.treasure;
            first.move_treasure(index, MoveMode::Random);
            second.move_treasure(index, MoveMode::Random);
            assert_eq!(first.treasure, second.treasure);
            assert!(first.graph.adj[from].iter().any(|&(to, _)| to == first.treasure));
        }
    }
}
