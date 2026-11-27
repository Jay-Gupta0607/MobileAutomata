//! Port-labelled graphs: the families, custom edge lists, port shuffling and
//! the layout.  At a vertex of degree d the ports are exactly 0..d-1, which
//! the rule (p + x) mod d needs.

/// `adj[v][q] = (u, r)`: port `q` at `v` leads to `u`, which it enters by port `r`.
#[derive(Clone, Debug)]
pub struct Graph {
    pub n: usize,
    pub adj: Vec<Vec<(usize, usize)>>,
    /// Vertex names (the example names its vertices s, a, b, ...); ids otherwise.
    pub names: Option<Vec<String>>,
    /// Drawing positions, y downwards, about 70 units between neighbours.
    pub pos: Vec<(f64, f64)>,
    /// The family's start vertex and, for the example, its treasure.
    pub start: usize,
    pub treasure: Option<usize>,
}

impl Graph {
    pub fn degree(&self, v: usize) -> usize {
        self.adj[v].len()
    }
    pub fn m(&self) -> usize {
        self.adj.iter().map(|a| a.len()).sum::<usize>() / 2
    }
    /// Every edge once, as (u, v, port at u, port at v) with u < v.
    pub fn edges(&self) -> Vec<(usize, usize, usize, usize)> {
        let mut out = Vec::with_capacity(self.m());
        for (v, row) in self.adj.iter().enumerate() {
            for (q, &(u, r)) in row.iter().enumerate() {
                if v < u {
                    out.push((v, u, q, r));
                }
            }
        }
        out
    }
    pub fn name(&self, v: usize) -> String {
        self.names.as_ref().map_or_else(|| v.to_string(), |n| n[v].clone())
    }
    /// Breadth-first distances from `s` (usize::MAX when unreachable).
    pub fn distances(&self, s: usize) -> Vec<usize> {
        let mut d = vec![usize::MAX; self.n];
        d[s] = 0;
        let mut q = std::collections::VecDeque::from([s]);
        while let Some(v) = q.pop_front() {
            for &(u, _) in &self.adj[v] {
                if d[u] == usize::MAX {
                    d[u] = d[v] + 1;
                    q.push_back(u);
                }
            }
        }
        d
    }
    /// e(d): the edges with an endpoint at distance less than `d` from the start.
    pub fn e_of(&self, dist: &[usize], d: usize) -> usize {
        self.edges().iter().filter(|e| dist[e.0] < d || dist[e.1] < d).count()
    }
    /// A vertex farthest from `s` (the largest id among ties).
    pub fn farthest(&self, s: usize) -> usize {
        let d = self.distances(s);
        let mut best = 0;
        for v in 0..self.n {
            if d[v] != usize::MAX && d[v] >= d[best] {
                best = v;
            }
        }
        best
    }
}

/// From neighbour lists in port order (port 0 first).
fn from_order(order: Vec<Vec<usize>>, pos: Vec<(f64, f64)>) -> Graph {
    let n = order.len();
    let adj = (0..n)
        .map(|v| order[v].iter().map(|&u| (u, order[u].iter().position(|&w| w == v).expect("symmetric"))).collect())
        .collect();
    Graph { n, adj, names: None, pos, start: 0, treasure: None }
}

/// Edges in order; at each vertex the ports follow the order of its edges.
/// Repeated edges are merged.
fn from_edges(n: usize, edges: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let mut order = vec![Vec::new(); n];
    for &(a, b) in edges {
        if a != b && !order[a].contains(&b) {
            order[a].push(b);
            order[b].push(a);
        }
    }
    order
}

// ------------------------------------------------------------------ randomness
/// The generator of the atlas simulator (mulberry32), so a seed gives the same graph.
pub struct Mulberry32(pub u32);
impl Mulberry32 {
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        (t ^ (t >> 14)) as f64 / 4_294_967_296.0
    }
    pub fn below(&mut self, k: usize) -> usize {
        ((self.next() * k as f64) as usize).min(k.saturating_sub(1))
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i + 1);
            v.swap(i, j);
        }
    }
}

// ------------------------------------------------------------------ families
pub struct Param {
    pub key: &'static str,
    pub label: &'static str,
    pub default: i64,
    pub min: i64,
    pub max: i64,
}
const fn p(key: &'static str, label: &'static str, default: i64, min: i64, max: i64) -> Param {
    Param { key, label, default, min, max }
}
pub struct GraphType {
    pub key: &'static str,
    pub label: &'static str,
    pub params: &'static [Param],
}

pub const MAX_NODES: usize = 200;

