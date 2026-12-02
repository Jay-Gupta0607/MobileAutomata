//! Port-labelled graphs: the parametric families and the paper's explicit
//! constructions (ported from the original `dma-simulator/js/graph.js`).

use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    pub u: usize,
    pub v: usize,
    pub port_u: usize,
    pub port_v: usize,
    pub directed: bool,
}

/// One end of an edge as seen from a vertex: leaving by `port` reaches
/// `neighbor`, entering it by `neighbor_port`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Half {
    pub edge: usize,
    pub neighbor: usize,
    pub port: usize,
    pub neighbor_port: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutHint {
    Tree,
    Line,
    Circle,
    Preset,
    Force,
}

#[derive(Clone, Debug)]
pub struct Graph {
    pub n: usize,
    pub edges: Vec<Edge>,
    pub adj: Vec<Vec<Half>>,
    pub hint: LayoutHint,
    pub positions: Option<Vec<(f64, f64)>>,
    pub root: usize,
}

impl Graph {
    pub fn degree(&self, v: usize) -> usize {
        self.adj[v].len()
    }
    /// Vertices whose port labels are not exactly 0..d-1: a DMA there can
    /// name a port that is not on the vertex (the run halts with "Invalid port").
    pub fn port_warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (v, row) in self.adj.iter().enumerate() {
            let mut ports: Vec<usize> = row.iter().map(|h| h.port).collect();
            ports.sort_unstable();
            if ports.iter().enumerate().any(|(i, &p)| i != p) {
                out.push(format!("vertex {} has degree {} but ports {:?}", v, row.len(), ports));
            }
        }
        out
    }
    /// Entry labels on directed edges can be outside the range of outgoing ports.
    pub fn incoming_labels(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.edges.iter().filter(|edge| edge.directed).map(|edge| (self.degree(edge.v), edge.port_v))
    }

    /// The distinct degrees, ascending.
    pub fn degrees(&self) -> Vec<usize> {
        let s: BTreeSet<usize> = self.adj.iter().map(|a| a.len()).collect();
        s.into_iter().collect()
    }
}

pub const MAX_NODES: usize = 400;

// ------------------------------------------------------------------ catalog
pub struct Param {
    pub key: &'static str,
    pub label: &'static str,
    pub default: i64,
    pub min: Option<i64>,
    pub max: Option<i64>,
}

const fn p(key: &'static str, label: &'static str, default: i64, min: Option<i64>, max: Option<i64>) -> Param {
    Param { key, label, default, min, max }
}

pub struct GraphType {
    pub key: &'static str,
    pub label: &'static str,
    pub params: &'static [Param],
}

pub const GRAPH_TYPES: &[GraphType] = &[
    GraphType { key: "path", label: "Path", params: &[p("n", "Nodes", 10, Some(2), Some(200))] },
    GraphType { key: "cycle", label: "Ring (Cycle)", params: &[p("n", "Nodes", 8, Some(3), Some(200))] },
    GraphType {
        key: "tree",
        label: "Random Tree",
        params: &[p("n", "Nodes", 15, Some(2), Some(200)), p("seed", "Seed", 1, None, None)],
    },
    GraphType {
        key: "classD",
        label: "Class D (∞-path + finite branches)",
        params: &[
            p("trunkLen", "Visible trunk length", 8, Some(2), Some(40)),
            p("iStar", "Branching node v_i", 2, Some(0), Some(40)),
            p("branches", "Branches at v_i (#)", 2, Some(1), Some(6)),
            p("branchLen", "Branch length", 2, Some(1), Some(10)),
        ],
    },
    GraphType { key: "classCI", label: "Class C_I (two ∞-paths)", params: &[p("armLen", "Visible arm length", 6, Some(1), Some(30))] },
    GraphType { key: "ladder", label: "Finite ladder (Fig. 1)", params: &[] },
    GraphType {
        key: "triangle",
        label: "Triangle gadget (Fig. 4)",
        params: &[p("k", "# triangles", 4, Some(3), Some(9)), p("tailLen", "Path w_i length", 3, Some(1), Some(8))],
    },
    GraphType { key: "custom", label: "Custom (edge list)", params: &[p("n", "Nodes", 6, Some(1), Some(MAX_NODES as i64))] },
];

