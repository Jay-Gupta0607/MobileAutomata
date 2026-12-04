//! DMA graph exploration in the browser.
//!
//! A *deterministic memoryless automaton* (DMA) walks a port-labelled graph.
//! At each vertex it reads `(p, d, b)` — the port it entered by, the degree
//! and whether the vertex holds a pebble — and answers `(p', a)`: the port to
//! leave by and an action on the vertex (abstain, drop or pick a pebble).
//! The pebbles it carries are counted but Φ cannot see the count.
//!
//! Everything is computed here: the graph families, the strategy presets,
//! the step function, the termination conditions, the layout and the SVG
//! picture.  The crate has no dependencies and exports the same four C-ABI
//! functions as the colour-exploration engine (`alloc`, `dealloc`, `run`,
//! `free_result`): `run` takes a UTF-8 request in a small line protocol (see
//! [`handle`]) and returns length-prefixed UTF-8 JSON.  The run is kept in
//! the module between calls (one per WebAssembly instance), with its timeline
//! (`timeline.rs`), so that `cmd back` and `cmd goto` can return to any step it
//! has reached.

pub mod graph;
pub mod phi;
pub mod render;
pub mod sim;
mod temporal;
mod timeline;

use phi::{Act, Op};
use sim::{Sim, StepResult, Termination};
use temporal::Dynamics;
use timeline::Timeline;
use std::cell::RefCell;
use std::fmt::Write;

/// The live run: the simulator, its drawing positions, and its history.
pub struct Session {
    pub sim: Sim,
    pub pos: Vec<(f64, f64)>,
    tl: Timeline<Sim>,
}

impl Session {
    pub fn new(sim: Sim, pos: Vec<(f64, f64)>) -> Session {
        let tl = Timeline::new(&sim);
        Session { sim, pos, tl }
    }

    /// Steps forward `n` times (or until the run halts).  Where the run has been before, the step
    /// is the one it made then, with the rules that changed on the way.
    pub fn forward(&mut self, n: u64) {
        for _ in 0..n {
            if self.sim.terminated {
                break;
            }
            self.sim.step();
            let at = self.sim.steps;
            if at > self.tl.reached {
                self.tl.reach(at, &self.sim);
            } else if let Some(m) = self.tl.changed_at(at) {
                self.sim = m.clone();
            }
        }
    }

    /// Puts the run at step `to` of its timeline (at most the furthest step it has reached).
    pub fn goto(&mut self, to: u64) {
        let to = to.min(self.tl.reached);
        let (at, mark) = self.tl.before(to);
        // from where the run stands when no change of the rules lies between, else from the copy
        if !(at <= self.sim.steps && self.sim.steps <= to) {
            self.sim = mark.clone();
        }
        while self.sim.steps < to && !self.sim.terminated {
            self.sim.step();
        }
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
    start: Option<i64>,
    agents: Option<usize>,
    starts: Option<String>,
    dynamics: Option<String>,
    temporal: Vec<String>,
    strategy: Option<String>,
    sparams: Vec<(String, i64)>,
    budget: Option<String>,
    termination: Option<String>,
    count: Option<u64>,
    to: Option<u64>,
    svg: bool,
    sets: Vec<String>,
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
        let num = |v: &str| v.parse::<i64>().ok();
        match key {
            "cmd" => r.cmd = val.to_string(),
            "graph" => r.graph = Some(val.to_string()),
            "edges" => r.edges = val.to_string(),
            "start" => match num(val) {
                Some(v) => r.start = Some(v),
                None => r.bad.push(line.to_string()),
            },
            "agents" => match val.parse() {
                Ok(k @ 1..=400) => r.agents = Some(k),
                _ => r.bad.push("agents must be between 1 and 400".into()),
            },
            "starts" => r.starts = Some(val.to_string()),
            "dynamics" => r.dynamics = Some(val.to_string()),
            "temporal" => r.temporal.push(val.to_string()),
            "strategy" => r.strategy = Some(val.to_string()),
            "budget" => r.budget = Some(val.to_string()),
            "termination" => r.termination = Some(val.to_string()),
            "count" | "max" => match val.parse::<u64>() {
                Ok(v) => r.count = Some(v),
                Err(_) => r.bad.push(line.to_string()),
            },
            "to" => match val.parse::<u64>() {
                Ok(v) => r.to = Some(v),
                Err(_) => r.bad.push(line.to_string()),
            },
            "svg" => r.svg = val != "0" && val != "false",
            "set" => r.sets.push(val.to_string()),
            _ => {
                if let Some(k) = key.strip_prefix("graph.") {
                    match num(val) {
                        Some(v) => r.gparams.push((k.to_string(), v)),
                        None => r.bad.push(line.to_string()),
                    }
                } else if let Some(k) = key.strip_prefix("strategy.") {
                    match num(val) {
                        Some(v) => r.sparams.push((k.to_string(), v)),
                        None => r.bad.push(line.to_string()),
                    }
                } else {
                    r.bad.push(line.to_string());
                }
            }
        }
    }
    r
}

