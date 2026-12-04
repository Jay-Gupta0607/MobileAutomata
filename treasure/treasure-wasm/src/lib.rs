//! Treasure hunt in the browser.
//!
//! One deterministic agent starts at a vertex s of a port-labelled graph it does
//! not know and must reach the treasure at an unknown vertex v*, which it
//! recognises only when it stands on it.  It runs treasure hunt by exploration
//! sequences of doubling size (Ta-Shma and Zwick): in the phases N = 1, 2, 4, ...
//! it follows the sequence for size N, leaving by port (p + x) mod deg.
//!
//! Everything is computed here: the graph families, the sequences, the run,
//! the layout and the SVG picture.  The crate has no dependencies and exports
//! the same four C-ABI functions as the other engines (`alloc`, `dealloc`,
//! `run`, `free_result`): `run` takes a UTF-8 request in a small line protocol
//! (see [`handle`]) and returns length-prefixed UTF-8 JSON.  The run is kept in
//! the module between calls (one per WebAssembly instance), with its timeline
//! (`timeline.rs`), so that `cmd back` and `cmd goto` can return to any move it
//! has reached.

mod geometric;
pub mod graph;
pub mod hunt;
pub mod render;
// the same module as DMA's; a change of anything here restarts the run, so the marks of a change go unused
#[allow(dead_code)]
mod timeline;

use graph::Graph;
use hunt::{Move, MoveMode, Run, SeqKind, TreasureMotion};
use std::cell::RefCell;
use std::fmt::Write;
use timeline::Timeline;

/// The live run, the graph with its default ports (for re-shuffling), and the run's history.
pub struct Session {
    pub kind: String,
    pub base: Graph,
    pub portseed: u32,
    pub run: Run,
    tl: Timeline<Run>,
}

impl Session {
    /// A new run (from the start), with a new timeline.
    fn restart(&mut self, run: Run) {
        self.tl = Timeline::new(&run);
        self.run = run;
    }

    /// One move; None when the run is over.
    fn advance(&mut self) -> Option<Move> {
        let m = self.run.step()?;
        if self.run.moves > self.tl.reached {
            self.tl.reach(self.run.moves, &self.run);
        }
        Some(m)
    }

    /// Puts the run at move `to` of its timeline (at most the furthest it has reached).  The run is
    /// deterministic (a change of anything restarts it), so the moves replayed are the ones it made.
    fn goto(&mut self, to: u64) {
        let to = to.min(self.tl.reached);
        let (at, mark) = self.tl.before(to);
        if !(at <= self.run.moves && self.run.moves <= to) {
            self.run = mark.clone();
        }
        while self.run.moves < to && self.run.step().is_some() {}
    }
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

// ------------------------------------------------------------------ request
#[derive(Default, Debug)]
struct Request {
    cmd: String,
    graph: Option<String>,
    gparams: Vec<(String, i64)>,
    edges: String,
    start: Option<String>,
    treasure: Option<String>,
    treasure_delay: Option<u64>,
    treasure_move: Option<Option<(u64, MoveMode)>>,
    geometric: geometric::Options,
    sequence: Option<String>,
    seed: Option<u32>,
    portseed: Option<u32>,
    count: Option<u64>,
    to: Option<u64>,
    svg: bool,
    bad: Vec<String>,
}

fn parse(input: &str) -> Request {
    let mut r = Request { svg: true, ..Default::default() };
    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, val) = line.split_once(char::is_whitespace).map_or((line, ""), |(k, v)| (k, v.trim()));
        let not_whole = |what: &str| format!("{} must be a whole number (got \"{}\")", what, val);
        match key {
            "cmd" => r.cmd = val.to_string(),
            "graph" => r.graph = Some(val.to_string()),
            "edges" => r.edges = val.to_string(),
            "start" => r.start = Some(val.to_string()),
            "treasure" => r.treasure = Some(val.to_string()),
            "treasure_delay" => match val.parse() {
                Ok(delay) => r.treasure_delay = Some(delay),
                Err(_) => r.bad.push(not_whole("treasure_delay")),
            },
            "treasure_move" => match TreasureMotion::parse_movement(val) {
                Ok(movement) => r.treasure_move = Some(movement),
                Err(e) => r.bad.push(e),
            },
            "domain" => r.geometric.domain = Some(val.to_string()),
            "communication" => r.geometric.communication = Some(val.to_string()),
            "radius" => r.geometric.radius = Some(val.to_string()),
            "sender" => r.geometric.sender = Some(val.to_string()),
            "speeds" => r.geometric.speeds = Some(val.to_string()),
            "faults" => r.geometric.faults = Some(val.to_string()),
            "sequence" => r.sequence = Some(val.to_string()),
            // seeds out of range are taken to the nearest end, as the graphs' parameters are
            "seed" => match whole(val) {
                Some(v) => r.seed = Some(v.clamp(1, u32::MAX as i64) as u32),
                None => r.bad.push(not_whole("seed")),
            },
            "portseed" => match whole(val) {
                Some(v) => r.portseed = Some(v.clamp(0, u32::MAX as i64) as u32),
                None => r.bad.push(not_whole("portseed")),
            },
            "count" | "max" | "to" => match whole(val) {
                Some(v) if v >= 0 && key == "to" => r.to = Some(v as u64),
                Some(v) if v >= 0 => r.count = Some(v as u64),
                _ => r.bad.push(format!("{} must be a whole number of moves, 0 or more (got \"{}\")", key, val)),
            },
            "svg" => r.svg = val != "0" && val != "false",
            _ => match key.strip_prefix("graph.") {
                Some(k) => match whole(val) {
                    Some(v) => r.gparams.push((k.to_string(), v)),
                    None => r.bad.push(not_whole(key)),
                },
                None => r.bad.push(format!("unknown line \"{}\"", line)),
            },
        }
    }
    r
}

