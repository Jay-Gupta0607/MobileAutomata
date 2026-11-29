//! The drawing: where the vertices go ([`layout`]) and the SVG picture of a run ([`svg`]),
//! so a page only has to insert the markup.  Colours come from CSS classes the page
//! styles (`.th-graph ...`).  The simulation does not depend on anything here.

use crate::graph::{Graph, Mulberry32, Shape};
use crate::hunt::Run;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
use std::fmt::Write;

// ------------------------------------------------------------------ layout
/// Drawing positions for the graph's shape, y downwards, about 70 units between
/// neighbours.  Lay out the graph with its family's ports (before any shuffling), so
/// that shuffled ports keep the drawing.
pub fn layout(g: &Graph) -> Vec<(f64, f64)> {
    let order: Vec<Vec<usize>> = g.adj.iter().map(|row| row.iter().map(|&(u, _)| u).collect()).collect();
    match &g.shape {
        Shape::Line => (0..g.n).map(|i| (i as f64 * 70.0, 0.0)).collect(),
        Shape::Ring => circle(g.n),
        Shape::Grid { cols } => (0..g.n).map(|v| ((v % cols) as f64 * 80.0, (v / cols) as f64 * 80.0)).collect(),
        Shape::Tree { root } => tree_layout(&order, *root),
        Shape::Free => stress_layout(&order),
        Shape::Fixed(pos) => pos.clone(),
    }
}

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
fn stress_layout(order: &[Vec<usize>]) -> Vec<(f64, f64)> {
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

// ------------------------------------------------------------------ picture
const R: f64 = 15.0;

fn star(x: f64, y: f64, r: f64) -> String {
    (0..10)
        .map(|i| {
            let a = -std::f64::consts::FRAC_PI_2 + i as f64 * std::f64::consts::PI / 5.0;
            let rr = if i % 2 == 1 { r * 0.45 } else { r };
            format!("{:.1},{:.1}", x + rr * a.cos(), y + rr * a.sin())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The angle between two directions, 0 … π.
pub fn apart(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(TAU);
    d.min(TAU - d)
}

/// A direction from vertex v for a mark (s, v* or the star): the one farthest from its edges
/// (where the port numbers are) and from the marks already placed at v; on a tie, the one
/// nearest `pref`.  Angles as atan2 on the drawing, y down: −π/2 is up.
fn free_dir(run: &Run, pos: &[(f64, f64)], v: usize, taken: &[f64], pref: f64) -> f64 {
    let edges = edge_dirs(run, pos, v);
    let mut best = (pref, f64::MIN);
    for k in 0..72 {
        // pref first, then alternately either side of it
        let step = ((k + 1) / 2) as f64 * TAU / 72.0;
        let a = if k % 2 == 1 { pref + step } else { pref - step };
        let room = edges.iter().chain(taken).map(|&b| apart(a, b)).fold(PI, f64::min);
        if room > best.1 + 1e-9 {
            best = (a, room);
        }
    }
    best.0
}

/// The directions of the s tag (at the start), the star and the v* tag (at the treasure): where the
/// vertex has room, clear of its edges and of each other (s and v* can be on one vertex).
pub fn mark_dirs(run: &Run, pos: &[(f64, f64)]) -> [f64; 3] {
    let a_s = free_dir(run, pos, run.start, &[], PI);
    let mut taken = if run.treasure == run.start { vec![a_s] } else { vec![] };
    let a_star = free_dir(run, pos, run.treasure, &taken, -FRAC_PI_4);
    taken.push(a_star);
    let a_v = free_dir(run, pos, run.treasure, &taken, FRAC_PI_2);
    [a_s, a_star, a_v]
}

/// Directions of the edges at v (atan2 on the drawing).
pub fn edge_dirs(run: &Run, pos: &[(f64, f64)], v: usize) -> Vec<f64> {
    let (x, y) = pos[v];
    run.graph.adj[v].iter().map(|&(u, _)| (pos[u].1 - y).atan2(pos[u].0 - x)).collect()
}

fn at(pos: &[(f64, f64)], v: usize, a: f64, r: f64) -> (f64, f64) {
    let (x, y) = pos[v];
    (x + r * a.cos(), y + r * a.sin())
}

/// The picture of a run drawn at `pos` (from [`layout`]): edges with their port numbers at both
/// ends, vertices with their names, the walk of the current phase, the last move, the start (s),
/// the treasure (v*) and the agent.
pub fn svg(run: &Run, pos: &[(f64, f64)]) -> String {
    let g = &run.graph;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(x, y) in pos {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    // a margin for the marks, and a least size so that a small graph is not blown up to fill the canvas
    let pad = 50.0;
    let (w, h) = ((x1 - x0) + 2.0 * pad, (y1 - y0) + 2.0 * pad);
    let (vw, vh) = (w.max(360.0), h.max(240.0));
    let last = run.last.as_ref();
    let mut s = String::with_capacity(512 + g.n * 260);
    let _ = write!(
        s,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"th-graph\" viewBox=\"{:.1} {:.1} {:.1} {:.1}\" role=\"img\" aria-label=\"Graph with {} vertices; the agent is at {}; the treasure is at {}{}\">",
        x0 - pad - (vw - w) / 2.0,
        y0 - pad - (vh - h) / 2.0,
        vw,
        vh,
        g.n,
        g.name(run.cur),
        g.name(run.treasure),
        if run.found { " and has been found" } else { "" }
    );
    s.push_str("<g class=\"edges\">");
    for (u, v, _, _) in g.edges() {
        let (a, b) = (pos[u], pos[v]);
        let mut cls = String::from("edge");
        if run.phase_edges.contains(&(u, v)) {
            cls.push_str(" walk");
        }
        if last.is_some_and(|m| (m.from == u && m.to == v) || (m.from == v && m.to == u)) {
            cls.push_str(" last");
        }
        let _ = write!(s, "<line class=\"{}\" x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\"/>", cls, a.0, a.1, b.0, b.1);
    }
    s.push_str("</g><g class=\"ports\">");
    for (v, row) in g.adj.iter().enumerate() {
        for (q, &(u, _)) in row.iter().enumerate() {
            let (a, b) = (pos[v], pos[u]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = (dx * dx + dy * dy).sqrt().max(1e-9);
            let off = 27.0f64.min(len / 2.0 - 2.0).max(0.0);
            let used = last.is_some_and(|m| (m.from == v && m.exit == q) || (m.to == v && m.arrive == q));
            let _ = write!(s, "<text class=\"port{}\" x=\"{:.1}\" y=\"{:.1}\">{}</text>", if used { " used" } else { "" }, a.0 + dx / len * off, a.1 + dy / len * off, q);
        }
    }
    s.push_str("</g><g class=\"nodes\">");
    for v in 0..g.n {
        let mut cls = String::from("node");
        if v == run.start {
            cls.push_str(" start");
        }
        if v == run.treasure {
            cls.push_str(" treasure");
        }
        if run.phase_nodes.contains(&v) {
            cls.push_str(" seen");
        }
        if v == run.cur {
            cls.push_str(" agent");
        }
        let (x, y) = pos[v];
        let _ = write!(
            s,
            "<g class=\"{}\" data-id=\"{}\"><title>vertex {} · degree {}{}{}</title><circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{}\"/><text x=\"{:.1}\" y=\"{:.1}\">{}</text></g>",
            cls,
            v,
            g.name(v),
            g.degree(v),
            if v == run.start { " · start s" } else { "" },
            if v == run.treasure { " · treasure v*" } else { "" },
            x,
            y,
            R,
            x,
            y,
            g.name(v)
        );
    }
    s.push_str("</g><g class=\"tags\">");
    let [a_s, a_star, a_v] = mark_dirs(run, pos);
    let (sx, sy) = at(pos, run.start, a_s, 32.0);
    let _ = write!(s, "<text class=\"tag\" x=\"{:.1}\" y=\"{:.1}\">s</text>", sx, sy);
    let (tx, ty) = at(pos, run.treasure, a_star, 21.0);
    let _ = write!(s, "<polygon class=\"star\" points=\"{}\"/>", star(tx, ty, 9.0));
    let (vx, vy) = at(pos, run.treasure, a_v, 32.0);
    let _ = write!(s, "<text class=\"tag\" x=\"{:.1}\" y=\"{:.1}\">v*</text>", vx, vy);
    s.push_str("</g></svg>");
    s
}