/// Looks a parameter up in `given` (key, value) pairs, falling back to the
/// catalog default, and clamps it to the catalog range.
pub fn param(defs: &[Param], given: &[(String, i64)], key: &str) -> i64 {
    let d = defs.iter().find(|d| d.key == key).expect("parameter in catalog");
    let mut v = given.iter().rev().find(|(k, _)| k == key).map_or(d.default, |&(_, v)| v);
    if let Some(lo) = d.min {
        v = v.max(lo);
    }
    if let Some(hi) = d.max {
        v = v.min(hi);
    }
    v
}

/// Builds a graph of the named family.  `edges` is only read by `custom`.
pub fn build(kind: &str, given: &[(String, i64)], edges: &str) -> Result<Graph, String> {
    let t = GRAPH_TYPES.iter().find(|t| t.key == kind).ok_or_else(|| format!("unknown graph type {}", kind))?;
    let g = |k: &str| param(t.params, given, k);
    let graph = match kind {
        "path" => {
            let n = g("n") as usize;
            from_edge_list(n, &(0..n - 1).map(|i| (i, i + 1)).collect::<Vec<_>>(), LayoutHint::Line, None, 0)
        }
        "cycle" => {
            let n = g("n") as usize;
            from_edge_list(n, &(0..n).map(|i| (i, (i + 1) % n)).collect::<Vec<_>>(), LayoutHint::Circle, None, 0)
        }
        "tree" => {
            let n = g("n") as usize;
            let mut rand = Mulberry32(g("seed") as u32);
            let es: Vec<_> = (1..n).map(|i| (((rand.next() * i as f64).floor()) as usize, i)).collect();
            from_edge_list(n, &es, LayoutHint::Tree, None, 0)
        }
        "classD" => class_d(g("trunkLen") as usize, g("iStar") as usize, g("branches") as usize, g("branchLen") as usize),
        "classCI" => class_ci(g("armLen") as usize),
        "ladder" => finite_ladder(),
        "triangle" => triangle_gadget(g("k") as usize, g("tailLen") as usize),
        "custom" => custom(g("n") as usize, edges)?,
        _ => unreachable!(),
    };
    Ok(graph)
}

// ------------------------------------------------------------------ helpers
pub fn from_edge_list(n: usize, edges: &[(usize, usize)], hint: LayoutHint, positions: Option<Vec<(f64, f64)>>, root: usize) -> Graph {
    let mut adj: Vec<Vec<Half>> = vec![Vec::new(); n];
    let mut seen = BTreeSet::new();
    let mut built = Vec::new();
    for &(a, b) in edges {
        if a == b || a >= n || b >= n {
            continue;
        }
        if !seen.insert((a.min(b), a.max(b))) {
            continue;
        }
        let pu = adj[a].len();
        let pv = adj[b].len();
        let edge = built.len();
        adj[a].push(Half { edge, neighbor: b, port: pu, neighbor_port: pv });
        adj[b].push(Half { edge, neighbor: a, port: pv, neighbor_port: pu });
        built.push(Edge { u: a, v: b, port_u: pu, port_v: pv, directed: false });
    }
    Graph { n, edges: built, adj, hint, positions, root }
}

/// Explicit port assignments.  Port slots left empty are collapsed, as in
/// the original simulator (the half-edges keep their port labels).
pub fn from_ported_edges(n: usize, edges: Vec<Edge>, hint: LayoutHint, positions: Option<Vec<(f64, f64)>>, root: usize) -> Graph {
    let mut slots: Vec<Vec<Option<Half>>> = vec![Vec::new(); n];
    let mut put = |v: usize, idx: usize, h: Half| {
        let s = &mut slots[v];
        while s.len() <= idx {
            s.push(None);
        }
        s[idx] = Some(h);
    };
    for (edge, e) in edges.iter().enumerate() {
        put(e.u, e.port_u, Half { edge, neighbor: e.v, port: e.port_u, neighbor_port: e.port_v });
        if !e.directed {
            put(e.v, e.port_v, Half { edge, neighbor: e.u, port: e.port_v, neighbor_port: e.port_u });
        }
    }
    let adj = slots.into_iter().map(|s| s.into_iter().flatten().collect()).collect();
    Graph { n, edges, adj, hint, positions, root }
}