/// A whole number; digits beyond the range of i64 count as its nearest end (callers clamp anyway).
fn whole(v: &str) -> Option<i64> {
    let digits = v.strip_prefix('-').unwrap_or(v);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(v.parse::<i64>().unwrap_or(if v.starts_with('-') { i64::MIN } else { i64::MAX }))
}

/// A vertex by id or by name (the example's s, a, b, ...).
fn vertex(g: &Graph, s: &str, what: &str) -> Result<usize, String> {
    if s.is_empty() {
        return Err(format!("{}: no vertex given", what));
    }
    if let Some(names) = &g.names {
        if let Some(i) = names.iter().position(|x| x == s) {
            return Ok(i);
        }
    }
    match s.parse::<usize>() {
        Ok(v) if v < g.n => Ok(v),
        _ => Err(format!("{}: vertex {} is not in the graph (0..{})", what, s, g.n - 1)),
    }
}

fn parse_seq(s: &str) -> Result<SeqKind, String> {
    SeqKind::parse(s).ok_or_else(|| format!("unknown sequence {} (example, n3, n2)", s))
}

// ------------------------------------------------------------------ JSON
fn js(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn opt<T: std::fmt::Display>(v: Option<T>) -> String {
    v.map_or("null".to_string(), |x| x.to_string())
}

fn err(msg: &str) -> String {
    format!("{{\"status\":\"error\",\"message\":{}}}", js(msg))
}

fn catalog() -> String {
    let graphs: Vec<String> = graph::GRAPH_TYPES
        .iter()
        .map(|t| {
            let ps: Vec<String> = t
                .params
                .iter()
                .map(|p| format!("{{\"key\":{},\"label\":{},\"default\":{},\"min\":{},\"max\":{}}}", js(p.key), js(p.label), p.default, p.min, p.max))
                .collect();
            format!("{{\"key\":{},\"label\":{},\"params\":[{}]}}", js(t.key), js(t.label), ps.join(","))
        })
        .collect();
    let seqs: Vec<String> = SeqKind::ALL.iter().map(|k| format!("{{\"key\":{},\"label\":{}}}", js(k.name()), js(k.label()))).collect();
    format!(
        "{{\"status\":\"ok\",\"system\":\"treasure\",\"version\":{},\"graphs\":[{}],\"sequences\":[{}],\"maxNodes\":{},\"maxMoves\":{}}}",
        js(env!("CARGO_PKG_VERSION")),
        graphs.join(","),
        seqs.join(","),
        graph::MAX_NODES,
        hunt::MAX_MOVES
    )
}

fn graph_json(s: &Session) -> String {
    let g = &s.run.graph;
    let edges: Vec<String> = g.edges().iter().map(|e| format!("[{},{},{},{}]", e.0, e.1, e.2, e.3)).collect();
    let pos: Vec<String> = g.pos.iter().map(|(x, y)| format!("[{:.1},{:.1}]", x, y)).collect();
    let deg: Vec<String> = (0..g.n).map(|v| g.degree(v).to_string()).collect();
    let names = g.names.as_ref().map_or("null".to_string(), |n| format!("[{}]", n.iter().map(|x| js(x)).collect::<Vec<_>>().join(",")));
    format!(
        "{{\"kind\":{},\"n\":{},\"m\":{},\"names\":{},\"degrees\":[{}],\"edges\":[{}],\"positions\":[{}],\"portseed\":{}}}",
        js(&s.kind),
        g.n,
        g.m(),
        names,
        deg.join(","),
        edges.join(","),
        pos.join(","),
        s.portseed
    )
}

fn state_json(r: &Run, reached: u64) -> String {
    let len = r.seq.len;
    let (from, to) = if len <= 16 { (0, len) } else { let a = r.i.saturating_sub(4); (a, (a + 9).min(len)) };
    let terms: Vec<String> = (from..to).map(|i| r.seq.term(i).to_string()).collect();
    let phases: Vec<String> = r.log.iter().map(|l| format!("{{\"N\":{},\"length\":{},\"moves\":{}}}", l.size, l.len, l.moves)).collect();
    format!(
        "{{\"n\":{},\"m\":{},\"start\":{},\"treasure\":{},\"cur\":{},\"entry\":{},\"N\":{},\"term\":{},\"length\":{},\"next\":{},\"window\":{{\"from\":{},\"terms\":[{}]}},\"illustrative\":{},\"sequence\":\"{}\",\"seed\":{},\"moves\":{},\"found\":{},\"stopped\":{},\"foundPhase\":{},\"guaranteedPhase\":{},\"d\":{},\"ed\":{},\"phases\":[{}],\"reached\":{}}}",
        r.graph.n,
        r.graph.m(),
        r.start,
        r.treasure,
        r.cur,
        if r.moves == 0 { "null".to_string() } else { r.p.to_string() },
        r.seq.size,
        r.i,
        len,
        if r.done() { "null".to_string() } else { r.seq.term(r.i).to_string() },
        from,
        terms.join(","),
        r.seq.illustrative(),
        r.kind.name(),
        r.seed,
        r.moves,
        r.found,
        r.stopped,
        opt(r.found_phase),
        r.guaranteed_phase(),
        r.d,
        r.ed,
        phases.join(","),
        reached
    )
}

fn last_json(r: &Run) -> String {
    match &r.last {
        None => "null".to_string(),
        Some(m) => format!(
            "{{\"from\":{},\"to\":{},\"p\":{},\"x\":{},\"degree\":{},\"exit\":{},\"arrive\":{},\"N\":{},\"term\":{},\"phaseEnded\":{}}}",
            m.from, m.to, m.p, m.x, m.degree, m.exit, m.arrive, m.size, m.term, m.phase_ended
        ),
    }
}

impl Request {
    fn motion(&self, previous: TreasureMotion) -> TreasureMotion {
        TreasureMotion {
            delay: self.treasure_delay.unwrap_or(previous.delay),
            movement: self.treasure_move.unwrap_or(previous.movement),
        }
    }
}

fn snapshot(s: &Session, full: bool, svg: bool) -> String {
    let mut o = String::from("{\"status\":\"ok\"");
    if full {
        let _ = write!(o, ",\"graph\":{}", graph_json(s));
    }
    let _ = write!(o, ",\"state\":{},\"last\":{}", state_json(&s.run, s.tl.reached), last_json(&s.run));
    let r = &s.run;
    if r.motion.enabled() {
        let movement = r.motion.movement.map_or("null".to_string(), |(period, mode)| {
            format!("{{\"period\":{period},\"mode\":\"{}\"}}", mode.name())
        });
        let _ = write!(o, ",\"treasureMotion\":{{\"initial\":{},\"delay\":{},\"active\":{},\"movement\":{}}}",
            r.initial_treasure, r.motion.delay, r.moves >= r.motion.delay, movement);
    }
    if svg {
        let _ = write!(o, ",\"svg\":{}", js(&render::svg(&s.run)));
    }
    o.push('}');
    o
}

// ------------------------------------------------------------------ commands
/// Runs one request.  The protocol is one `key value` per line:
///
/// ```text
/// cmd catalog                      the graph families and sequences with their parameters
/// cmd build                        a new run:
///   graph <type>                     example | path | cycle | grid | tree | random | custom
///   graph.<param> <int>              e.g. graph.n 12, graph.seed 7 (clamped to the catalog range)
///   edges <text>                     custom: u-v,u-v,... (ports in list order), u.pu-v.pv,... (explicit
///                                    ports), either one optionally after `n start` (the workbench's import format)
///   start <vertex>                   the start s (default: the family's)
///   treasure <vertex>                the treasure v* (default: the example's t unless it is the start, else a farthest vertex)
///   treasure_delay <moves>           visible from this tick (default 0)
///   treasure_move <period>:<mode>    forward (port 0), bounce (backtrack), random, or none
///   sequence <key>                   example | n3 | n2 (default example)
///   seed <int>                       of the random sequences (default 1)
///   portseed <int>                   0 keeps the family's ports, otherwise they are shuffled (seeded)
/// cmd geometric                    standalone line/plane search; see geometric::run
/// cmd place                        start, treasure and/or motion; the run restarts
/// cmd sequence                     sequence and/or seed; the run restarts
/// cmd ports                        portseed; the run restarts
/// cmd reset                        back to the start (a new timeline)
/// cmd step                         count <n> moves (default 1)
/// cmd phase                        to the end of the current phase (or the treasure)
/// cmd run                          until the treasure, at most max <n> moves (default 5 000 000)
/// cmd back                         count <n> moves back (default 1)
/// cmd goto                         to <move>: any move from 0 to the furthest reached (state.reached)
/// cmd state                        everything: graph, state, last move, picture
/// svg 0                            leave the SVG picture out of the answer
/// ```
pub fn handle(input: &str) -> String {
    let r = parse(input);
    if let Some(b) = r.bad.first() {
        return err(b);
    }
    if r.cmd != "geometric" && r.geometric.present() {
        return err("domain, communication, radius, sender, speeds and faults require cmd geometric");
    }
    if !matches!(r.cmd.as_str(), "build" | "place" | "geometric") && (r.treasure_delay.is_some() || r.treasure_move.is_some()) {
        return err("treasure_delay and treasure_move apply to build, place and geometric");
    }
    match r.cmd.as_str() {
        "catalog" => return catalog(),
        "build" => return build(&r),
        "geometric" => return geometric::run(&r).unwrap_or_else(|e| err(&e)),
        "" => return err("cmd: missing"),
        _ => {}
    }
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(s) = guard.as_mut() else { return err("no run yet: send cmd build first") };
        match r.cmd.as_str() {
            "state" => snapshot(s, true, r.svg),
            "reset" => {
                s.run.reset();
                s.tl = Timeline::new(&s.run);
                snapshot(s, false, r.svg)
            }
            "step" | "run" => {
                let n = r.count.unwrap_or(if r.cmd == "step" { 1 } else { hunt::MAX_MOVES }).min(hunt::MAX_MOVES);
                for _ in 0..n {
                    if s.advance().is_none() {
                        break;
                    }
                }
                snapshot(s, false, r.svg)
            }
            "phase" => {
                while let Some(m) = s.advance() {
                    if m.phase_ended {
                        break;
                    }
                }
                snapshot(s, false, r.svg)
            }
            "back" => {
                s.goto(s.run.moves.saturating_sub(r.count.unwrap_or(1)));
                snapshot(s, false, r.svg)
            }
            "goto" => match r.to {
                Some(to) => {
                    s.goto(to);
                    snapshot(s, false, r.svg)
                }
                None => err("goto: give the move, e.g. to 12"),
            },
            "place" | "sequence" | "ports" => {
                let g = s.run.graph.clone();
                let mut start = s.run.start;
                let mut treasure = s.run.initial_treasure;
                if let Some(v) = &r.start {
                    match vertex(&g, v, "start") {
                        Ok(v) => start = v,
                        Err(e) => return err(&e),
                    }
                }
                if let Some(v) = &r.treasure {
                    match vertex(&g, v, "treasure") {
                        Ok(v) => treasure = v,
                        Err(e) => return err(&e),
                    }
                }
                let kind = match &r.sequence {
                    Some(k) => match parse_seq(k) {
                        Ok(k) => k,
                        Err(e) => return err(&e),
                    },
                    None => s.run.kind,
                };
                let seed = r.seed.unwrap_or(s.run.seed);
                let mut graph = g;
                if let Some(ps) = r.portseed {
                    s.portseed = ps;
                    graph = graph::shuffle_ports(&s.base, ps).into();
                }
                s.restart(Run::with_motion(graph, start, treasure, kind, seed, r.motion(s.run.motion)));
                snapshot(s, r.portseed.is_some(), r.svg)
            }
            other => err(&format!("unknown cmd {}", other)),
        }
    })
}