pub const GRAPH_TYPES: &[GraphType] = &[
    GraphType { key: "example", label: "Simple example (8 vertices)", params: &[] },
    GraphType { key: "path", label: "Path", params: &[p("n", "Vertices", 8, 2, 200)] },
    GraphType { key: "cycle", label: "Ring", params: &[p("n", "Vertices", 10, 3, 200)] },
    GraphType { key: "grid", label: "Grid", params: &[p("rows", "Rows", 3, 2, 14), p("cols", "Columns", 4, 2, 14)] },
    GraphType { key: "tree", label: "Random tree", params: &[p("n", "Vertices", 12, 2, 200), p("seed", "Seed", 1, 1, 1_000_000)] },
    GraphType { key: "random", label: "Random graph", params: &[p("n", "Vertices", 12, 3, 200), p("seed", "Seed", 1, 1, 1_000_000)] },
    GraphType { key: "custom", label: "Your own edge list", params: &[] },
];

/// A parameter's value, clamped to its range (the default when not given).
pub fn param(defs: &[Param], given: &[(String, i64)], key: &str) -> i64 {
    let d = defs.iter().find(|p| p.key == key).expect("declared parameter");
    given.iter().rev().find(|(k, _)| k == key).map_or(d.default, |&(_, v)| v.clamp(d.min, d.max))
}

/// Builds a family (or a custom edge list) with its default ports.
pub fn build(kind: &str, given: &[(String, i64)], edges: &str) -> Result<Graph, String> {
    let t = GRAPH_TYPES.iter().find(|t| t.key == kind).ok_or_else(|| {
        format!("unknown graph type {} ({})", kind, GRAPH_TYPES.iter().map(|t| t.key).collect::<Vec<_>>().join(", "))
    })?;
    let pv = |k| param(t.params, given, k);
    for (k, _) in given {
        if !t.params.iter().any(|p| p.key == k) {
            return Err(format!("graph {} has no parameter {}", kind, k));
        }
    }
    Ok(match kind {
        "example" => example(),
        "path" => {
            let n = pv("n") as usize;
            let es: Vec<_> = (0..n - 1).map(|i| (i, i + 1)).collect();
            from_order(from_edges(n, &es), (0..n).map(|i| (i as f64 * 70.0, 0.0)).collect())
        }
        "cycle" => {
            let n = pv("n") as usize;
            let es: Vec<_> = (0..n).map(|i| (i, (i + 1) % n)).collect();
            from_order(from_edges(n, &es), circle(n))
        }
        "grid" => {
            let (r, c) = (pv("rows") as usize, pv("cols") as usize);
            let mut es = Vec::new();
            for i in 0..r {
                for j in 0..c {
                    let v = i * c + j;
                    if j + 1 < c {
                        es.push((v, v + 1));
                    }
                    if i + 1 < r {
                        es.push((v, v + c));
                    }
                }
            }
            let pos = (0..r * c).map(|v| ((v % c) as f64 * 80.0, (v / c) as f64 * 80.0)).collect();
            from_order(from_edges(r * c, &es), pos)
        }
        "tree" => {
            let (n, seed) = (pv("n") as usize, pv("seed") as u32);
            let mut rng = Mulberry32(seed);
            let es: Vec<_> = (1..n).map(|v| (rng.below(v), v)).collect();
            let order = from_edges(n, &es);
            let pos = tree_layout(&order, 0);
            from_order(order, pos)
        }
        "random" => {
            let (n, seed) = (pv("n") as usize, pv("seed") as u32);
            let mut rng = Mulberry32(seed);
            let mut perm: Vec<usize> = (0..n).collect();
            rng.shuffle(&mut perm);
            let mut es: Vec<(usize, usize)> = (1..n).map(|i| (perm[i], perm[rng.below(i)])).collect();
            let extra = (n / 2).max(1);
            let mut tries = 0;
            while es.len() < n - 1 + extra && tries < 50 * n {
                tries += 1;
                let (a, b) = (rng.below(n), rng.below(n));
                if a != b && !es.iter().any(|&(x, y)| (x == a && y == b) || (x == b && y == a)) {
                    es.push((a, b));
                }
            }
            let order = from_edges(n, &es);
            let pos = stress_layout(&order);
            from_order(order, pos)
        }
        "custom" => custom(edges)?,
        _ => unreachable!(),
    })
}

