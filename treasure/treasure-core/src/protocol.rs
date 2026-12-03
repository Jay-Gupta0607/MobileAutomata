//! The engine's text interface: a request in a small line protocol, an answer in JSON
//! (with the SVG picture unless `svg 0`).  The web page (through `treasure-wasm`) and the
//! command line (`treasure-cli`) both talk to the engine this way, so they give the same
//! answer to the same request.  The run lives in an [`Engine`] between requests.

use crate::draw;
use crate::graph::{self, Graph};
use crate::hunt::{self, Move, Run, SeqKind};
use crate::timeline::Timeline;
use std::fmt::Write;

/// The live run, the graph with its family's ports (for re-shuffling), the drawing
/// positions (laid out once, kept when the ports are shuffled), and the run's history.
pub struct Session {
    pub kind: String,
    pub base: Graph,
    pub portseed: u32,
    pub run: Run,
    pub pos: Vec<(f64, f64)>,
    pub tl: Timeline<Run>,
}

impl Session {
    /// A new run (from the start), with a new timeline.
    pub fn restart(&mut self, run: Run) {
        self.tl = Timeline::new(&run);
        self.run = run;
    }

    /// One move; None when the run is over.
    pub fn advance(&mut self) -> Option<Move> {
        let m = self.run.step()?;
        if self.run.moves > self.tl.reached {
            self.tl.reach(self.run.moves, &self.run);
        }
        Some(m)
    }

    /// Puts the run at move `to` of its timeline (at most the furthest it has reached).  The run is
    /// deterministic (a change of anything restarts it), so the moves replayed are the ones it made.
    pub fn goto(&mut self, to: u64) {
        let to = to.min(self.tl.reached);
        let (at, mark) = self.tl.before(to);
        if !(at <= self.run.moves && self.run.moves <= to) {
            self.run = mark.clone();
        }
        while self.run.moves < to && self.run.step().is_some() {}
    }
}

/// The engine between requests: no run until `cmd build`.
#[derive(Default)]
pub struct Engine {
    session: Option<Session>,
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
pub fn vertex(g: &Graph, s: &str, what: &str) -> Result<usize, String> {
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
/// A JSON string literal.
pub fn js(s: &str) -> String {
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

/// The graph families and the sequences, with their parameters and ranges.
pub fn catalog() -> String {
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
    let pos: Vec<String> = s.pos.iter().map(|(x, y)| format!("[{:.1},{:.1}]", x, y)).collect();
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

fn snapshot(s: &Session, full: bool, svg: bool) -> String {
    let mut o = String::from("{\"status\":\"ok\"");
    if full {
        let _ = write!(o, ",\"graph\":{}", graph_json(s));
    }
    let _ = write!(o, ",\"state\":{},\"last\":{}", state_json(&s.run, s.tl.reached), last_json(&s.run));
    if svg {
        let _ = write!(o, ",\"svg\":{}", js(&draw::svg(&s.run, &s.pos)));
    }
    o.push('}');
    o
}

// ------------------------------------------------------------------ commands
impl Engine {
    pub const fn new() -> Engine {
        Engine { session: None }
    }

    /// The current run, after a `cmd build` that worked.
    pub fn session(&self) -> Option<&Session> {
        self.session.as_ref()
    }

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
    ///   sequence <key>                   example | n3 | n2 (default example)
    ///   seed <int>                       of the random sequences (default 1)
    ///   portseed <int>                   0 keeps the family's ports, otherwise they are shuffled (seeded)
    /// cmd place                        start and/or treasure; the run restarts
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
    pub fn handle(&mut self, input: &str) -> String {
        let r = parse(input);
        if let Some(b) = r.bad.first() {
            return err(b);
        }
        match r.cmd.as_str() {
            "catalog" => return catalog(),
            "build" => {
                return match session_from(&r) {
                    Ok(s) => {
                        let out = snapshot(&s, true, r.svg);
                        self.session = Some(s);
                        out
                    }
                    Err(e) => err(&e),
                }
            }
            "" => return err("cmd: missing"),
            _ => {}
        }
        let Some(s) = self.session.as_mut() else { return err("no run yet: send cmd build first") };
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
                let mut treasure = s.run.treasure;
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
                s.restart(Run::new(graph, start, treasure, kind, seed));
                snapshot(s, r.portseed.is_some(), r.svg)
            }
            other => err(&format!("unknown cmd {}", other)),
        }
    }
}

/// A new run from the lines of a `cmd build` request (the `cmd` line may be left out), as the
/// engine would start it: the command line's way to the typed run.
pub fn start(input: &str) -> Result<Session, String> {
    let r = parse(input);
    match r.bad.first() {
        Some(b) => Err(b.clone()),
        None => session_from(&r),
    }
}

fn session_from(r: &Request) -> Result<Session, String> {
    let kind = r.graph.as_deref().unwrap_or("example");
    let base = graph::build(kind, &r.gparams, &r.edges)?;
    let pos = draw::layout(&base);
    let portseed = r.portseed.unwrap_or(0);
    let g = graph::shuffle_ports(&base, portseed);
    let start = match &r.start {
        Some(v) => vertex(&g, v, "start")?,
        None => g.start,
    };
    let treasure = match &r.treasure {
        Some(v) => vertex(&g, v, "treasure")?,
        // the example keeps its treasure t unless the start is t
        None => match g.treasure {
            Some(t) if t != start => t,
            _ => g.farthest(start),
        },
    };
    let seq = parse_seq(r.sequence.as_deref().unwrap_or("example"))?;
    let run = Run::new(g, start, treasure, seq, r.seed.unwrap_or(1));
    let tl = Timeline::new(&run);
    Ok(Session { kind: kind.to_string(), base, portseed, run, pos, tl })
}
