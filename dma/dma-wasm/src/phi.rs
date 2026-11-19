//! The transition function Φ and the strategy presets (ported from
//! `dma-simulator/js/strategies.js`).
//!
//! Φ maps the input `(p, d, b)` — entry port, degree, whether the vertex is
//! empty (`e`) or full (`f`) — to an output `(p', a)`: an exit port and an
//! action `a ∈ {abstain, drop, pick}`.  The very first input `(⊥, ξ)` is
//! answered by `start`.

use crate::graph::{param, Param};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Abstain,
    Drop,
    Pick,
}

impl Act {
    pub fn name(self) -> &'static str {
        match self {
            Act::Abstain => "abstain",
            Act::Drop => "drop",
            Act::Pick => "pick",
        }
    }
    pub fn parse(s: &str) -> Option<Act> {
        match s {
            "abstain" | "a" => Some(Act::Abstain),
            "drop" | "d" => Some(Act::Drop),
            "pick" | "p" => Some(Act::Pick),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Op {
    pub act: Act,
    /// May be out of range: the simulator then halts with "Invalid port".
    pub port: i64,
}

/// Key `(d, p, full)`.
pub type Key = (usize, usize, bool);

#[derive(Clone, Debug, PartialEq)]
pub struct Phi {
    pub start: Op,
    pub trans: BTreeMap<Key, Op>,
}

pub struct Strategy {
    pub key: &'static str,
    pub label: &'static str,
    pub params: &'static [Param],
}

const PRIORITY_PARAMS: &[Param] = &[
    Param { key: "delta", label: "Special degree δ", default: 3, min: Some(2), max: None },
    Param { key: "p", label: "Entry port p", default: 0, min: Some(0), max: None },
    Param { key: "q", label: "Exit port q", default: 1, min: Some(0), max: None },
];

pub const STRATEGIES: &[Strategy] = &[
    Strategy { key: "basic", label: "Basic walk (no pebbles)", params: &[] },
    Strategy { key: "basicPebble", label: "Basic walk with pebbles", params: &[] },
    Strategy { key: "priority", label: "Priority walk σ(δ,p,q)", params: PRIORITY_PARAMS },
    Strategy { key: "priorityPebble", label: "Priority walk with pebbles", params: PRIORITY_PARAMS },
];

pub fn build(strategy: &str, degrees: &[usize], given: &[(String, i64)]) -> Result<Phi, String> {
    let s = STRATEGIES.iter().find(|s| s.key == strategy).ok_or_else(|| format!("unknown strategy {}", strategy))?;
    let g = |k: &str| param(s.params, given, k) as usize;
    Ok(match strategy {
        "basic" => basic_walk(degrees, false),
        "basicPebble" => basic_walk(degrees, true),
        "priority" => priority_walk(degrees, g("delta"), g("p"), g("q"), false),
        "priorityPebble" => priority_walk(degrees, g("delta"), g("p"), g("q"), true),
        _ => unreachable!(),
    })
}

/// Every entry of the degrees present: `(abstain, (p+1) mod d)` unless
/// pebbles are in play, when an empty vertex is answered by dropping a
/// pebble and going back.
pub fn basic_walk(degrees: &[usize], pebbles: bool) -> Phi {
    let mut trans = BTreeMap::new();
    for &d in degrees {
        for p in 0..d {
            let next = ((p + 1) % d) as i64;
            trans.insert((d, p, false), if pebbles { Op { act: Act::Drop, port: p as i64 } } else { Op { act: Act::Abstain, port: next } });
            trans.insert((d, p, true), Op { act: Act::Abstain, port: next });
        }
    }
    Phi { start: Op { act: if pebbles { Act::Drop } else { Act::Abstain }, port: 0 }, trans }
}

/// σ_(δ,p,q): the +1 cycle, except that entering by p continues at p+1 and
/// q is visited last: the cycle (p, p+1, …, q−1, q+1, …, p−1, q).
pub fn priority_walk(degrees: &[usize], delta: usize, p0: usize, q0: usize, pebbles: bool) -> Phi {
    let mut phi = basic_walk(degrees, pebbles);
    if !degrees.contains(&delta) || p0 >= delta || q0 >= delta || p0 == q0 {
        return phi;
    }
    let cycle = priority_cycle(delta, p0, q0);
    let mut sigma = vec![0usize; delta];
    for i in 0..cycle.len() {
        sigma[cycle[i]] = cycle[(i + 1) % cycle.len()];
    }
    for p in 0..delta {
        phi.trans.insert((delta, p, true), Op { act: Act::Abstain, port: sigma[p] as i64 });
        let empty = if pebbles { Op { act: Act::Drop, port: p as i64 } } else { Op { act: Act::Abstain, port: sigma[p] as i64 } };
        phi.trans.insert((delta, p, false), empty);
    }
    phi
}

pub fn priority_cycle(d: usize, p: usize, q: usize) -> Vec<usize> {
    let mut c = Vec::with_capacity(d);
    let mut x = p;
    loop {
        if x != q {
            c.push(x);
        }
        x = (x + 1) % d;
        if x == p {
            break;
        }
    }
    c.push(q);
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_visits_q_last() {
        assert_eq!(priority_cycle(4, 0, 1), vec![0, 2, 3, 1]);
        assert_eq!(priority_cycle(3, 2, 0), vec![2, 1, 0]);
    }

    #[test]
    fn priority_entries() {
        let phi = priority_walk(&[1, 3], 3, 0, 1, true);
        // σ = (0 2 1): 0→2, 2→1, 1→0
        assert_eq!(phi.trans[&(3, 0, true)], Op { act: Act::Abstain, port: 2 });
        assert_eq!(phi.trans[&(3, 2, true)], Op { act: Act::Abstain, port: 1 });
        assert_eq!(phi.trans[&(3, 1, true)], Op { act: Act::Abstain, port: 0 });
        assert_eq!(phi.trans[&(3, 1, false)], Op { act: Act::Drop, port: 1 });
        assert_eq!(phi.trans[&(1, 0, false)], Op { act: Act::Drop, port: 0 });
        // a δ that is not present leaves the basic walk
        assert_eq!(priority_walk(&[2], 3, 0, 1, false), basic_walk(&[2], false));
    }
}