/// The PRNG of the original page (mulberry32), so a seed gives the same tree.
pub struct Mulberry32(pub u32);
impl Mulberry32 {
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        (t ^ (t >> 14)) as f64 / 4_294_967_296.0
    }
}

// ------------------------------------------------------------------ families
fn class_d(trunk_len: usize, i_star: usize, branches: usize, branch_len: usize) -> Graph {
    let mut edges: Vec<(usize, usize)> = (0..trunk_len - 1).map(|i| (i, i + 1)).collect();
    let mut next = trunk_len;
    let target = i_star.min(trunk_len - 1);
    for _ in 0..branches {
        let mut prev = target;
        for _ in 0..branch_len {
            edges.push((prev, next));
            prev = next;
            next += 1;
        }
    }
    from_edge_list(next, &edges, LayoutHint::Tree, None, 0)
}

fn class_ci(arm: usize) -> Graph {
    let n = 2 * arm + 1;
    let mut edges = vec![(0, 1)];
    for i in 1..arm {
        edges.push((i, i + 1));
    }
    edges.push((0, arm + 1));
    for i in arm + 1..2 * arm {
        edges.push((i, i + 1));
    }
    let mut pos = vec![(0.0, 0.0); n];
    for i in 1..=arm {
        pos[i] = (-(i as f64) * 70.0, 0.0);
        pos[arm + i] = (i as f64 * 70.0, 0.0);
    }
    from_edge_list(n, &edges, LayoutHint::Preset, Some(pos), 0)
}

fn e(u: usize, v: usize, port_u: usize, port_v: usize) -> Edge {
    Edge { u, v, port_u, port_v, directed: false }
}

/// The finite ladder of Fig. 1 with the paper's port numbering:
/// v_0..v_6 are 0..6, u_0..u_6 are 7..13.
fn finite_ladder() -> Graph {
    let v = |i: usize| i;
    let u = |i: usize| 7 + i;
    let edges = vec![
        e(v(0), v(1), 0, 0),
        e(v(1), v(2), 2, 2),
        e(v(2), v(3), 1, 1),
        e(u(0), u(1), 0, 0),
        e(u(1), u(2), 2, 2),
        e(u(2), u(3), 1, 1),
        e(u(1), v(1), 1, 1),
        e(u(2), v(2), 0, 0),
        e(u(3), v(3), 2, 2),
        e(u(4), v(4), 2, 2),
        e(u(3), u(4), 0, 1),
        e(u(4), u(5), 0, 1),
        e(u(5), v(5), 0, 1),
        e(v(5), v(4), 0, 1),
        e(v(5), v(6), 2, 0),
        e(u(5), u(6), 2, 0),
    ];
    let mut pos = vec![(0.0, 0.0); 14];
    for i in 0..=6 {
        pos[v(i)] = (i as f64 * 90.0, -50.0);
        pos[u(i)] = (i as f64 * 90.0, 50.0);
    }
    from_ported_edges(14, edges, LayoutHint::Preset, Some(pos), v(0))
}

