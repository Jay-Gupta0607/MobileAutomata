//! The engine's text interface: a request in a small line protocol, an answer in JSON
//! (with the SVG picture unless `svg 0`).  The web page (through `dma-wasm`) and the
//! command line (`dma-cli`) both talk to the engine this way, so they give the same
//! answer to the same request.  The run lives in an [`Engine`] between requests.

use crate::phi::{self, Act, Op};
use crate::sim::{Sim, StepResult, Termination};
use crate::{draw, graph};
use std::fmt::Write;

/// The live run: the simulator and its drawing positions.
pub struct Session {
    pub sim: Sim,
    pub pos: Vec<(f64, f64)>,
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
    start: Option<i64>,
    strategy: Option<String>,
    sparams: Vec<(String, i64)>,
    budget: Option<String>,
    termination: Option<String>,
    count: Option<u64>,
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
            "strategy" => r.strategy = Some(val.to_string()),
            "budget" => r.budget = Some(val.to_string()),
            "termination" => r.termination = Some(val.to_string()),
            "count" | "max" => match val.parse::<u64>() {
                Ok(v) => r.count = Some(v),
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
fn apply_set(phi: &mut phi::Phi, line: &str) -> Result<(), String> {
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
            if d == 0 || p >= d {
                return Err(format!("set: port {} is not below degree {}", p, d));
            }
            phi.trans.insert((d, p, full), op(a, port)?);
        }
        _ => return Err(bad()),
    }
    Ok(())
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

fn params_json(ps: &[graph::Param]) -> String {
    let items: Vec<String> = ps
        .iter()
        .map(|p| format!("{{\"key\":{},\"label\":{},\"default\":{},\"min\":{},\"max\":{}}}", js(p.key), js(p.label), p.default, opt(p.min), opt(p.max)))
        .collect();
    format!("[{}]", items.join(","))
}

/// The graph families, strategies and terminations, with their parameters.
pub fn catalog() -> String {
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
    let warn: Vec<String> = g.port_warnings().iter().map(|w| js(w)).collect();
    format!(
        "{{\"n\":{},\"root\":{},\"degrees\":[{}],\"edges\":[{}],\"positions\":[{}],\"warnings\":[{}]}}",
        g.n,
        g.root,
        deg.join(","),
        edges.join(","),
        pos.join(","),
        warn.join(",")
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

fn state_json(s: &Sim) -> String {
    let peb: Vec<String> = (0..s.graph.n).filter(|&v| s.pebbles[v]).map(|v| v.to_string()).collect();
    format!(
        "{{\"n\":{},\"cur\":{},\"start\":{},\"entry\":{},\"carried\":{},\"budget\":{},\"placed\":{},\"pebbles\":[{}],\"visited\":{},\"steps\":{},\"moves\":{},\"terminated\":{},\"halt\":{},\"termination\":\"{}\"}}",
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
        s.termination.name()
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
    let mut o = String::from("{\"status\":\"ok\"");
    if full {
        let _ = write!(o, ",\"graph\":{},\"phi\":{}", graph_json(s), phi_json(&s.sim.phi));
    }
    let _ = write!(o, ",\"state\":{},\"last\":{}", state_json(&s.sim), last_json(&s.sim.last));
    if svg {
        let _ = write!(o, ",\"svg\":{}", js(&draw::svg(&s.sim, &s.pos)));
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
    /// cmd catalog                      the graph families, strategies and terminations with their parameters
    /// cmd build                        a new run:
    ///   graph <type>                     path | cycle | tree | classD | classCI | ladder | triangle | custom
    ///   graph.<param> <int>              e.g. graph.n 12, graph.seed 7 (clamped to the catalog range)
    ///   edges u-v,u-v,...                for custom (or u.pu-v.pv,... with explicit ports)
    ///   start <vertex>                   the root (default: the family's)
    ///   strategy <key>                   basic | basicPebble | priority | priorityPebble (default basicPebble)
    ///   strategy.<param> <int>           delta, p, q for the priority walks
    ///   budget <int>|inf                 pebbles carried at the start (default 1)
    ///   termination <key>                never | all-pebbled | return-to-start | exhausted (default all-pebbled)
    /// cmd strategy                     replace Φ by a preset (strategy, strategy.*); the run is not reset
    /// cmd phi                          change entries of Φ: `set start <action> <port>`, `set <d> <p> <e|f> <action> <port>`
    /// cmd config                       termination (now), budget (from the next reset)
    /// cmd reset                        back to the start (budget, termination may be given)
    /// cmd step                         count <n> steps (default 1); termination may be given
    /// cmd run                          step until the run halts, at most max <n> steps (default 100000)
    /// cmd state                        everything: graph, Φ, state, last step, picture
    /// svg 0                            leave the SVG picture out of the answer
    /// ```
    pub fn handle(&mut self, input: &str) -> String {
        let r = parse(input);
        if let Some(b) = r.bad.first() {
            return err(&format!("bad line: {}", b));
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
        {
            let Some(s) = self.session.as_mut() else { return err("no run yet: send cmd build first") };
            if let Some(t) = &r.termination {
                match parse_termination(t) {
                    Ok(t) => s.sim.termination = t,
                    Err(e) => return err(&e),
                }
            }
            if let Some(b) = &r.budget {
                match parse_budget(b) {
                    Ok(b) => s.sim.budget = b,
                    Err(e) => return err(&e),
                }
            }
            match r.cmd.as_str() {
                "state" => snapshot(s, true, r.svg),
                "config" => snapshot(s, false, r.svg),
                "reset" => {
                    s.sim.reset();
                    snapshot(s, false, r.svg)
                }
                "step" | "run" => {
                    let n = r.count.unwrap_or(if r.cmd == "step" { 1 } else { 100_000 }).min(10_000_000);
                    for _ in 0..n {
                        if s.sim.terminated {
                            break;
                        }
                        s.sim.step();
                    }
                    snapshot(s, false, r.svg)
                }
                "strategy" => {
                    let key = r.strategy.as_deref().unwrap_or("basicPebble");
                    match phi::build(key, &s.sim.graph.degrees(), &r.sparams) {
                        Ok(p) => {
                            s.sim.phi = p;
                            snapshot(s, true, r.svg)
                        }
                        Err(e) => err(&e),
                    }
                }
                "phi" => {
                    let mut p = s.sim.phi.clone();
                    for line in &r.sets {
                        if let Err(e) = apply_set(&mut p, line) {
                            return err(&e);
                        }
                    }
                    s.sim.phi = p;
                    snapshot(s, true, r.svg)
                }
                other => err(&format!("unknown cmd {}", other)),
            }
        }
    }
}

/// A new run from the lines of a `cmd build` request (the `cmd` line may be left out), as the
/// engine would start it: the command line's way to the typed run.
pub fn start(input: &str) -> Result<Session, String> {
    let r = parse(input);
    match r.bad.first() {
        Some(b) => Err(format!("bad line: {}", b)),
        None => session_from(&r),
    }
}

fn session_from(r: &Request) -> Result<Session, String> {
    let kind = r.graph.as_deref().unwrap_or("tree");
    let mut g = graph::build(kind, &r.gparams, &r.edges)?;
    if g.n == 0 {
        return Err("empty graph".into());
    }
    if let Some(st) = r.start {
        if st < 0 || st as usize >= g.n {
            return Err(format!("start: vertex {} is not in the graph (0..{})", st, g.n - 1));
        }
        g.root = st as usize;
    }
    let budget = parse_budget(r.budget.as_deref().unwrap_or("1"))?;
    let termination = parse_termination(r.termination.as_deref().unwrap_or("all-pebbled"))?;
    let mut p = phi::build(r.strategy.as_deref().unwrap_or("basicPebble"), &g.degrees(), &r.sparams)?;
    for line in &r.sets {
        apply_set(&mut p, line)?;
    }
    let pos = draw::layout(&g);
    Ok(Session { sim: Sim::new(g, p, budget, termination), pos })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> impl FnMut(&str) -> String {
        let mut e = Engine::new();
        move |req: &str| e.handle(req)
    }

    #[test]
    fn protocol_round_trip() {
        let mut handle = engine();
        assert!(handle("cmd catalog").contains("\"triangle\""));
        assert!(handle("cmd step").contains("no run yet"));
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
        let mut handle = engine();
        for t in graph::GRAPH_TYPES {
            let out = handle(&format!("cmd build\ngraph {}\nedges 0-1,1-2,2-0,2-3\nbudget inf\nsvg 0", t.key));
            assert!(out.contains("\"ok\""), "{}: {}", t.key, out);
            let out = handle("cmd run\nmax 20000");
            assert!(out.contains("\"ok\"") && out.contains("<svg"), "{}", t.key);
        }
    }
}
