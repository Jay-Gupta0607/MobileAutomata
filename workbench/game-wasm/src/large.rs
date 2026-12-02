//! Large-graph (`n <= 256`) walker and player with `Vec<u64>` visited bitset,
//! directed-edge support, and optional bounded per-node whiteboards.

use super::*;

pub const MAX_LARGE_N: usize = 256;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct VisBitset {
    words: Vec<u64>,
}

impl VisBitset {
    pub fn new(n: usize) -> Self {
        Self { words: vec![0u64; (n + 63) / 64] }
    }
    pub fn set(&mut self, v: usize) {
        self.words[v / 64] |= 1u64 << (v % 64);
    }
    pub fn get(&self, v: usize) -> bool {
        (self.words[v / 64] >> (v % 64)) & 1 == 1
    }
    pub fn is_full(&self, n: usize) -> bool {
        let full_words = n / 64;
        for w in 0..full_words {
            if self.words[w] != u64::MAX {
                return false;
            }
        }
        let rem = n % 64;
        if rem > 0 {
            let mask = (1u64 << rem) - 1;
            if self.words[full_words] != mask {
                return false;
            }
        }
        true
    }
    pub fn unvisited(&self, n: usize) -> Vec<usize> {
        (0..n).filter(|&v| !self.get(v)).collect()
    }
}

#[derive(Clone, Debug)]
pub struct LargeGraph {
    pub n: usize,
    pub s: usize,
    pub adj: Vec<Vec<usize>>,
    pub rev: Vec<Vec<usize>>,
    pub directed: bool,
}

impl LargeGraph {
    /// Parses `n s u-v,u->v,...` for `1 <= n <= MAX_LARGE_N`.
    pub fn parse(line: &str, directed_opt: Option<bool>) -> Result<LargeGraph, String> {
        let mut it = line.split_whitespace();
        let n: usize = it.next().ok_or("graph: missing n")?.parse().map_err(|_| "graph: bad n")?;
        let s: usize = it.next().ok_or("graph: missing start")?.parse().map_err(|_| "graph: bad start")?;
        if n == 0 || n > MAX_LARGE_N {
            return Err(format!("graph: between 1 and {} vertices", MAX_LARGE_N));
        }
        if s >= n {
            return Err("graph: the start is not a vertex".into());
        }
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut rev: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut saw_arrow = false;
        if let Some(es) = it.next() {
            for e in es.split(',').filter(|e| !e.trim().is_empty()) {
                let (u_str, v_str, is_dir) = if let Some((u, v)) = e.split_once("->") {
                    if directed_opt == Some(false) {
                        return Err("graph: directed edge -> requires directed 1".into());
                    }
                    saw_arrow = true;
                    (u, v, true)
                } else if let Some((u, v)) = e.split_once('-') {
                    (u, v, false)
                } else {
                    return Err(format!("graph: bad edge {}", e));
                };
                let u: usize = u_str.trim().parse().map_err(|_| format!("graph: bad edge {}", e))?;
                let v: usize = v_str.trim().parse().map_err(|_| format!("graph: bad edge {}", e))?;
                if u >= n || v >= n || u == v {
                    return Err(format!("graph: bad edge {}", e));
                }
                if !adj[u].contains(&v) {
                    adj[u].push(v);
                    rev[v].push(u);
                }
                if !is_dir && !adj[v].contains(&u) {
                    adj[v].push(u);
                    rev[u].push(v);
                }
            }
        }
        if it.next().is_some() {
            return Err("graph: unexpected text after the edge list (edges are `u-v` or `u->v` separated by commas, without spaces)".into());
        }
        for row in &mut adj {
            row.sort_unstable();
        }
        for row in &mut rev {
            row.sort_unstable();
        }
        let directed = directed_opt.unwrap_or(false) || saw_arrow;
        let g = LargeGraph { n, s, adj, rev, directed };
        if !g.is_connected() {
            return Err("graph: not connected".into());
        }
        Ok(g)
    }

