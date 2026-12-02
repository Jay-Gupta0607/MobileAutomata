//! Availability is sampled at the zero-based round. Port labels stay fixed.

use crate::graph::{Graph, Mulberry32};
use std::collections::{BTreeMap, BTreeSet};

type Link = (usize, usize);

#[derive(Clone, Debug, Default)]
pub enum Dynamics {
    #[default]
    Static,
    Scheduled(Vec<Option<(u64, u64)>>),
    Interval { removable: Vec<usize>, seed: Option<u32> },
}

fn link(u: usize, v: usize) -> Link {
    (u.min(v), u.max(v))
}

fn root(components: &mut [usize], mut v: usize) -> usize {
    while components[v] != v {
        components[v] = components[components[v]];
        v = components[v];
    }
    v
}

impl Dynamics {
    pub fn parse(graph: &Graph, mode: Option<&str>, schedules: &[String]) -> Result<Self, String> {
        let links: BTreeSet<Link> = graph.edges.iter().map(|e| link(e.u, e.v)).collect();
        match mode.unwrap_or(if schedules.is_empty() { "static" } else { "temporal" }) {
            "static" if schedules.is_empty() => Ok(Self::Static),
            "temporal" if !schedules.is_empty() => {
                let mut active = BTreeMap::new();
                for spec in schedules.iter().flat_map(|s| s.split(',')) {
                    let invalid = || format!("temporal: expected u-v:period:phase with 0 <= phase < period, got {spec}");
                    let (edge, clock) = spec.trim().split_once(':').ok_or_else(invalid)?;
                    let (u, v) = edge.split_once('-').ok_or_else(invalid)?;
                    let (period, phase) = clock.split_once(':').ok_or_else(invalid)?;
                    let key = link(u.parse().map_err(|_| invalid())?, v.parse().map_err(|_| invalid())?);
                    let period: u64 = period.parse().map_err(|_| invalid())?;
                    let phase: u64 = phase.parse().map_err(|_| invalid())?;
                    if phase >= period {
                        return Err(invalid());
                    }
                    if !links.contains(&key) {
                        return Err(format!("temporal: edge {edge} is not in the graph"));
                    }
                    if active.insert(key, (period, phase)).is_some() {
                        return Err(format!("temporal: duplicate schedule for edge {edge}"));
                    }
                }
                Ok(Self::Scheduled(graph.edges.iter().map(|e| active.get(&link(e.u, e.v)).copied()).collect()))
            }
            mode if schedules.is_empty() && (mode == "1-interval" || mode.starts_with("1-interval:")) => {
                let seed = mode.split_once(':').map(|(_, seed)| seed.parse::<u32>()).transpose()
                    .map_err(|_| "dynamics: 1-interval seed must be a nonnegative 32-bit integer")?;
                // Preserve a spanning forest of bidirectional links and keep every directed
                // edge. Removing another bidirectional link preserves all directed paths.
                let mut undirected: Vec<_> = graph.edges.iter().enumerate()
                    .filter(|(_, e)| !e.directed).map(|(i, e)| (link(e.u, e.v), i)).collect();
                undirected.sort_unstable();
                if let Some(seed) = seed {
                    let mut rng = Mulberry32(seed);
                    for i in (1..undirected.len()).rev() {
                        let j = (rng.next() * (i + 1) as f64) as usize;
                        undirected.swap(i, j);
                    }
                }
                let mut components: Vec<_> = (0..graph.n).collect();
                let mut removable = Vec::new();
                for ((u, v), edge) in undirected {
                    let (a, b) = (root(&mut components, u), root(&mut components, v));
                    if a == b {
                        removable.push(edge);
                    } else {
                        components[a] = b;
                    }
                }
                for &(u, v) in &links {
                    let (a, b) = (root(&mut components, u), root(&mut components, v));
                    components[a] = b;
                }
                let first = root(&mut components, 0);
                if (1..graph.n).any(|v| root(&mut components, v) != first) {
                    return Err("dynamics 1-interval requires a connected underlying graph".into());
                }
                Ok(Self::Interval { removable, seed })
            }
            _ => Err("dynamics: use static, 1-interval[:seed], or temporal with an edge schedule".into()),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::Scheduled(_) => "temporal",
            Self::Interval { .. } => "1-interval",
        }
    }