fn build(r: &Request) -> String {
    let kind = r.graph.as_deref().unwrap_or("example");
    let base = match graph::build(kind, &r.gparams, &r.edges) {
        Ok(g) => g,
        Err(e) => return err(&e),
    };
    let portseed = r.portseed.unwrap_or(0);
    let g = graph::shuffle_ports(&base, portseed);
    let start = match &r.start {
        Some(v) => match vertex(&g, v, "start") {
            Ok(v) => v,
            Err(e) => return err(&e),
        },
        None => g.start,
    };
    let treasure = match &r.treasure {
        Some(v) => match vertex(&g, v, "treasure") {
            Ok(v) => v,
            Err(e) => return err(&e),
        },
        // the example keeps its treasure t unless the start is t
        None => match g.treasure {
            Some(t) if t != start => t,
            _ => g.farthest(start),
        },
    };
    let seq = match parse_seq(r.sequence.as_deref().unwrap_or("example")) {
        Ok(k) => k,
        Err(e) => return err(&e),
    };
    let run = Run::with_motion(g, start, treasure, seq, r.seed.unwrap_or(1), r.motion(TreasureMotion::default()));
    let tl = Timeline::new(&run);
    let session = Session { kind: kind.to_string(), base, portseed, run, tl };
    let out = snapshot(&session, true, r.svg);
    SESSION.with(|c| *c.borrow_mut() = Some(session));
    out
}