    pub fn is_connected(&self) -> bool {
        let mut seen = vec![false; self.n];
        seen[self.s] = true;
        let mut q = vec![self.s];
        let mut h = 0;
        while h < q.len() {
            let v = q[h];
            h += 1;
            for &u in self.adj[v].iter().chain(&self.rev[v]) {
                if !seen[u] {
                    seen[u] = true;
                    q.push(u);
                }
            }
        }
        seen.iter().all(|&b| b)
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct LargePos {
    colours: Vec<u8>,
    cur: usize,
    vis: VisBitset,
    wb: Vec<u16>,
    term: bool,
}

#[derive(Clone, Debug)]
pub struct LargeStep {
    pub cur: usize,
    pub row: Row,
    pub act: Action,
    pub options: Vec<usize>,
    pub next: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct LargeTrace {
    pub steps: Vec<LargeStep>,
    pub repeat_at: Option<usize>,
    pub unvisited: Vec<usize>,
    pub stopped_at: Option<usize>,
    pub wb_final: Vec<u16>,
}

pub enum LargeOutcome {
    Explores { positions: usize, trace: LargeTrace },
    Fails { positions: usize, method: String, trace: LargeTrace },
    Undefined { row: Row, path: LargeTrace },
    Unrefuted { walks: usize },
    Unfinished { trace: LargeTrace },
}

fn large_row_at(g: &LargeGraph, colours: &[u8], v: usize) -> Row {
    let mut cnt = [0u8; MAXK];
    for &u in &g.adj[v] {
        let c = colours[u] as usize;
        if c < MAXK {
            cnt[c] = cnt[c].saturating_add(1);
        }
    }
    Row { own: colours[v], cnt }
}

fn large_options(g: &LargeGraph, colours: &[u8], v: usize, t: u8) -> Vec<usize> {
    if t == STAY || t == STOP {
        return vec![];
    }
    g.adj[v].iter().copied().filter(|&u| colours[u] == t).collect()
}

fn large_frontier_distances(g: &LargeGraph, vis: &VisBitset) -> Vec<u32> {
    let mut d = vec![u32::MAX; g.n];
    let mut queue = Vec::new();
    for v in 0..g.n {
        if !vis.get(v) {
            d[v] = 0;
            queue.push(v);
        }
    }
    let mut h = 0;
    while h < queue.len() {
        let v = queue[h];
        h += 1;
        for &u in &g.rev[v] {
            if d[u] == u32::MAX {
                d[u] = d[v] + 1;
                queue.push(u);
            }
        }
    }
    d
}

enum LargePlayEnd {
    Won,
    Lost,
    Undefined(Row),
    Budget,
}

fn play_large_with(
    g: &LargeGraph,
    rule: &Rule,
    wb: &WhiteboardConfig,
    budget: usize,
    mut choose: impl FnMut(&LargeGraph, &VisBitset, &[usize]) -> usize,
) -> (LargePlayEnd, LargeTrace) {
    let mut vis = VisBitset::new(g.n);
    vis.set(g.s);
    let mut p = LargePos { colours: vec![0u8; g.n], cur: g.s, vis, wb: if wb.enabled() { vec![0u16; g.n] } else { Vec::new() }, term: false };
    let mut seen: Map<LargePos, usize> = Map::default();
    let mut steps: Vec<LargeStep> = Vec::new();
    loop {
        let over = if rule.terminating { p.term } else { p.vis.is_full(g.n) };
        let won = if rule.terminating { p.term && p.cur == g.s && p.vis.is_full(g.n) } else { p.vis.is_full(g.n) };
        if over {
            let end = if won { LargePlayEnd::Won } else { LargePlayEnd::Lost };
            let stopped_at = if p.term { Some(p.cur) } else { None };
            return (end, LargeTrace { steps, repeat_at: None, unvisited: p.vis.unvisited(g.n), stopped_at, wb_final: p.wb });
        }
        if steps.len() >= budget {
            return (
                LargePlayEnd::Budget,
                LargeTrace { steps, repeat_at: None, unvisited: p.vis.unvisited(g.n), stopped_at: None, wb_final: p.wb },
            );
        }
        if let Some(&s) = seen.get(&p) {
            return (
                LargePlayEnd::Lost,
                LargeTrace { steps, repeat_at: Some(s), unvisited: p.vis.unvisited(g.n), stopped_at: None, wb_final: p.wb },
            );
        }
        seen.insert(p.clone(), steps.len());
        let row = large_row_at(g, &p.colours, p.cur);
        let value = p.wb.get(p.cur).copied().unwrap_or(0);
        let act = match wb.answer(rule, &row, value) {
            Answer::Table(a) | Answer::Default(a) => a,
            Answer::Undefined => {
                return (
                    LargePlayEnd::Undefined(row),
                    LargeTrace { steps, repeat_at: None, unvisited: p.vis.unvisited(g.n), stopped_at: None, wb_final: p.wb },
                )
            }
        };
        let opts = if rule.terminating && act.target == STOP { vec![] } else { large_options(g, &p.colours, p.cur, act.target) };
        let next = if opts.is_empty() {
            None
        } else {
            let idx = choose(g, &p.vis, &opts);
            Some(opts[idx])
        };
        steps.push(LargeStep { cur: p.cur, row, act, options: opts, next });
        p.colours[p.cur] = act.paint;
        if wb.enabled() {
            p.wb[p.cur] = wb.update(p.wb[p.cur], &row);
        }
        if rule.terminating && act.target == STOP {
            p.term = true;
        } else if let Some(u) = next {
            p.cur = u;
            p.vis.set(u);
        }
    }
}

pub fn play_large(g: &LargeGraph, rule: &Rule, wb: &WhiteboardConfig, pref: &[u8], budget: usize) -> LargeOutcome {
    let rank = |u: usize| pref.iter().position(|&x| x as usize == u).unwrap_or(usize::MAX);
    let (end, trace) = play_large_with(g, rule, wb, budget, |_, _, opts| (0..opts.len()).min_by_key(|&i| rank(opts[i])).unwrap());
    match end {
        LargePlayEnd::Won => LargeOutcome::Explores { positions: 0, trace },
        LargePlayEnd::Lost => LargeOutcome::Fails {
            positions: 0,
            method: format!(
                "play: adversary prefers {}",
                if pref.is_empty() {
                    "the smallest vertex".to_string()
                } else {
                    pref.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" ")
                }
            ),
            trace,
        },
        LargePlayEnd::Undefined(row) => LargeOutcome::Undefined { row, path: trace },
        LargePlayEnd::Budget => LargeOutcome::Unfinished { trace },
    }
}

pub fn walk_large(
    g: &LargeGraph,
    rule: &Rule,
    wb: &WhiteboardConfig,
    heuristic: u8,
    seed: u64,
    budget: usize,
) -> Result<Option<LargeTrace>, (Row, LargeTrace)> {
    let mut rng = seed.max(1);
    let (end, trace) = play_large_with(g, rule, wb, budget, |g, vis, opts| {
        if opts.len() == 1 {
            return 0;
        }
        let visited: Vec<usize> = (0..opts.len()).filter(|&i| vis.get(opts[i])).collect();
        let pool: Vec<usize> = if visited.is_empty() { (0..opts.len()).collect() } else { visited };
        match heuristic {
            0 => pool[0],
            1 => {
                let d = large_frontier_distances(g, vis);
                *pool.iter().max_by_key(|&&i| d[opts[i]]).unwrap()
            }
            2 => *pool.last().unwrap(),
            _ => {
                rng ^= rng << 13;
                rng ^= rng >> 7;
                rng ^= rng << 17;
                pool[(rng % pool.len() as u64) as usize]
            }
        }
    });
    match end {
        LargePlayEnd::Won | LargePlayEnd::Budget => Ok(None),
        LargePlayEnd::Lost => Ok(Some(trace)),
        LargePlayEnd::Undefined(row) => Err((row, trace)),
    }
}

pub fn walks_large(g: &LargeGraph, rule: &Rule, wb: &WhiteboardConfig, random: usize, budget: usize) -> LargeOutcome {
    let plan: Vec<(u8, u64)> = [(0u8, 0u64), (1, 0), (2, 0)].into_iter().chain((1..=random as u64).map(|s| (3u8, s))).collect();
    for &(h, seed) in &plan {
        match walk_large(g, rule, wb, h, seed, budget) {
            Ok(Some(trace)) => {
                let method = match h {
                    0 => "walk: smallest visited target".to_string(),
                    1 => "walk: visited target farthest from the frontier".to_string(),
                    2 => "walk: largest visited target".to_string(),
                    _ => format!("walk: random visited target, seed {}", seed),
                };
                return LargeOutcome::Fails { positions: 0, method, trace };
            }
            Ok(None) => {}
            Err((row, path)) => return LargeOutcome::Undefined { row, path },
        }
    }
    LargeOutcome::Unrefuted { walks: plan.len() }
}

fn list_usize(v: &[usize]) -> String {
    format!("[{}]", v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","))
}

fn list_u16(v: &[u16]) -> String {
    format!("[{}]", v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","))
}

