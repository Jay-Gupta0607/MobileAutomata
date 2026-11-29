//! Layout and SVG drawing of the run, so the page only has to insert the
//! markup.  Colours come from CSS classes the host page styles.  The simulation
//! does not depend on anything here.

use crate::graph::{Graph, LayoutHint};
use crate::sim::Sim;
use std::collections::VecDeque;
use std::fmt::Write;

/// Vertex positions in drawing units.
pub fn layout(g: &Graph) -> Vec<(f64, f64)> {
    if let Some(p) = &g.positions {
        if p.len() == g.n {
            return p.clone();
        }
    }
    match g.hint {
        LayoutHint::Line => {
            let order = bfs(g).0;
            let mut pos = vec![(0.0, 0.0); g.n];
            for (i, &v) in order.iter().enumerate() {
                pos[v] = (i as f64 * 70.0, 0.0);
            }
            pos
        }
        LayoutHint::Circle => circle(g.n),
        LayoutHint::Tree => tree(g),
        LayoutHint::Preset | LayoutHint::Force => force(g),
    }
}

fn circle(n: usize) -> Vec<(f64, f64)> {
    let r = (n as f64 * 70.0 / std::f64::consts::TAU).max(110.0);
    (0..n)
        .map(|i| {
            let a = -std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU * i as f64 / n.max(1) as f64;
            (r * a.cos(), r * a.sin())
        })
        .collect()
}

/// BFS order and parent from the root; unreachable vertices are appended.
fn bfs(g: &Graph) -> (Vec<usize>, Vec<Option<usize>>, Vec<usize>) {
    let mut seen = vec![false; g.n];
    let mut parent = vec![None; g.n];
    let mut depth = vec![0; g.n];
    let mut order = Vec::with_capacity(g.n);
    for s in std::iter::once(g.root).chain(0..g.n) {
        if s >= g.n || seen[s] {
            continue;
        }
        seen[s] = true;
        let mut q = VecDeque::from([s]);
        while let Some(u) = q.pop_front() {
            order.push(u);
            for h in &g.adj[u] {
                if !seen[h.neighbor] {
                    seen[h.neighbor] = true;
                    parent[h.neighbor] = Some(u);
                    depth[h.neighbor] = depth[u] + 1;
                    q.push_back(h.neighbor);
                }
            }
        }
    }
    (order, parent, depth)
}

/// A tidy layered drawing of the BFS tree: leaves left to right, every
/// parent centred over its children, the root on top.
fn tree(g: &Graph) -> Vec<(f64, f64)> {
    let (order, parent, depth) = bfs(g);
    let mut children = vec![Vec::new(); g.n];
    for &v in &order {
        if let Some(p) = parent[v] {
            children[p].push(v);
        }
    }
    let mut x = vec![0.0; g.n];
    let mut next_leaf = 0.0;
    // post-order over the BFS forest
    let roots: Vec<usize> = order.iter().copied().filter(|&v| parent[v].is_none()).collect();
    for r in roots {
        let mut stack = vec![(r, false)];
        while let Some((v, done)) = stack.pop() {
            if done || children[v].is_empty() {
                if children[v].is_empty() {
                    x[v] = next_leaf;
                    next_leaf += 1.0;
                } else {
                    let c = &children[v];
                    x[v] = (x[c[0]] + x[c[c.len() - 1]]) / 2.0;
                }
            } else {
                stack.push((v, true));
                for &c in children[v].iter().rev() {
                    stack.push((c, false));
                }
            }
        }
        next_leaf += 0.5;
    }
    (0..g.n).map(|v| (x[v] * 60.0, depth[v] as f64 * 80.0)).collect()
}