// ------------------------------------------------------------------ the C ABI
/// A buffer of `len` bytes the caller fills with the request.
#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut v: Vec<u8> = Vec::with_capacity(len.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// Frees a buffer from `alloc` (`len` as requested).
///
/// # Safety
/// `ptr` must come from `alloc(len)`.
#[no_mangle]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
}

/// Runs a request; returns a buffer holding a little-endian `u32` length
/// followed by that many bytes of UTF-8 JSON.  Free it with `free_result`.
///
/// # Safety
/// `ptr..ptr+len` must be readable.
#[no_mangle]
pub unsafe extern "C" fn run(ptr: *const u8, len: usize) -> *mut u8 {
    let input = std::str::from_utf8(std::slice::from_raw_parts(ptr, len)).unwrap_or("");
    let out = handle(input).into_bytes();
    let mut buf: Vec<u8> = Vec::with_capacity(out.len() + 4);
    buf.extend_from_slice(&(out.len() as u32).to_le_bytes());
    buf.extend_from_slice(&out);
    let p = buf.as_mut_ptr();
    std::mem::forget(buf);
    p
}

/// Frees a buffer returned by `run`.
///
/// # Safety
/// `ptr` must come from `run`.
#[no_mangle]
pub unsafe extern "C" fn free_result(ptr: *mut u8) {
    let n = u32::from_le_bytes([*ptr, *ptr.add(1), *ptr.add(2), *ptr.add(3)]) as usize;
    drop(Vec::from_raw_parts(ptr, 0, n + 4));
}