fn large_trace_json(t: &LargeTrace, k: u8) -> String {
    let steps: Vec<String> = t
        .steps
        .iter()
        .map(|s| {
            format!(
                "{{\"cur\":{},\"row\":{},\"paint\":{},\"target\":{},\"options\":{},\"next\":{}}}",
                s.cur,
                js(&s.row.text(k)),
                s.act.paint,
                target_json(s.act.target),
                list_usize(&s.options),
                s.next.map_or("null".to_string(), |u| u.to_string())
            )
        })
        .collect();
    format!(
        "{{\"repeat_at\":{},\"unvisited\":{},\"stopped_at\":{},\"steps\":[{}]}}",
        t.repeat_at.map_or("null".to_string(), |r| r.to_string()),
        list_usize(&t.unvisited),
        t.stopped_at.map_or("null".to_string(), |v| v.to_string()),
        steps.join(",")
    )
}

fn large_fail_reason(t: &LargeTrace) -> &'static str {
    match t.stopped_at {
        None => "never_stops",
        Some(_) if !t.unvisited.is_empty() => "stopped_early",
        Some(_) => "stopped_off_start",
    }
}

fn large_indicators(t: &LargeTrace, start: usize) -> String {
    format!(
        "{{\"visited_all\":{},\"stopped\":{},\"stopped_at_start\":{}}}",
        t.unvisited.is_empty(),
        t.stopped_at.is_some(),
        t.stopped_at == Some(start)
    )
}