    pub fn available(&self, edge: usize, round: u64) -> bool {
        match self {
            Self::Static => true,
            Self::Scheduled(active) => active[edge].map_or(true, |(period, phase)| round % period == phase),
            Self::Interval { removable, seed } => {
                if removable.is_empty() || round % 2 == 1 {
                    return true;
                }
                let slot = match seed {
                    None => ((round / 2) % removable.len() as u64) as usize,
                    Some(seed) => {
                        // Derive each round independently so all port lookups see the same graph.
                        let mut rng = Mulberry32(seed.wrapping_add((round / 2) as u32).wrapping_mul(0x9E37_79B9));
                        (rng.next() * removable.len() as f64) as usize
                    }
                };
                removable[slot] != edge
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{self, LayoutHint};

    #[test]
    fn schedule_validates_phase_edges_and_duplicates() {
        let g = graph::from_edge_list(3, &[(0, 1), (1, 2)], LayoutHint::Line, None, 0);
        for bad in ["0-1:0:0", "0-1:3:3", "0-2:2:0", "0-1:2:0,1-0:2:1"] {
            assert!(Dynamics::parse(&g, None, &[bad.into()]).is_err(), "{bad}");
        }
        let d = Dynamics::parse(&g, Some("temporal"), &["0-1:3:1".into()]).unwrap();
        assert!(!d.available(0, 0));
        assert!(d.available(0, 1));
        assert!(d.available(0, 4));
        assert!(d.available(1, 0));
    }

    #[test]
    fn interval_retains_connected_backbone_at_every_tick() {
        let links = [(0, 1), (0, 2), (1, 2), (1, 3), (2, 3)];
        let g = graph::from_edge_list(4, &links, LayoutHint::Line, None, 0);
        let d = Dynamics::parse(&g, Some("1-interval"), &[]).unwrap();
        for tick in 0..12 {
            assert!(d.available(0, tick) && d.available(1, tick) && d.available(3, tick));
            assert_eq!((0..links.len()).filter(|&i| !d.available(i, tick)).count(), usize::from(tick % 2 == 0));
        }
    }

    #[test]
    fn interval_removes_only_one_edge_even_with_shared_endpoints() {
        let g = graph::build("custom", &[("n".into(), 3)],
            "0.0-1.0,0.1-1.1,0.2->1.2,0.3-2.0,1.3-2.1").unwrap();
        let d = Dynamics::parse(&g, Some("1-interval"), &[]).unwrap();
        assert_eq!((0..5).filter(|&edge| !d.available(edge, 0)).collect::<Vec<_>>(), [1]);
        assert_eq!(g.adj[0].iter().map(|half| half.edge).collect::<Vec<_>>(), [0, 1, 2, 3]);
    }

    #[test]
    fn seeded_interval_schedules_are_reproducible_and_preserve_connectivity() {
        let links: Vec<_> = (0..6).flat_map(|u| (u + 1..6).map(move |v| (u, v))).collect();
        let g = graph::from_edge_list(6, &links, LayoutHint::Line, None, 0);
        let schedule = |seed: u32| {
            let d = Dynamics::parse(&g, Some(&format!("1-interval:{seed}")), &[]).unwrap();
            (0..32).map(|round| {
                let mut components: Vec<_> = (0..g.n).collect();
                let mut missing = Vec::new();
                for (i, &(u, v)) in links.iter().enumerate() {
                    if d.available(i, round) {
                        let (a, b) = (root(&mut components, u), root(&mut components, v));
                        components[a] = b;
                    } else {
                        missing.push(i);
                    }
                }
                let first = root(&mut components, 0);
                assert!((1..g.n).all(|u| root(&mut components, u) == first));
                assert_eq!(missing.len(), usize::from(round % 2 == 0));
                missing
            }).collect::<Vec<_>>()
        };
        assert_eq!(schedule(123), schedule(123));
        assert_ne!(schedule(123), schedule(456));
    }

}