#[cfg(test)]
mod tests {
    use super::*;
    use hunt::Sequence;

    fn path_of(kind: &str, edges: &str, start: Option<&str>, treasure: Option<&str>, seq: SeqKind) -> (Vec<String>, Run) {
        let g = graph::build(kind, &[], edges).unwrap();
        let s = start.map_or(g.start, |v| vertex(&g, v, "start").unwrap());
        let t = treasure.map_or(g.treasure.unwrap_or_else(|| g.farthest(s)), |v| vertex(&g, v, "treasure").unwrap());
        let mut run = Run::new(g, s, t, seq, 1);
        let mut p = vec![run.graph.name(run.cur)];
        while run.step().is_some() {
            p.push(run.graph.name(run.cur));
        }
        (p, run)
    }

    #[test]
    fn the_example_reproduces_the_atlas_figure() {
        let (p, run) = path_of("example", "", None, None, SeqKind::Example);
        assert_eq!(p.join(""), "sacbsadasaceft");
        assert_eq!((run.moves, run.found_phase, run.d, run.ed), (13, Some(8), 3, 7));
        let per: Vec<u64> = run.log.iter().map(|l| l.moves).collect();
        assert_eq!(per, vec![1, 2, 4, 6]);
    }

    #[test]
    fn random_terms_match_the_javascript_engine() {
        // values printed by the atlas simulator's engine.js
        assert_eq!([0, 1, 2, 3, 0xdead_beef].map(hunt::mix), [0, 1_753_845_952, 3_507_691_905, 1_408_362_973, 3_861_431_939]);
        for (seed, n, i, want) in [(1, 8, 0, 1), (1, 8, 1, 5), (1, 8, 511, 7), (7, 16, 100, 5), (123_456, 32, 32_767, 1), (4_294_967_295, 4, 3, 3)] {
            assert_eq!(Sequence::new(SeqKind::N3, n, seed).term(i), want, "seed {} N {} i {}", seed, n, i);
        }
        assert_eq!(Sequence::new(SeqKind::N2, 16, 5).term(7), 12);
    }

    #[test]
    fn every_family_and_sequence_finds_the_treasure() {
        for t in graph::GRAPH_TYPES {
            for seq in SeqKind::ALL {
                let (_, run) = path_of(t.key, "0-1,1-2,2-3,3-0,2-4", None, None, seq);
                assert!(run.found && run.cur == run.treasure, "{} {:?}", t.key, seq);
                run.graph.adj.iter().enumerate().for_each(|(v, row)| {
                    row.iter().enumerate().for_each(|(q, &(u, r))| assert_eq!(run.graph.adj[u][r], (v, q), "{} ports", t.key))
                });
            }
        }
    }