fn parse_budget(s: &str) -> Result<Option<u64>, String> {
    match s {
        "inf" | "infinite" | "∞" | "Infinity" => Ok(None),
        _ => s.parse::<i64>().map(|v| Some(v.max(0) as u64)).map_err(|_| format!("budget: {} is not a number or inf", s)),
    }
}

fn parse_termination(s: &str) -> Result<Termination, String> {
    Termination::parse(s).ok_or_else(|| format!("unknown termination {} (never, all-pebbled, return-to-start, exhausted)", s))
}

/// `start <action> <port>` or `<d> <p> <e|f> <action> <port>`.
fn apply_set(phi: &mut phi::Phi, g: &graph::Graph, line: &str) -> Result<(), String> {
    let t: Vec<&str> = line.split_whitespace().collect();
    let bad = || format!("set: expected `start <action> <port>` or `<d> <p> <e|f> <action> <port>`, got `{}`", line);
    let op = |a: &str, p: &str| -> Result<Op, String> {
        Ok(Op { act: Act::parse(a).ok_or_else(bad)?, port: p.parse().map_err(|_| bad())? })
    };
    match t.as_slice() {
        ["start", a, p] => phi.start = op(a, p)?,
        [d, p, b, a, port] => {
            let d: usize = d.parse().map_err(|_| bad())?;
            let p: usize = p.parse().map_err(|_| bad())?;
            let full = match *b {
                "f" => true,
                "e" => false,
                _ => return Err(bad()),
            };
            if (d == 0 || p >= d) && !g.incoming_labels().any(|label| label == (d, p)) {
                return Err(format!("set: port {} is not below degree {}", p, d));
            }
            phi.trans.insert((d, p, full), op(a, port)?);
        }
        _ => return Err(bad()),
    }
    Ok(())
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

fn params_json(ps: &[graph::Param]) -> String {
    let items: Vec<String> = ps
        .iter()
        .map(|p| format!("{{\"key\":{},\"label\":{},\"default\":{},\"min\":{},\"max\":{}}}", js(p.key), js(p.label), p.default, opt(p.min), opt(p.max)))
        .collect();
    format!("[{}]", items.join(","))
}

fn catalog() -> String {
    let graphs: Vec<String> = graph::GRAPH_TYPES.iter().map(|t| format!("{{\"key\":{},\"label\":{},\"params\":{}}}", js(t.key), js(t.label), params_json(t.params))).collect();
    let strategies: Vec<String> = phi::STRATEGIES.iter().map(|s| format!("{{\"key\":{},\"label\":{},\"params\":{}}}", js(s.key), js(s.label), params_json(s.params))).collect();
    let terms: Vec<String> = Termination::ALL.iter().map(|t| format!("{{\"key\":{},\"label\":{}}}", js(t.name()), js(t.label()))).collect();
    format!(
        "{{\"status\":\"ok\",\"system\":\"dma\",\"version\":{},\"graphs\":[{}],\"strategies\":[{}],\"terminations\":[{}],\"actions\":[\"abstain\",\"drop\",\"pick\"]}}",
        js(env!("CARGO_PKG_VERSION")),
        graphs.join(","),
        strategies.join(","),
        terms.join(",")
    )
}

fn graph_json(s: &Session) -> String {
    let g = &s.sim.graph;
    let edges: Vec<String> = g.edges.iter().map(|e| format!("[{},{},{},{}]", e.u, e.v, e.port_u, e.port_v)).collect();
    let pos: Vec<String> = s.pos.iter().map(|(x, y)| format!("[{:.1},{:.1}]", x, y)).collect();
    let deg: Vec<String> = g.degrees().iter().map(|d| d.to_string()).collect();
    let mut warn: Vec<String> = g.port_warnings().iter().map(|w| js(w)).collect();
    let directed: Vec<_> = g.edges.iter().enumerate().filter(|(_, edge)| edge.directed).map(|(i, _)| i.to_string()).collect();
    if !directed.is_empty() {
        warn.push(js("Standard strategy presets assume undirected graphs with dense port labels"));
    }
    let orientation = if directed.is_empty() { String::new() } else { format!(",\"directedEdges\":[{}]", directed.join(",")) };
    format!(
        "{{\"n\":{},\"root\":{},\"degrees\":[{}],\"edges\":[{}],\"positions\":[{}],\"warnings\":[{}]{}}}",
        g.n,
        g.root,
        deg.join(","),
        edges.join(","),
        pos.join(","),
        warn.join(","),
        orientation
    )
}

fn op_json(op: &Op) -> String {
    format!("{{\"action\":\"{}\",\"port\":{}}}", op.act.name(), op.port)
}

fn phi_json(p: &phi::Phi) -> String {
    let rows: Vec<String> = p
        .trans
        .iter()
        .map(|(&(d, port, full), op)| format!("{{\"d\":{},\"p\":{},\"b\":\"{}\",\"action\":\"{}\",\"port\":{}}}", d, port, if full { 'f' } else { 'e' }, op.act.name(), op.port))
        .collect();
    format!("{{\"start\":{},\"rows\":[{}]}}", op_json(&p.start), rows.join(","))
}

fn state_json(s: &Sim, reached: u64) -> String {
    let peb: Vec<String> = (0..s.graph.n).filter(|&v| s.pebbles[v]).map(|v| v.to_string()).collect();
    let mut modes = String::new();
    if s.dynamics.name() != "static" {
        let _ = write!(modes, ",\"dynamics\":\"{}\"", s.dynamics.name());
    }
    if s.agents.len() > 1 {
        let states: Vec<_> = s.agents.iter().map(|a| format!(
            "{{\"cur\":{},\"start\":{},\"entry\":{},\"carried\":{},\"halt\":{}}}",
            a.cur, a.start, opt(a.entry), opt(a.carried), a.halt.map_or("null".to_string(), js)
        )).collect();
        let _ = write!(modes, ",\"activeAgent\":{},\"agents\":[{}]", s.last_agent, states.join(","));
    }
    format!(
        "{{\"n\":{},\"cur\":{},\"start\":{},\"entry\":{},\"carried\":{},\"budget\":{},\"placed\":{},\"pebbles\":[{}],\"visited\":{},\"steps\":{},\"moves\":{},\"terminated\":{},\"halt\":{},\"termination\":\"{}\",\"reached\":{}{}}}",
        s.graph.n,
        s.cur,
        s.start,
        opt(s.entry),
        opt(s.carried),
        opt(s.budget),
        s.placed(),
        peb.join(","),
        s.visited.iter().filter(|&&b| b).count(),
        s.steps,
        s.moves,
        s.terminated,
        s.halt.map_or("null".to_string(), js),
        s.termination.name(),
        reached,
        modes
    )
}

fn last_json(r: &Option<StepResult>) -> String {
    match r {
        None => "null".to_string(),
        Some(r) => format!(
            "{{\"input\":{},\"status\":{},\"action\":{},\"exit\":{},\"terminated\":{},\"halt\":{}}}",
            r.input.as_deref().map_or("null".to_string(), js),
            js(r.status),
            js(&r.action),
            opt(r.exit_port),
            r.terminated,
            r.halt.map_or("null".to_string(), js)
        ),
    }
}

fn snapshot(s: &Session, full: bool, svg: bool) -> String {
    snapshot_phi(s, full, full, svg)
}

/// With the graph when `graph`, with Φ when `phi` (as after going back past a change of Φ).
fn snapshot_phi(s: &Session, graph: bool, phi: bool, svg: bool) -> String {
    let mut o = String::from("{\"status\":\"ok\"");
    if graph {
        let _ = write!(o, ",\"graph\":{}", graph_json(s));
    }
    if phi {
        let _ = write!(o, ",\"phi\":{}", phi_json(&s.sim.phi));
    }
    let _ = write!(o, ",\"state\":{},\"last\":{}", state_json(&s.sim, s.tl.reached), last_json(&s.sim.last));
    if svg {
        let _ = write!(o, ",\"svg\":{}", js(&render::svg(&s.sim, &s.pos)));
    }
    o.push('}');
    o
}

// ------------------------------------------------------------------ commands
/// Runs one request.  The protocol is one `key value` per line:
///
/// ```text
/// cmd catalog                      the graph families, strategies and terminations with their parameters
/// cmd build                        a new run:
///   graph <type>                     path | cycle | tree | classD | classCI | ladder | triangle | custom
///   graph.<param> <int>              e.g. graph.n 12, graph.seed 7 (clamped to the catalog range)
///   edges u-v,u-v,...                custom; explicit ports: u.pu-v.pv or directed u.pu->v.pv
///   temporal u-v:period:phase        available when activation index % period == phase
///   dynamics 1-interval             alternate a connected subgraph with the full graph
///   agents <k>                       1..400, activated in ascending-ID round robin (default 1)
///   starts v0,v1,...                 one start per agent (default: all at the root)
///   start <vertex>                   the root (default: the family's)
///   strategy <key>                   basic | basicPebble | priority | priorityPebble (default basicPebble)
///   strategy.<param> <int>           delta, p, q for the priority walks
///   budget <int>|inf                 pebbles carried at the start (default 1)
///   termination <key>                never | all-pebbled | return-to-start | exhausted (default all-pebbled)
/// cmd strategy                     replace Φ by a preset (strategy, strategy.*); the run is not reset
/// cmd phi                          change entries of Φ: `set start <action> <port>`, `set <d> <p> <e|f> <action> <port>`
/// cmd config                       termination (now), budget (from the next reset)
/// cmd reset                        back to the start, a new timeline (budget, termination may be given)
/// cmd step                         count <n> steps (default 1); termination may be given
/// cmd run                          step until the run halts, at most max <n> steps (default 100000)
/// cmd back                         count <n> steps back (default 1)
/// cmd goto                         to <step>: any step from 0 to the furthest reached (state.reached)
/// cmd state                        everything: graph, Φ, state, last step, picture
/// svg 0                            leave the SVG picture out of the answer
/// ```
///
/// The run keeps its timeline: going back and stepping forward again replays the steps it made,
/// even across a change of Φ or of the termination (going back before the change brings back
/// the rules of then, and the answer carries Φ).  A change made after going back forgets the
/// steps beyond it.
pub fn handle(input: &str) -> String {
    let r = parse(input);
    if let Some(b) = r.bad.first() {
        return err(&format!("bad line: {}", b));
    }
    match r.cmd.as_str() {
        "catalog" => return catalog(),
        "build" => return build(&r),
        "" => return err("cmd: missing"),
        _ => {}
    }
    if r.agents.is_some() || r.starts.is_some() || r.dynamics.is_some() || !r.temporal.is_empty() {
        return err("agents, starts, dynamics and temporal are build options");
    }
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(s) = guard.as_mut() else { return err("no run yet: send cmd build first") };
        // a change of the rules (or of Φ, below) starts a new stretch of the timeline where the run stands
        let mut changed = false;
        if let Some(t) = &r.termination {
            match parse_termination(t) {
                Ok(t) if t != s.sim.termination => {
                    s.sim.termination = t;
                    changed = true;
                }
                Ok(_) => {}
                Err(e) => return err(&e),
            }
        }
        if let Some(b) = &r.budget {
            match parse_budget(b) {
                Ok(b) if b != s.sim.budget => {
                    s.sim.budget = b;
                    changed = true;
                }
                Ok(_) => {}
                Err(e) => return err(&e),
            }
        }
        if changed && r.cmd != "reset" {
            s.tl.change(s.sim.steps, &s.sim);
        }
        match r.cmd.as_str() {
            "state" => snapshot(s, true, r.svg),
            "config" => snapshot(s, false, r.svg),
            "reset" => {
                s.sim.reset();
                s.tl = Timeline::new(&s.sim);
                snapshot(s, false, r.svg)
            }
            "step" | "run" | "back" | "goto" => {
                // Φ goes with the answer when moving along the timeline brought other rules back
                let before = s.sim.phi.clone();
                match r.cmd.as_str() {
                    "back" => s.goto(s.sim.steps.saturating_sub(r.count.unwrap_or(1))),
                    "goto" => match r.to {
                        Some(to) => s.goto(to),
                        None => return err("goto: give the step, e.g. to 12"),
                    },
                    _ => s.forward(r.count.unwrap_or(if r.cmd == "step" { 1 } else { 100_000 }).min(10_000_000)),
                }
                let phi = before != s.sim.phi;
                snapshot_phi(s, false, phi, r.svg)
            }
            "strategy" => {
                let key = r.strategy.as_deref().unwrap_or("basicPebble");
                match build_phi(key, &s.sim.graph, &r.sparams) {
                    Ok(p) => {
                        s.sim.phi = p;
                        s.tl.change(s.sim.steps, &s.sim);
                        snapshot(s, true, r.svg)
                    }
                    Err(e) => err(&e),
                }
            }
            "phi" => {
                let mut p = s.sim.phi.clone();
                for line in &r.sets {
                    if let Err(e) = apply_set(&mut p, &s.sim.graph, line) {
                        return err(&e);
                    }
                }
                s.sim.phi = p;
                s.tl.change(s.sim.steps, &s.sim);
                snapshot(s, true, r.svg)
            }
            other => err(&format!("unknown cmd {}", other)),
        }
    })
}