pub fn outcome_json_large(o: &LargeOutcome, k: u8, paper: bool, g: &LargeGraph, wb: &WhiteboardConfig) -> String {
    let model = format!("\"model\":\"{}\"", if paper { "paper" } else { "classic" });
    let mut meta = String::new();
    if g.n > MAXN {
        meta.push_str(&format!(",\"n\":{},\"large\":true", g.n));
    }
    if g.directed {
        meta.push_str(",\"directed\":true");
    }
    let wb_json = |vals: Option<&[u16]>| -> String {
        if wb.enabled() {
            let values = vals.map_or(String::new(), |board| format!(",\"values\":{}", list_u16(board)));
            format!(",\"whiteboard\":{{\"bits\":{},\"max\":{}{}}}", wb.bits, wb.mask(), values)
        } else {
            String::new()
        }
    };
    let extra = |t: &LargeTrace, fails: bool| -> String {
        if !paper {
            return String::new();
        }
        let reason = if fails { format!(",\"reason\":\"{}\"", large_fail_reason(t)) } else { String::new() };
        format!(",\"indicators\":{}{}", large_indicators(t, g.s), reason)
    };
    match o {
        LargeOutcome::Explores { positions, trace } => format!(
            "{{\"status\":\"explores\",{}{},\"positions\":{}{}{},\"trace\":{}}}",
            model,
            meta,
            positions,
            extra(trace, false),
            wb_json(Some(&trace.wb_final)),
            large_trace_json(trace, k)
        ),
        LargeOutcome::Fails { positions, method, trace } => format!(
            "{{\"status\":\"fails\",{}{},\"positions\":{},\"method\":{}{}{},\"trace\":{}}}",
            model,
            meta,
            positions,
            js(method),
            extra(trace, true),
            wb_json(Some(&trace.wb_final)),
            large_trace_json(trace, k)
        ),
        LargeOutcome::Undefined { row, path } => format!(
            "{{\"status\":\"undefined\",{}{},\"row\":{}{},\"path\":{}}}",
            model,
            meta,
            js(&row.text(k)),
            wb_json(Some(&path.wb_final)),
            large_trace_json(path, k)
        ),
        LargeOutcome::Unrefuted { walks } => format!("{{\"status\":\"unrefuted\",{}{},\"walks\":{}{}}}", model, meta, walks, wb_json(None)),
        LargeOutcome::Unfinished { trace } => {
            format!("{{\"status\":\"unfinished\",{}{}{},\"trace\":{}}}", model, meta, wb_json(Some(&trace.wb_final)), large_trace_json(trace, k))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visits_cross_every_word_boundary_without_counting_padding() {
        for n in [33, 64, 65, 128, 129, 192, 193, 256] {
            let mut seen = VisBitset::new(n);
            for v in 0..n - 1 {
                seen.set(v);
            }
            assert_eq!(seen.unvisited(n), vec![n - 1]);
            assert!(!seen.is_full(n));
            seen.set(n - 1);
            assert!(seen.is_full(n));
        }
    }

    #[test]
    fn dense_large_rows_keep_the_exact_neighbour_counts() {
        let edges = (1..256).map(|v| format!("0->{v}")).collect::<Vec<_>>().join(",");
        let g = LargeGraph::parse(&format!("256 0 {edges}"), Some(true)).unwrap();
        let row = large_row_at(&g, &[0; 256], 0);
        assert_eq!(row.degree(), 255);
        assert_eq!(row.text(2), "0.[255,0]");
        assert_eq!(Row::parse(&row.text(2)), Some(row));
        assert!(g.adj[255].is_empty());
    }

    #[test]
    fn frontier_distances_follow_reverse_arcs() {
        let g = LargeGraph::parse("4 0 0->1,1->2,3->0", None).unwrap();
        let mut vis = VisBitset::new(4);
        for v in [0, 1, 3] {
            vis.set(v);
        }
        assert_eq!(large_frontier_distances(&g, &vis), [2, 1, 0, 3]);
    }
}