    #[test]
    fn custom_edge_lists() {
        let user = "32 0 0-1,0-2,2-3,0-4,2-5,3-6,0-7,5-8,0-9,6-10,9-11,6-12,12-13,4-14,6-15,15-16,0-17,2-18,11-19,18-20,4-21,17-22,4-23,6-24,16-25,3-26,16-27,18-28,17-29,15-30,19-31,3-4,6-20,5-31,1-6,11-20,13-30,9-30,5-24,6-19,9-29,22-28,9-15";
        let g = graph::build("custom", &[], user).unwrap();
        assert_eq!((g.n, g.m(), g.start), (32, 43, 0));
        assert_eq!(g.adj[0].iter().map(|e| e.0).collect::<Vec<_>>(), vec![1, 2, 4, 7, 9, 17], "ports follow the list");
        let g = graph::build("custom", &[], "0.1-1.0, 1.1-2.0 ,0.0-2.1").unwrap();
        assert_eq!(g.adj[0], vec![(2, 1), (1, 0)]);
        assert_eq!(graph::build("custom", &[], "  6 2\n0-1, 1-2 ;2-3\n3-4,4-5,5-0,0-1, ").unwrap().m(), 6);
        for bad in ["", "1 0 0-0", "201 0 0-1", "3 3 0-1,1-2", "3 0 0-1,1-3", "3 0 0-1,1-1", "3 0 0-1,1_2", "3 0", "5 0 0-1,1-2,3-4", "0.0-1.0,1-2", "0.0-1.0,0.0-2.0", "0.1-1.0"] {
            assert!(graph::build("custom", &[], bad).is_err(), "should refuse {:?}", bad);
        }
    }

    #[test]
    fn protocol_round_trip() {
        assert!(handle("cmd catalog").contains("\"random\""));
        let b = handle("cmd build\ngraph example\nsvg 0");
        assert!(b.contains("\"n\":8") && b.contains("\"treasure\":5") && !b.contains("\"svg\""), "{}", b);
        let s = handle("cmd step\ncount 3\nsvg 0");
        assert!(s.contains("\"moves\":3") && s.contains("\"cur\":2"), "{}", s);
        let s = handle("cmd phase\nsvg 0");
        assert!(s.contains("\"moves\":7") && s.contains("\"N\":8"), "{}", s);
        let s = handle("cmd run");
        assert!(s.contains("\"found\":true") && s.contains("\"moves\":13") && s.contains("<svg"), "{}", s);
        let s = handle("cmd place\ntreasure d\nsvg 0");
        assert!(s.contains("\"treasure\":4") && s.contains("\"moves\":0") && s.contains("\"d\":2"), "{}", s);
        let s = handle("cmd place\nstart d\nsvg 0");
        assert!(s.contains("\"found\":true") && s.contains("\"foundPhase\":1"), "{}", s);
        let s = handle("cmd ports\nportseed 7\nsvg 0");
        assert!(s.contains("\"portseed\":7") && s.contains("\"start\":4"), "{}", s);
        let s = handle("cmd sequence\nsequence n2\nseed 3\nsvg 0");
        assert!(s.contains("\"sequence\":\"n2\"") && s.contains("\"seed\":3"), "{}", s);
        assert!(handle("cmd build\ngraph nope").contains("unknown graph type"));
        assert!(handle("cmd build\ngraph path\nstart 99").contains("not in the graph"));
        assert!(handle("cmd build\ngraph custom\nedges 0-1,2-3").contains("not connected"));
        assert!(handle("cmd frob").contains("unknown cmd"));
        assert!(handle("cmd build\ngraph path\ngraph.zz 3").contains("no parameter"));
    }