/// The simple example: the graph of the Mobility Matters figure, with its port numbers.
fn example() -> Graph {
    let names = ["s", "a", "b", "c", "d", "t", "e", "f"];
    let id = |c: char| names.iter().position(|&x| x.starts_with(c)).unwrap();
    let ports = ["ab", "scd", "sc", "bae", "at", "df", "cf", "et"];
    let order = ports.iter().map(|s| s.chars().map(id).collect()).collect();
    // the figure's coordinates (y up, about 20 apart) scaled to drawing units, y down
    let fig = [(12.0, 28.0), (32.0, 44.0), (32.0, 12.0), (54.0, 30.0), (56.0, 50.0), (78.0, 40.0), (78.0, 14.0), (94.0, 28.0)];
    let pos = fig.iter().map(|&(x, y): &(f64, f64)| (x * 3.5, (56.0 - y) * 3.5)).collect();
    let mut g = from_order(order, pos);
    g.names = Some(names.iter().map(|s| s.to_string()).collect());
    g.treasure = Some(id('t'));
    g
}

/// `u-v,u-v,...` (ports in the order of the list), `u.pu-v.pv,...` (explicit ports on every edge),
/// optionally after `n start` as in the workbench's import format (`32 0 0-1,0-2,...`).
fn custom(text: &str) -> Result<Graph, String> {
    // spaces around the dash or the port's dot belong to the edge: "0 - 1" is 0-1 (one pass each way, so long
    // runs of spaces cost linear time)
    let chars: Vec<char> = text.chars().collect();
    let joins = |c: Option<char>| matches!(c, Some('-') | Some('.'));
    let mut after = vec![None; chars.len() + 1]; // the first character from i on that is not a space
    for i in (0..chars.len()).rev() {
        after[i] = if chars[i].is_whitespace() { after[i + 1] } else { Some(chars[i]) };
    }
    let (mut text, mut before) = (String::with_capacity(chars.len()), None);
    for (i, &c) in chars.iter().enumerate() {
        if !c.is_whitespace() {
            before = Some(c);
        } else if joins(before) || joins(after[i + 1]) {
            continue;
        }
        text.push(c);
    }
    let toks: Vec<&str> = text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|t| !t.is_empty()).collect();
    let (mut n_given, mut start, mut rest) = (None, 0usize, &toks[..]);
    if toks.len() >= 2 && !toks[0].contains('-') && !toks[1].contains('-') {
        let n: usize = toks[0].parse().map_err(|_| format!("expected n start u-v,… or u-v,…, got \"{}\"", toks[0]))?;
        let s: usize = toks[1].parse().map_err(|_| format!("the start must be a vertex number, got \"{}\"", toks[1]))?;
        if !(2..=MAX_NODES).contains(&n) {
            return Err(format!("n must be from 2 to {} (got {})", MAX_NODES, n));
        }
        if s >= n {
            return Err(format!("the start must be a vertex from 0 to {} (got {})", n - 1, s));
        }
        n_given = Some(n);
        start = s;
        rest = &toks[2..];
    }
    if rest.is_empty() {
        return Err("no edges: list them as u-v,u-v,…".into());
    }
    let num = |s: &str, t: &str| s.parse::<usize>().map_err(|_| format!("bad edge \"{}\": write u-v (or u.pu-v.pv)", t));
    // vertices and ports are bounded before any arithmetic on them
    let vert = |s: &str, t: &str| match num(s, t)? {
        v if v >= MAX_NODES => Err(format!("edge {}: vertex {} is beyond the {} vertices allowed (0 … {})", t, v, MAX_NODES, MAX_NODES - 1)),
        v => Ok(v),
    };
    let port = |s: &str, t: &str| match num(s, t)? {
        p if p >= MAX_NODES => Err(format!("edge {}: port {} is too large (a vertex of degree d has the ports 0 … d − 1)", t, p)),
        p => Ok(p),
    };
    let (mut plain, mut ported) = (Vec::new(), Vec::new());
    for &t in rest {
        let (a, b) = t.split_once('-').ok_or_else(|| format!("bad edge \"{}\": write u-v (or u.pu-v.pv)", t))?;
        match (a.split_once('.'), b.split_once('.')) {
            (None, None) => plain.push((vert(a, t)?, vert(b, t)?)),
            (Some((u, pu)), Some((v, pv))) => ported.push((vert(u, t)?, vert(v, t)?, port(pu, t)?, port(pv, t)?)),
            _ => return Err(format!("edge {}: give both ports or neither", t)),
        }
    }
    if !plain.is_empty() && !ported.is_empty() {
        return Err("give ports on every edge or on none".into());
    }
    let max = plain.iter().map(|&(u, v)| u.max(v)).chain(ported.iter().map(|e| e.0.max(e.1))).max().unwrap_or(0);
    let n = n_given.unwrap_or(max + 1);
    if max >= n {
        return Err(format!("edge to vertex {}, outside 0 … {}", max, n - 1));
    }
    let order = if ported.is_empty() {
        if let Some(&(u, _)) = plain.iter().find(|(u, v)| u == v) {
            return Err(format!("edge {}-{} is a loop; the graph must be simple", u, u));
        }
        from_edges(n, &plain)
    } else {
        let mut slots: Vec<Vec<Option<usize>>> = vec![Vec::new(); n];
        for &(u, v, pu, pv) in &ported {
            if u == v {
                return Err(format!("edge {}.{}-{}.{} is a loop", u, pu, v, pv));
            }
            for (x, px, y) in [(u, pu, v), (v, pv, u)] {
                if slots[x].len() <= px {
                    slots[x].resize(px + 1, None);
                }
                if slots[x][px].is_some() {
                    return Err(format!("vertex {} has port {} twice", x, px));
                }
                slots[x][px] = Some(y);
            }
        }
        let mut order = Vec::with_capacity(n);
        for (v, row) in slots.into_iter().enumerate() {
            if let Some(missing) = row.iter().position(|s| s.is_none()) {
                let d = row.iter().flatten().count();
                let ports = if d == 1 { "the port 0".to_string() } else { format!("the ports 0 … {}", d - 1) };
                return Err(format!("vertex {} has no port {}: its {} edge{} must use {}", v, missing, d, if d == 1 { "" } else { "s" }, ports));
            }
            let row: Vec<usize> = row.into_iter().flatten().collect();
            for (i, &u) in row.iter().enumerate() {
                if row[..i].contains(&u) {
                    return Err(format!("two edges {}-{}; the graph must be simple", v, u));
                }
            }
            order.push(row);
        }
        order
    };
    let g = from_order(order.clone(), vec![(0.0, 0.0); n]);
    let unreached: Vec<String> = g.distances(start).iter().enumerate().filter(|(_, &d)| d == usize::MAX).map(|(v, _)| v.to_string()).collect();
    if !unreached.is_empty() {
        let more = if unreached.len() > 8 { ", …" } else { "" };
        return Err(format!(
            "the graph is not connected: {} {} cannot be reached from {} ({}{}); treasure hunt needs a connected graph",
            unreached.len(),
            if unreached.len() == 1 { "vertex" } else { "vertices" },
            start,
            unreached[..unreached.len().min(8)].join(", "),
            more
        ));
    }
    let mut g = from_order(order.clone(), stress_layout(&order));
    g.start = start;
    Ok(g)
}