/// The triangle gadget of Fig. 4: k triangles chained c_i — a_{i+1}, a path
/// w_i of `tail` vertices (each with a leaf) hanging off every b_i, a leaf at
/// a_1 (the root) and a leaf at c_k.
fn triangle_gadget(k: usize, tail: usize) -> Graph {
    let mut count = 0usize;
    let mut id = || {
        count += 1;
        count - 1
    };
    let (mut a, mut b, mut c) = (Vec::new(), Vec::new(), Vec::new());
    let root_leaf = id();
    a.push(id());
    for i in 0..k {
        if i > 0 {
            a.push(id());
        }
        b.push(id());
        c.push(id());
    }
    let tail_leaf = id();

    // (u, v, port_u, port_v), None = assigned below (lowest free port)
    let mut pending: Vec<(usize, usize, Option<usize>, Option<usize>)> = Vec::new();
    const PERMS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    for i in 0..k {
        let (ai, bi, ci) = (a[i], b[i], c[i]);
        if i < 6 {
            let [p, q, r] = PERMS[i];
            pending.push((ai, bi, Some(q), Some(p)));
            pending.push((bi, ci, Some(r), Some(p)));
            pending.push((ci, ai, Some(q), Some(r)));
        } else {
            let (p, q) = (0, 1);
            pending.push((ai, bi, Some(q), Some(p)));
            pending.push((bi, ci, Some(q), Some(p)));
            pending.push((ci, ai, Some(q), Some(p)));
        }
        if i + 1 < k {
            pending.push((ci, a[i + 1], None, None));
        }
    }
    let mut used: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); count];
    for &(u, v, pu, pv) in &pending {
        if let Some(pu) = pu {
            used[u].insert(pu);
        }
        if let Some(pv) = pv {
            used[v].insert(pv);
        }
    }
    fn lowest_free(used: &mut [BTreeSet<usize>], n: usize) -> usize {
        let mut p = 0;
        while used[n].contains(&p) {
            p += 1;
        }
        used[n].insert(p);
        p
    }
    let mut edges = Vec::new();
    for &(u, v, pu, pv) in &pending {
        let pu = pu.unwrap_or_else(|| lowest_free(&mut used, u));
        let pv = pv.unwrap_or_else(|| lowest_free(&mut used, v));
        edges.push(e(u, v, pu, pv));
    }
    let pa = lowest_free(&mut used, a[0]);
    edges.push(e(root_leaf, a[0], 0, pa));
    let pc = lowest_free(&mut used, c[k - 1]);
    edges.push(e(tail_leaf, c[k - 1], 0, pc));

    let mut w: Vec<Vec<usize>> = Vec::new();
    for i in 0..k {
        let mut path = Vec::new();
        let mut prev = b[i];
        let mut prev_port = lowest_free(&mut used, b[i]);
        for _ in 0..tail {
            let wj = count;
            count += 1;
            used.push(BTreeSet::new());
            path.push(wj);
            edges.push(e(prev, wj, prev_port, 0));
            used[wj].insert(0);
            let leaf = count;
            count += 1;
            used.push(BTreeSet::new());
            edges.push(e(wj, leaf, 1, 0));
            used[wj].insert(1);
            prev = wj;
            prev_port = 2;
        }
        w.push(path);
    }

    // positions: a horizontal chain; leaves of w_i are placed beside them
    let mut pos: Vec<Option<(f64, f64)>> = vec![None; count];
    let xs = |i: usize| 120.0 + i as f64 * 140.0;
    pos[root_leaf] = Some((0.0, 0.0));
    for i in 0..k {
        pos[a[i]] = Some((xs(i), 0.0));
        pos[b[i]] = Some((xs(i) + 50.0, -60.0));
        pos[c[i]] = Some((xs(i) + 100.0, 0.0));
        for (j, &wj) in w[i].iter().enumerate() {
            pos[wj] = Some((xs(i) + 50.0, -120.0 - j as f64 * 60.0));
        }
    }
    pos[tail_leaf] = Some((xs(k - 1) + 180.0, 0.0));
    // the original left the w-leaves to the renderer; put each to the right of its w
    for ed in &edges {
        if pos[ed.v].is_none() {
            if let Some((x, y)) = pos[ed.u] {
                pos[ed.v] = Some((x + 62.0, y - 12.0));
            }
        }
    }
    let pos = pos.into_iter().map(|p| p.unwrap_or((0.0, 0.0))).collect();
    from_ported_edges(count, edges, LayoutHint::Preset, Some(pos), root_leaf)
}