    #[test]
    fn numbers_out_of_range_and_bad_lines() {
        handle("cmd build\ngraph example\nsvg 0");
        // seeds beyond 32 bits, or below their least value, are taken to the nearest end
        for (given, want) in [("99999999999", 4_294_967_295u64), ("99999999999999999999999", 4_294_967_295), ("-5", 1), ("0", 1), ("7", 7)] {
            let s = handle(&format!("cmd sequence\nseed {}\nsvg 0", given));
            assert!(s.contains(&format!("\"seed\":{},", want)), "seed {}: {}", given, s);
        }
        assert!(handle("cmd ports\nportseed 99999999999\nsvg 0").contains("\"portseed\":4294967295"));
        assert!(handle("cmd ports\nportseed -3\nsvg 0").contains("\"portseed\":0"));
        // graph parameters are clamped too, and the messages say what is wrong
        assert!(handle("cmd build\ngraph path\ngraph.n 99999999999999999999\nsvg 0").contains("\"n\":200,"));
        for (req, want) in [
            ("cmd sequence\nseed abc", "seed must be a whole number (got \"abc\")"),
            ("cmd sequence\nseed 1.5", "seed must be a whole number (got \"1.5\")"),
            ("cmd step\ncount -5", "count must be a whole number of moves, 0 or more (got \"-5\")"),
            ("cmd build\ngraph tree\ngraph.n abc", "graph.n must be a whole number (got \"abc\")"),
            ("cmd state\nfrob 3", "unknown line \"frob 3\""),
            ("cmd place\nstart", "start: no vertex given"),
        ] {
            let s = handle(req);
            assert!(s.contains(&js(want)), "{}: {}", req, s);
        }
    }

    #[test]
    fn edge_lists_with_spaces_and_port_messages() {
        for (text, n, m) in [("0 - 1, 1 -2,2- 3", 4, 3), ("0 . 0 - 1 . 0 , 1.1 - 2.0", 3, 2), ("4 0  0 - 1  1 - 2  2 - 3", 4, 3)] {
            let g = graph::build("custom", &[], text).unwrap_or_else(|e| panic!("{}: {}", text, e));
            assert_eq!((g.n, g.m()), (n, m), "{}", text);
        }
        for (text, want) in [
            ("0.1-1.0", "vertex 0 has no port 0: its 1 edge must use the port 0"),
            ("0.0-1.0,0.2-2.0", "vertex 0 has no port 1: its 2 edges must use the ports 0 … 1"),
            ("0 1-2", "bad edge"),
            // numbers far out of range are refused before any arithmetic on them (they used to wrap or run out of memory)
            ("0.4294967295-1.0", "edge 0.4294967295-1.0: port 4294967295 is too large"),
            ("0.1000000-1.0", "port 1000000 is too large"),
            ("0-4294967295", "edge 0-4294967295: vertex 4294967295 is beyond the 200 vertices allowed (0 … 199)"),
            ("0-200", "vertex 200 is beyond the 200 vertices allowed"),
            ("0-18446744073709551616", "bad edge"),
        ] {
            let e = graph::build("custom", &[], text).err().unwrap_or_default();
            assert!(e.contains(want), "{}: {}", text, e);
        }
        assert!(graph::build("custom", &[], "0-199").err().unwrap_or_default().contains("not connected"));
        // a long run of spaces costs linear time
        let t0 = std::time::Instant::now();
        let g = graph::build("custom", &[], &format!("0 -{}1,1-2", " ".repeat(300_000))).unwrap();
        assert_eq!((g.n, g.m()), (3, 2));
        assert!(t0.elapsed().as_secs_f64() < 2.0, "300 000 spaces took {:?}", t0.elapsed());
    }

    #[test]
    fn the_example_keeps_its_treasure_unless_it_is_the_start() {
        let t = |req: &str| {
            let s = handle(&format!("cmd build\ngraph example\n{}\nsvg 0", req));
            s.split("\"treasure\":").nth(1).and_then(|x| x.split(',').next()).unwrap_or("?").to_string()
        };
        assert_eq!(t(""), "5", "the example's t");
        assert_eq!(t("start a"), "5", "another start keeps t");
        assert_eq!(t("start t"), "2", "from t the treasure is a farthest vertex: b, at distance 4 (t d a c b)");
        assert_eq!(t("start a\ntreasure f"), "7", "a treasure given wins");
    }

    /// An answer without the end of the timeline, to compare a jump with a fresh run.
    fn without_reached(a: &str) -> String {
        let i = a.find(",\"reached\":").unwrap_or_else(|| panic!("no reached: {}", a));
        let j = a[i + 11..].find(|c: char| !c.is_ascii_digit()).map_or(a.len(), |k| i + 11 + k);
        format!("{}{}", &a[..i], &a[j..])
    }