/// A deterministic spring layout (Fruchterman–Reingold) from a circle.
fn force(g: &Graph) -> Vec<(f64, f64)> {
    let n = g.n;
    let mut pos = circle(n);
    if n < 3 {
        return pos;
    }
    let k = 80.0f64;
    let iters = if n > 150 { 120 } else { 300 };
    let mut temp = 60.0;
    for _ in 0..iters {
        let mut disp = vec![(0.0f64, 0.0f64); n];
        for i in 0..n {
            for j in i + 1..n {
                let (dx, dy) = (pos[i].0 - pos[j].0, pos[i].1 - pos[j].1);
                let d2 = (dx * dx + dy * dy).max(0.01);
                let f = k * k / d2;
                disp[i].0 += dx * f;
                disp[i].1 += dy * f;
                disp[j].0 -= dx * f;
                disp[j].1 -= dy * f;
            }
        }
        for e in &g.edges {
            let (dx, dy) = (pos[e.u].0 - pos[e.v].0, pos[e.u].1 - pos[e.v].1);
            let d = (dx * dx + dy * dy).sqrt().max(0.1);
            let f = d / k;
            disp[e.u].0 -= dx * f;
            disp[e.u].1 -= dy * f;
            disp[e.v].0 += dx * f;
            disp[e.v].1 += dy * f;
        }
        for i in 0..n {
            let (dx, dy) = disp[i];
            let len = (dx * dx + dy * dy).sqrt().max(1e-9);
            let step = len.min(temp);
            pos[i].0 += dx / len * step;
            pos[i].1 += dy / len * step;
        }
        temp = (temp * 0.985).max(1.0);
    }
    pos
}

/// The whole picture: edges with their port numbers at both ends, vertices
/// with their ids, and classes for the root, the agent, pebbles, visited
/// vertices and the edge just traversed.
pub fn svg(sim: &Sim, pos: &[(f64, f64)]) -> String {
    let g = &sim.graph;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(x, y) in pos {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    if pos.is_empty() {
        (x0, y0, x1, y1) = (0.0, 0.0, 0.0, 0.0);
    }
    let pad = 45.0;
    let mut s = String::with_capacity(256 + g.n * 200);
    let _ = write!(
        s,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"dma-graph\" viewBox=\"{:.1} {:.1} {:.1} {:.1}\" role=\"img\" aria-label=\"Graph with {} vertices; agent at vertex {}\">",
        x0 - pad,
        y0 - pad,
        (x1 - x0) + 2.0 * pad,
        (y1 - y0) + 2.0 * pad,
        g.n,
        sim.cur
    );
    s.push_str("<g class=\"edges\">");
    for e in &g.edges {
        let (a, b) = (pos[e.u], pos[e.v]);
        let last = sim.last_edge.map_or(false, |(p, q)| (p == e.u && q == e.v) || (p == e.v && q == e.u));
        let _ = write!(s, "<line class=\"edge{}\" x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\"/>", if last { " last" } else { "" }, a.0, a.1, b.0, b.1);
    }
    s.push_str("</g><g class=\"ports\">");
    for e in &g.edges {
        for (from, to, port) in [(e.u, e.v, e.port_u), (e.v, e.u, e.port_v)] {
            let (a, b) = (pos[from], pos[to]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = (dx * dx + dy * dy).sqrt().max(1e-9);
            let off = 26.0f64.min(len / 2.0 - 2.0).max(0.0);
            let _ = write!(s, "<text class=\"port\" x=\"{:.1}\" y=\"{:.1}\">{}</text>", a.0 + dx / len * off, a.1 + dy / len * off, port);
        }
    }
    s.push_str("</g><g class=\"nodes\">");
    for v in 0..g.n {
        let mut cls = String::from("node");
        if v == sim.start {
            cls.push_str(" root");
        }
        if sim.pebbles[v] {
            cls.push_str(" pebble");
        }
        if sim.visited[v] {
            cls.push_str(" visited");
        }
        if v == sim.cur {
            cls.push_str(" agent");
        }
        let (x, y) = pos[v];
        let _ = write!(
            s,
            "<g class=\"{}\" data-id=\"{}\"><title>vertex {} · degree {}{}</title><circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"15\"/><text x=\"{:.1}\" y=\"{:.1}\">{}</text></g>",
            cls,
            v,
            v,
            g.degree(v),
            if sim.pebbles[v] { " · pebble" } else { "" },
            x,
            y,
            x,
            y,
            v
        );
    }
    s.push_str("</g></svg>");
    s
}