/// `u-v,u-v,...` (ports in order of appearance) or, when every edge gives
/// them, `u.pu-v.pv,...` (explicit ports).
fn custom(n: usize, text: &str) -> Result<Graph, String> {
    let toks: Vec<&str> = text.split(|c: char| c == ',' || c.is_whitespace()).filter(|t| !t.is_empty()).collect();
    let mut plain = Vec::new();
    let mut ported = Vec::new();
    for t in &toks {
        let directed = t.contains("->");
        let delimiter = if directed { "->" } else { "-" };
        let (l, r) = t.split_once(delimiter).ok_or_else(|| format!("bad edge {}", t))?;
        let side = |s: &str| -> Result<(usize, Option<usize>), String> {
            match s.split_once('.') {
                Some((v, p)) => Ok((v.parse().map_err(|_| format!("bad edge {}", t))?, Some(p.parse().map_err(|_| format!("bad edge {}", t))?))),
                None => Ok((s.parse().map_err(|_| format!("bad edge {}", t))?, None)),
            }
        };
        let (u, pu) = side(l)?;
        let (v, pv) = side(r)?;
        if u >= n || v >= n {
            return Err(format!("edge {}: vertices are 0..{}", t, n.saturating_sub(1)));
        }
        if u == v {
            return Err(format!("edge {}: no loops", t));
        }
        match (pu, pv) {
            (Some(a), Some(b)) => ported.push(Edge { u, v, port_u: a, port_v: b, directed }),
            (None, None) if !directed => plain.push((u, v)),
            (None, None) => return Err(format!("edge {}: directed edges require both ports", t)),
            _ => return Err(format!("edge {}: give both ports or neither", t)),
        }
    }
    if !ported.is_empty() && !plain.is_empty() {
        return Err("give ports on every edge or on none".into());
    }
    if ported.is_empty() {
        return Ok(from_edge_list(n, &plain, LayoutHint::Force, None, 0));
    }
    let mut outgoing = BTreeSet::new();
    let mut incoming = BTreeSet::new();
    for ed in &ported {
        if ed.port_u > 64 || ed.port_v > 64 {
            return Err("ports must be at most 64".into());
        }
        if !outgoing.insert((ed.u, ed.port_u)) || !incoming.insert((ed.v, ed.port_v))
            || (!ed.directed && (!outgoing.insert((ed.v, ed.port_v)) || !incoming.insert((ed.u, ed.port_u)))) {
            return Err(format!("port used twice at vertex {} or {}", ed.u, ed.v));
        }
    }
    Ok(from_ported_edges(n, ported, LayoutHint::Force, None, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> Vec<(String, i64)> {
        Vec::new()
    }

    #[test]
    fn ports_are_symmetric() {
        for t in GRAPH_TYPES {
            let g = build(t.key, &none(), "0-1,1-2,2-3,3-4,4-5,5-0").unwrap();
            for (v, row) in g.adj.iter().enumerate() {
                for h in row {
                    let back = g.adj[h.neighbor].iter().find(|x| x.port == h.neighbor_port).expect("reverse half-edge");
                    assert_eq!(back.neighbor, v, "{}", t.key);
                    assert_eq!(back.neighbor_port, h.port, "{}", t.key);
                }
            }
        }
    }

    #[test]
    fn mulberry_matches_javascript() {
        // mulberry32(1) in JavaScript: 0.6270739405881613, 0.002735721180215478, 0.5274470399599522
        let mut r = Mulberry32(1);
        assert!((r.next() - 0.6270739405881613).abs() < 1e-15);
        assert!((r.next() - 0.002735721180215478).abs() < 1e-15);
        assert!((r.next() - 0.5274470399599522).abs() < 1e-15);
    }

    #[test]
    fn sizes() {
        assert_eq!(build("ladder", &none(), "").unwrap().n, 14);
        let tri = build("triangle", &none(), "").unwrap();
        // 1 + (1 + 2*4 + 3) + 1 + 4*3*2 = root leaf, a_1, a_2..a_4, b, c, tail leaf, tails
        assert_eq!(tri.n, 2 + 4 * 3 + 4 * 3 * 2);
        assert_eq!(build("classD", &none(), "").unwrap().n, 8 + 4);
        assert_eq!(build("classCI", &none(), "").unwrap().n, 13);
    }

    #[test]
    fn ladder_port_numbering_is_reported() {
        // the construction as transcribed has no edge v_3 - v_4: v_3 and v_4 have no port 0
        let w = build("ladder", &none(), "").unwrap().port_warnings();
        assert_eq!(w, vec!["vertex 3 has degree 2 but ports [1, 2]", "vertex 4 has degree 2 but ports [1, 2]"]);
        for t in GRAPH_TYPES.iter().filter(|t| t.key != "ladder") {
            assert!(build(t.key, &none(), "0-1").unwrap().port_warnings().is_empty(), "{}", t.key);
        }
    }

    #[test]
    fn custom_ports() {
        let g = build("custom", &[("n".into(), 3)], "0.1-1.0,1.1-2.0,2.1-0.0").unwrap();
        assert_eq!(g.adj[0][0], Half { edge: 2, neighbor: 2, port: 0, neighbor_port: 1 });
        assert!(build("custom", &[("n".into(), 3)], "0-1,1.0-2.0").is_err());
        assert!(build("custom", &[("n".into(), 3)], "0-5").is_err());
    }
}