fn build_phi(key: &str, graph: &graph::Graph, params: &[(String, i64)]) -> Result<phi::Phi, String> {
    let mut phi = phi::build(key, &graph.degrees(), params)?;
    for (d, port) in graph.incoming_labels().filter(|&(d, p)| d > 0 && p >= d) {
        for full in [false, true] {
            let op = phi.trans[&(d, port % d, full)];
            phi.trans.insert((d, port, full), op);
        }
    }
    Ok(phi)
}

fn build(r: &Request) -> String {
    let kind = r.graph.as_deref().unwrap_or("tree");
    let mut g = match graph::build(kind, &r.gparams, &r.edges) {
        Ok(g) => g,
        Err(e) => return err(&e),
    };
    if g.n == 0 {
        return err("empty graph");
    }
    if let Some(st) = r.start {
        if st < 0 || st as usize >= g.n {
            return err(&format!("start: vertex {} is not in the graph (0..{})", st, g.n - 1));
        }
        g.root = st as usize;
    }
    let starts = match &r.starts {
        Some(list) => {
            let parsed: Result<Vec<usize>, _> = list.split(',').map(|v| v.trim().parse()).collect();
            let k = r.agents.unwrap_or_else(|| list.split(',').count());
            if k > 400 {
                return err("starts: expected at most 400 agents");
            }
            match parsed {
                Ok(starts) if starts.len() == k && starts.iter().all(|&v| v < g.n) => starts,
                _ => return err(&format!("starts: expected {k} vertices in 0..{}", g.n - 1)),
            }
        }
        None => vec![g.root; r.agents.unwrap_or(1)],
    };
    let dynamics = match Dynamics::parse(&g, r.dynamics.as_deref(), &r.temporal) {
        Ok(dynamics) => dynamics,
        Err(e) => return err(&e),
    };
    let budget = match parse_budget(r.budget.as_deref().unwrap_or("1")) {
        Ok(b) => b,
        Err(e) => return err(&e),
    };
    let termination = match parse_termination(r.termination.as_deref().unwrap_or("all-pebbled")) {
        Ok(t) => t,
        Err(e) => return err(&e),
    };
    let mut p = match build_phi(r.strategy.as_deref().unwrap_or("basicPebble"), &g, &r.sparams) {
        Ok(p) => p,
        Err(e) => return err(&e),
    };
    for line in &r.sets {
        if let Err(e) = apply_set(&mut p, &g, line) {
            return err(&e);
        }
    }
    let pos = render::layout(&g);
    let session = Session::new(Sim::with_modes(g, p, budget, termination, &starts, dynamics), pos);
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

    #[test]
    fn protocol_round_trip() {
        assert!(handle("cmd catalog").contains("\"triangle\""));
        assert!(handle("cmd step").contains("no run yet") || handle("cmd state").contains("\"ok\""));
        let b = handle("cmd build\ngraph cycle\ngraph.n 5\nstrategy basic\nbudget 0\ntermination never\nsvg 0");
        assert!(b.contains("\"n\":5") && !b.contains("\"svg\""), "{}", b);
        let s = handle("cmd step\ncount 3\nsvg 0");
        assert!(s.contains("\"cur\":3"), "{}", s);
        let s = handle("cmd phi\nset 2 0 e abstain 0\nsvg 0");
        assert!(s.contains("{\"d\":2,\"p\":0,\"b\":\"e\",\"action\":\"abstain\",\"port\":0}"), "{}", s);
        assert!(handle("cmd phi\nset 2 5 e abstain 0").contains("error"));
        let s = handle("cmd reset\nbudget inf");
        assert!(s.contains("\"carried\":null") && s.contains("<svg"), "{}", s);
        let s = handle("cmd run\nmax 50\ntermination all-pebbled\nsvg 0");
        assert!(s.contains("\"steps\":50"), "{}", s);
        assert!(handle("cmd build\ngraph nope").contains("unknown graph type"));
        assert!(handle("cmd build\ngraph path\nstart 99").contains("not in the graph"));
        assert!(handle("cmd frob").contains("unknown cmd"));
    }

    #[test]
    fn every_family_runs_to_a_halt_or_the_cap() {
        for t in graph::GRAPH_TYPES {
            let out = handle(&format!("cmd build\ngraph {}\nedges 0-1,1-2,2-0,2-3\nbudget inf\nsvg 0", t.key));
            assert!(out.contains("\"ok\""), "{}: {}", t.key, out);
            let out = handle("cmd run\nmax 20000");
            assert!(out.contains("\"ok\"") && out.contains("<svg"), "{}", t.key);
        }
    }

    /// An answer without the end of the timeline, to compare a jump with a fresh run.
    fn without_reached(a: &str) -> String {
        let i = a.find(",\"reached\":").unwrap_or_else(|| panic!("no reached: {}", a));
        let j = a[i + 11..].find(|c: char| !c.is_ascii_digit()).map_or(a.len(), |k| i + 11 + k);
        format!("{}{}", &a[..i], &a[j..])
    }

    /// From the state on (Φ, when an answer carries it, comes before).
    fn state_part(a: &str) -> &str {
        &a[a.find("\"state\":").unwrap_or_else(|| panic!("no state: {}", a))..]
    }

    #[test]
    fn back_and_goto_replay_the_steps_of_the_run() {
        let builds = [
            "cmd build\ngraph tree\ngraph.n 15\nstrategy basicPebble\nbudget inf\ntermination never\nsvg 0",
            // two agents on a temporal ring: the scheduler and the rounds come back too
            "cmd build\ngraph cycle\ngraph.n 10\nagents 2\nstarts 0,5\ndynamics 1-interval\nstrategy basicPebble\nbudget 5\ntermination never\nsvg 0",
        ];
        for build in builds {
            let ks = [0u64, 1, 63, 64, 65, 200, 299, 300, 150, 7];
            // the answers of fresh runs
            let want: Vec<String> = ks.iter().map(|k| {
                handle(build);
                handle(&format!("cmd step\ncount {}\nsvg 0", k))
            }).collect();
            handle(build);
            let end = handle("cmd step\ncount 300\nsvg 0");
            assert!(end.contains("\"steps\":300,") && end.contains("\"reached\":300"), "{}", end);
            for (k, want) in ks.iter().zip(&want) {
                let got = handle(&format!("cmd goto\nto {}\nsvg 0", k));
                assert_eq!(without_reached(&got), without_reached(want), "{}: step {}", build, k);
                assert!(got.contains("\"reached\":300"), "{}", got);
            }
            let back = handle("cmd back\ncount 3\nsvg 0");
            assert!(back.contains("\"steps\":4,") && !back.contains("\"phi\""), "{}", back);
            assert_eq!(handle("cmd step\ncount 296\nsvg 0"), end);
            assert_eq!(handle("cmd goto\nto 9999\nsvg 0"), end);
            assert!(handle("cmd goto\nsvg 0").contains("give the step"));
            // a reset starts a new timeline
            assert!(handle("cmd reset\nsvg 0").contains("\"reached\":0"));
        }
    }

    #[test]
    fn the_timeline_keeps_the_rules_of_each_stretch() {
        handle("cmd build\ngraph cycle\ngraph.n 6\nstrategy basic\nbudget 0\ntermination never\nsvg 0");
        let old_row = "{\"d\":2,\"p\":0,\"b\":\"e\",\"action\":\"abstain\",\"port\":1}";
        let new_row = "{\"d\":2,\"p\":0,\"b\":\"e\",\"action\":\"abstain\",\"port\":0}";
        assert!(handle("cmd step\ncount 10\nsvg 0").contains("\"steps\":10,"));
        assert!(handle("cmd phi\nset 2 0 e abstain 0\nsvg 0").contains(new_row));
        let at20 = handle("cmd step\ncount 10\nsvg 0");
        // back before the change: the old Φ comes back with the answer
        let at5 = handle("cmd goto\nto 5\nsvg 0");
        assert!(at5.contains(old_row) && at5.contains("\"steps\":5,"), "{}", at5);
        // forward again, one step at a time across the change: the steps it made, and the new Φ
        let mut last = String::new();
        for _ in 0..15 {
            last = handle("cmd step\nsvg 0");
            if last.contains("\"steps\":10,") {
                assert!(last.contains(new_row), "the change at step 10 comes back: {}", last);
            }
        }
        assert_eq!(state_part(&last), state_part(&at20));
        // and by a jump
        handle("cmd goto\nto 3\nsvg 0");
        let jump = handle("cmd goto\nto 20\nsvg 0");
        assert!(jump.contains(new_row), "{}", jump);
        assert_eq!(state_part(&jump), state_part(&at20));
        // a change made after going back forgets the steps beyond it
        handle("cmd goto\nto 12\nsvg 0");
        assert!(handle("cmd config\ntermination all-pebbled\nsvg 0").contains("\"reached\":12"));
        // the same termination again is no change
        handle("cmd step\ncount 2\nsvg 0");
        assert!(handle("cmd back\ntermination all-pebbled\nsvg 0").contains("\"reached\":14"));
    }
}
