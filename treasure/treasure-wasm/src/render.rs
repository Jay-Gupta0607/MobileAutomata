//! The SVG picture of the run, so the page only has to insert the markup.
//! Colours come from CSS classes the page styles (`.th-graph ...`).

use crate::hunt::Run;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
use std::fmt::Write;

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
fn free_dir(run: &Run, v: usize, taken: &[f64], pref: f64) -> f64 {
    let edges = edge_dirs(run, v);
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
pub fn mark_dirs(run: &Run) -> [f64; 3] {
    let a_s = free_dir(run, run.start, &[], PI);
    let mut taken = if run.treasure == run.start { vec![a_s] } else { vec![] };
    let a_star = free_dir(run, run.treasure, &taken, -FRAC_PI_4);
    taken.push(a_star);
    let a_v = free_dir(run, run.treasure, &taken, FRAC_PI_2);
    [a_s, a_star, a_v]
}

/// Directions of the edges at v (atan2 on the drawing).
pub fn edge_dirs(run: &Run, v: usize) -> Vec<f64> {
    let g = &run.graph;
    let (x, y) = g.pos[v];
    g.adj[v].iter().map(|&(u, _)| (g.pos[u].1 - y).atan2(g.pos[u].0 - x)).collect()
}

fn at(run: &Run, v: usize, a: f64, r: f64) -> (f64, f64) {
    let (x, y) = run.graph.pos[v];
    (x + r * a.cos(), y + r * a.sin())
}

/// Edges with their port numbers at both ends, vertices with their names, the walk of the
/// current phase, the last move, the start (s), the treasure (v*) and the agent.
pub fn svg(run: &Run) -> String {
    let g = &run.graph;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(x, y) in &g.pos {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    // a margin for the marks, and a least size so that a small graph is not blown up to fill the canvas
    let pad = 50.0;
    let (w, h) = ((x1 - x0) + 2.0 * pad, (y1 - y0) + 2.0 * pad);
    let (vw, vh) = (w.max(360.0), h.max(240.0));
    let active = run.moves >= run.motion.delay;
    let treasure_label = if active {
        format!("the treasure is at {}{}", g.name(run.treasure), if run.found { " and has been found" } else { "" })
    } else {
        "the treasure has yet to appear".into()
    };
    let last = run.last.as_ref();
    let mut s = String::with_capacity(512 + g.n * 260);
    let _ = write!(
        s,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"th-graph\" viewBox=\"{:.1} {:.1} {:.1} {:.1}\" role=\"img\" aria-label=\"Graph with {} vertices; the agent is at {}; {}\">",
        x0 - pad - (vw - w) / 2.0,
        y0 - pad - (vh - h) / 2.0,
        vw,
        vh,
        g.n,
        g.name(run.cur),
        treasure_label
    );
    s.push_str("<g class=\"edges\">");
    for (u, v, _, _) in g.edges() {
        let (a, b) = (g.pos[u], g.pos[v]);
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
            let (a, b) = (g.pos[v], g.pos[u]);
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
        if active && v == run.treasure {
            cls.push_str(" treasure");
        }
        if run.phase_nodes.contains(&v) {
            cls.push_str(" seen");
        }
        if v == run.cur {
            cls.push_str(" agent");
        }
        let (x, y) = g.pos[v];
        let _ = write!(
            s,
            "<g class=\"{}\" data-id=\"{}\"><title>vertex {} · degree {}{}{}</title><circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{}\"/><text x=\"{:.1}\" y=\"{:.1}\">{}</text></g>",
            cls,
            v,
            g.name(v),
            g.degree(v),
            if v == run.start { " · start s" } else { "" },
            if active && v == run.treasure { " · treasure v*" } else { "" },
            x,
            y,
            R,
            x,
            y,
            g.name(v)
        );
    }
    s.push_str("</g><g class=\"tags\">");
    let [a_s, a_star, a_v] = if active { mark_dirs(run) } else { [free_dir(run, run.start, &[], -FRAC_PI_2), 0.0, 0.0] };
    let (sx, sy) = at(run, run.start, a_s, 32.0);
    let _ = write!(s, "<text class=\"tag\" x=\"{:.1}\" y=\"{:.1}\">s</text>", sx, sy);
    if active {
        let (tx, ty) = at(run, run.treasure, a_star, 21.0);
        let _ = write!(s, "<polygon class=\"star\" points=\"{}\"/>", star(tx, ty, 9.0));
        let (vx, vy) = at(run, run.treasure, a_v, 32.0);
        let _ = write!(s, "<text class=\"tag\" x=\"{:.1}\" y=\"{:.1}\">v*</text>", vx, vy);
    }
    s.push_str("</g></svg>");
    s
}