/// Numbers the ports at every vertex in a random order (seeded); 0 keeps them as they are.
pub fn shuffle_ports(g: &Graph, seed: u32) -> Graph {
    if seed == 0 {
        return g.clone();
    }
    let mut rng = Mulberry32(crate::hunt::mix(seed));
    let order: Vec<Vec<usize>> = g
        .adj
        .iter()
        .map(|row| {
            let mut r: Vec<usize> = row.iter().map(|&(u, _)| u).collect();
            rng.shuffle(&mut r);
            r
        })
        .collect();
    let mut out = from_order(order, g.pos.clone());
    out.names = g.names.clone();
    out.start = g.start;
    out.treasure = g.treasure;
    out
}

// ------------------------------------------------------------------ layout
fn circle(n: usize) -> Vec<(f64, f64)> {
    let r = (n as f64 * 70.0 / std::f64::consts::TAU).max(110.0);
    (0..n)
        .map(|i| {
            let a = -std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU * i as f64 / n as f64;
            (r * a.cos(), r * a.sin())
        })
        .collect()
}

/// Layered drawing of a tree from `root` on top: leaves left to right, parents over their children.
fn tree_layout(order: &[Vec<usize>], root: usize) -> Vec<(f64, f64)> {
    let n = order.len();
    let (mut parent, mut depth, mut seen) = (vec![usize::MAX; n], vec![0usize; n], vec![false; n]);
    let mut bfs = vec![root];
    seen[root] = true;
    let mut h = 0;
    while h < bfs.len() {
        let v = bfs[h];
        h += 1;
        for &u in &order[v] {
            if !seen[u] {
                seen[u] = true;
                parent[u] = v;
                depth[u] = depth[v] + 1;
                bfs.push(u);
            }
        }
    }
    let mut kids = vec![Vec::new(); n];
    for &v in &bfs[1..] {
        kids[parent[v]].push(v);
    }
    let mut x = vec![0.0; n];
    let mut leaf = 0.0;
    let mut stack = vec![(root, false)];
    while let Some((v, done)) = stack.pop() {
        if kids[v].is_empty() {
            x[v] = leaf;
            leaf += 1.0;
        } else if done {
            x[v] = (x[kids[v][0]] + x[*kids[v].last().unwrap()]) / 2.0;
        } else {
            stack.push((v, true));
            for &c in kids[v].iter().rev() {
                stack.push((c, false));
            }
        }
    }
    (0..n).map(|v| (x[v] * 60.0, depth[v] as f64 * 80.0)).collect()
}

