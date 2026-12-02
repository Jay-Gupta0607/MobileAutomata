//! Availability is sampled at the zero-based activation index. Port labels stay fixed.

use crate::graph::Graph;
use std::collections::{BTreeMap, BTreeSet};

type Link = (usize, usize);

#[derive(Clone, Debug, Default)]
pub enum Dynamics {
    #[default]
    Static,
    Scheduled(BTreeMap<Link, (u64, u64)>),
    Interval(Vec<Link>),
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
                Ok(Self::Scheduled(active))
            }
            "1-interval" if schedules.is_empty() => {
                // Preserve a spanning forest of bidirectional links and keep every directed
                // edge. Removing another bidirectional link preserves all directed paths.
                let undirected: BTreeSet<Link> = graph.edges.iter().filter(|e| !e.directed).map(|e| link(e.u, e.v)).collect();
                let mut components: Vec<_> = (0..graph.n).collect();
                let mut removable = Vec::new();
                for (u, v) in undirected {
                    let (a, b) = (root(&mut components, u), root(&mut components, v));
                    if a == b {
                        removable.push((u, v));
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
                Ok(Self::Interval(removable))
            }
            _ => Err("dynamics: use static, 1-interval, or temporal with an edge schedule".into()),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::Scheduled(_) => "temporal",
            Self::Interval(_) => "1-interval",
        }
    }

    pub fn available(&self, u: usize, v: usize, step: u64) -> bool {
        let edge = link(u, v);
        match self {
            Self::Static => true,
            Self::Scheduled(active) => active.get(&edge).map_or(true, |&(period, phase)| step % period == phase),
            Self::Interval(removable) => {
                // Alternate an absent cycle edge with the full graph.
                removable.is_empty() || step % 2 == 1 || removable[((step / 2) % removable.len() as u64) as usize] != edge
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
        assert!(!d.available(1, 0, 0));
        assert!(d.available(1, 0, 1));
        assert!(d.available(1, 0, 4));
        assert!(d.available(1, 2, 0));
    }

    #[test]
    fn interval_retains_connected_backbone_at_every_tick() {
        let links = [(0, 1), (0, 2), (1, 2), (1, 3), (2, 3)];
        let g = graph::from_edge_list(4, &links, LayoutHint::Line, None, 0);
        let d = Dynamics::parse(&g, Some("1-interval"), &[]).unwrap();
        for tick in 0..12 {
            assert!(d.available(0, 1, tick) && d.available(0, 2, tick) && d.available(1, 3, tick));
            assert_eq!(links.iter().filter(|&&(u, v)| !d.available(u, v, tick)).count(), usize::from(tick % 2 == 0));
        }
    }
}