    /// The moves of an answer's state.
    fn moves_of(a: &str) -> u64 {
        let i = a.find("\"moves\":").unwrap_or_else(|| panic!("no moves: {}", a)) + 8;
        a[i..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap()
    }

    #[test]
    fn back_and_goto_replay_the_moves_of_the_run() {
        for build in [
            "cmd build\ngraph tree\ngraph.n 40\nsequence n2\nseed 12\nsvg 0",
            // a treasure that appears late and then moves: its moves come back too
            "cmd build\ngraph tree\ngraph.n 40\nsequence n2\nseed 12\ntreasure_delay 30\ntreasure_move 7:random\nsvg 0",
        ] {
            handle(build);
            let end = handle("cmd run\nmax 2000\nsvg 0");
            let total = moves_of(&end);
            assert!(total > 200 && end.contains(&format!("\"reached\":{}", total)), "{}", end);
            let ks = [0, 1, 63, 64, 65, 200, total - 1, total, 150, 7];
            // the answers of fresh runs
            let want: Vec<String> = ks.iter().map(|k| {
                handle(build);
                handle(&format!("cmd step\ncount {}\nsvg 0", k))
            }).collect();
            handle(build);
            assert_eq!(handle("cmd run\nmax 2000\nsvg 0"), end);
            for (k, want) in ks.iter().zip(&want) {
                let got = handle(&format!("cmd goto\nto {}\nsvg 0", k));
                assert_eq!(without_reached(&got), without_reached(want), "{}: move {}", build, k);
                assert!(got.contains(&format!("\"reached\":{}", total)), "{}", got);
            }
            assert_eq!(moves_of(&handle("cmd back\ncount 3\nsvg 0")), 4);
            assert_eq!(handle(&format!("cmd step\ncount {}\nsvg 0", total - 4)), end);
            assert_eq!(handle("cmd goto\nto 999999\nsvg 0"), end);
            assert!(handle("cmd goto\nsvg 0").contains("give the move"));
            assert!(handle("cmd goto\nto -1\nsvg 0").contains("to must be a whole number of moves"));
            // a new start, treasure, sequence or port numbering, or a reset, starts a new timeline
            handle("cmd goto\nto 10\nsvg 0");
            for req in ["cmd place\ntreasure 3", "cmd sequence\nseed 5", "cmd ports\nportseed 9", "cmd reset"] {
                handle("cmd step\ncount 10\nsvg 0");
                let a = handle(&format!("{}\nsvg 0", req));
                assert!(a.contains("\"moves\":0,") && a.contains("\"reached\":0"), "{}: {}", req, a);
            }
        }
    }

    #[test]
    fn drawn_vertices_keep_apart() {
        let mut lists: Vec<String> = Vec::new();
        // a clique with a tail: the stress layout puts the clique's vertices close together
        let mut es: Vec<String> = (0..12).flat_map(|i| (i + 1..12).map(move |j| format!("{}-{}", i, j))).collect();
        es.extend((12..30).map(|v| format!("{}-{}", v - 1, v)));
        lists.push(es.join(","));
        let mut graphs: Vec<Graph> = lists.iter().map(|l| graph::build("custom", &[], l).unwrap()).collect();
        for n in [6i64, 16, 40, 200] {
            for seed in 1..=6i64 {
                graphs.push(graph::build("random", &[("n".into(), n), ("seed".into(), seed)], "").unwrap());
            }
        }
        for g in &graphs {
            for i in 0..g.n {
                for j in i + 1..g.n {
                    let d = ((g.pos[i].0 - g.pos[j].0).powi(2) + (g.pos[i].1 - g.pos[j].1).powi(2)).sqrt();
                    assert!(d >= graph::MIN_GAP - 1.0, "n {}: vertices {} and {} are {:.1} apart", g.n, i, j, d);
                }
            }
        }
    }

    #[test]
    fn the_marks_keep_clear_of_the_edges_and_of_each_other() {
        // every family, the start and the treasure on one vertex or two, at vertices of degree up to 4
        let mut cases = 0;
        for kind in ["example", "path", "cycle", "grid", "tree", "random"] {
            let g = graph::build(kind, &[], "").unwrap();
            for v in 0..g.n {
                if g.degree(v) > 4 {
                    continue;
                }
                for t in [v, g.farthest(v)] {
                    let run = Run::new(g.clone(), v, t, SeqKind::N3, 1);
                    let [a_s, a_star, a_v] = render::mark_dirs(&run);
                    let room = |a: f64, at: usize| render::edge_dirs(&run, at).iter().map(|&b| render::apart(a, b)).fold(std::f64::consts::PI, f64::min);
                    let deg = 30f64.to_radians();
                    assert!(room(a_s, v) >= deg && room(a_star, t) >= deg && room(a_v, t) >= deg, "{} s {} t {}: a mark is on an edge", kind, v, t);
                    assert!(render::apart(a_star, a_v) >= deg, "{} s {} t {}: the star is on v*", kind, v, t);
                    if v == t {
                        assert!(render::apart(a_s, a_star) >= deg && render::apart(a_s, a_v) >= deg, "{} s = t = {}: s is on a mark of the treasure", kind, v);
                    }
                    cases += 1;
                }
            }
        }
        assert!(cases > 100, "{} cases", cases);
    }
}