/// Stress majorization: drawn distances follow graph distances, the longest spread turned
/// horizontal, scaled to about 70 units per edge.
pub fn stress_layout(order: &[Vec<usize>]) -> Vec<(f64, f64)> {
    let n = order.len();
    if n == 1 {
        return vec![(0.0, 0.0)];
    }
    let dist: Vec<Vec<f64>> = (0..n)
        .map(|s| {
            let mut d = vec![f64::INFINITY; n];
            d[s] = 0.0;
            let mut q = std::collections::VecDeque::from([s]);
            while let Some(v) = q.pop_front() {
                for &u in &order[v] {
                    if d[u].is_infinite() {
                        d[u] = d[v] + 1.0;
                        q.push_back(u);
                    }
                }
            }
            d
        })
        .collect();
    let far = |from: usize, avoid: Option<usize>| {
        let mut best = (0, -1.0);
        for i in 0..n {
            let v = avoid.map_or(dist[from][i], |a| dist[from][i].min(dist[a][i]));
            if v > best.1 {
                best = (i, v);
            }
        }
        best.0
    };
    // two far ends of the graph, and a vertex far from both: the first guess of the two axes
    let a = far(0, None);
    let b = far(a, None);
    let c = far(a, Some(b));
    let mut rng = Mulberry32(0x51ed);
    let mut x: Vec<(f64, f64)> = (0..n).map(|i| (dist[a][i] - dist[b][i] + 0.05 * rng.next(), dist[c][i] + 0.05 * rng.next())).collect();
    for _ in 0..300 {
        for i in 0..n {
            let (mut sx, mut sy, mut sw) = (0.0, 0.0, 0.0);
            for j in 0..n {
                if i == j {
                    continue;
                }
                let dij = dist[i][j];
                let w = 1.0 / (dij * dij);
                let (dx, dy) = (x[i].0 - x[j].0, x[i].1 - x[j].1);
                let l = (dx * dx + dy * dy).sqrt().max(1e-6);
                sx += w * (x[j].0 + dij * dx / l);
                sy += w * (x[j].1 + dij * dy / l);
                sw += w;
            }
            x[i] = (sx / sw, sy / sw);
        }
    }
    let (mx, my) = (x.iter().map(|p| p.0).sum::<f64>() / n as f64, x.iter().map(|p| p.1).sum::<f64>() / n as f64);
    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    for &(px, py) in &x {
        sxx += (px - mx) * (px - mx);
        syy += (py - my) * (py - my);
        sxy += (px - mx) * (py - my);
    }
    let th = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    let (co, si) = ((-th).cos(), (-th).sin());
    // stress units are edge lengths: one unit = 70 drawing units
    spread(x.iter().map(|&(px, py)| (((px - mx) * co - (py - my) * si) * 70.0, ((px - mx) * si + (py - my) * co) * 70.0)).collect(), MIN_GAP)
}

/// The least distance between two drawn vertices: below it their circles and the port numbers
/// between them overlap.
pub const MIN_GAP: f64 = 64.0;

/// Pushes apart every two vertices drawn closer than `min`, each by half the shortfall, until none are.
fn spread(mut p: Vec<(f64, f64)>, min: f64) -> Vec<(f64, f64)> {
    let n = p.len();
    for _ in 0..200 {
        let mut moved = false;
        for i in 0..n {
            for j in i + 1..n {
                let (dx, dy) = (p[j].0 - p[i].0, p[j].1 - p[i].1);
                let d = (dx * dx + dy * dy).sqrt();
                if d < min - 0.5 {
                    // two vertices on the same spot part in a direction of their own
                    let (ux, uy) = if d < 1e-6 { let a = (i * 7 + j) as f64; (a.cos(), a.sin()) } else { (dx / d, dy / d) };
                    let push = (min - d) / 2.0;
                    p[i] = (p[i].0 - ux * push, p[i].1 - uy * push);
                    p[j] = (p[j].0 + ux * push, p[j].1 + uy * push);
                    moved = true;
                }
            }
        }
        if !moved {
            break;
        }
    }
    p
}
