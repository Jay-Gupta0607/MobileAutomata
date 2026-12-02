//! Fair async lassos. Any honest agent enabled on the repeated walk must
//! also act on the walk. Agent masks use the low two bits.

use super::Map;

const AGENTS: u8 = 0b11;
pub(super) const MIRROR: u8 = 1 << 4;

pub(super) fn progress(enabled: u8, acted: u8) -> u8 {
    (enabled << 2) | acted
}

pub(super) fn find(
    starts: &[u32], edges: &[u32], credit: &[u8], reverse_starts: &[u32], reverse: &[u32],
) -> Option<Vec<(u32, usize)>> {
    // Guess the set of honest agents that act on the cycle. Exclude states
    // that enable anyone outside that set, then look for a component that
    // services all agents in the set. Prefixes may pass through any state.
    [3, 1, 2, 0].into_iter().find_map(|required| {
        let allowed: Vec<_> = starts.windows(2).map(|range| {
            range[0] == range[1] || (credit[range[0] as usize] >> 2) & AGENTS & !required == 0
        }).collect();
        find_within(starts, edges, credit, reverse_starts, reverse, &allowed, required)
    })
}

fn find_within(
    starts: &[u32], edges: &[u32], credit: &[u8], reverse_starts: &[u32], reverse: &[u32],
    allowed: &[bool], required: u8,
) -> Option<Vec<(u32, usize)>> {
    let n = starts.len() - 1;
    let outgoing = |v: u32| starts[v as usize] as usize..starts[v as usize + 1] as usize;
    let mut seen = vec![false; n];
    let mut finished = Vec::with_capacity(n);
    let mut dfs = Vec::new();
    for v in 0..n as u32 {
        if !allowed[v as usize] || seen[v as usize] {
            continue;
        }
        seen[v as usize] = true;
        dfs.push((v, outgoing(v)));
        while let Some((u, cursor)) = dfs.last_mut() {
            if let Some(e) = cursor.next() {
                let w = edges[e];
                if allowed[w as usize] && !std::mem::replace(&mut seen[w as usize], true) {
                    dfs.push((w, outgoing(w)));
                }
            } else {
                finished.push(*u);
                dfs.pop();
            }
        }
    }

    // Kosaraju's reverse sweep. Visit one component at a time and retain a
    // witness edge for each fairness obligation.
    let mut component = vec![u32::MAX; n];
    let mut members = Vec::new();
    for root in finished.into_iter().rev() {
        if component[root as usize] != u32::MAX {
            continue;
        }
        members.clear();
        members.push(root);
        component[root as usize] = root;
        let mut head = 0;
        while head < members.len() {
            let v = members[head] as usize;
            head += 1;
            for &u in &reverse[reverse_starts[v] as usize..reverse_starts[v + 1] as usize] {
                if allowed[u as usize] && component[u as usize] == u32::MAX {
                    component[u as usize] = root;
                    members.push(u);
                }
            }
        }
        let mut witness = [None; 2];
        for &u in &members {
            for e in outgoing(u) {
                let v = edges[e];
                if component[v as usize] != root {
                    continue;
                }
                // Missing obligations can use any internal edge to witness a cycle.
                for (bit, edge) in witness.iter_mut().enumerate() {
                    if (credit[e] | !required) & (1 << bit) != 0 {
                        edge.get_or_insert((u, e));
                    }
                }
                if let [Some(first), Some(second)] = witness {
                    let mut cycle = vec![first];
                    if first != second {
                        cycle.extend(path(edges[first.1], second.0, root, &component, starts, edges));
                        cycle.push(second);
                    }
                    cycle.extend(path(edges[cycle.last().unwrap().1], first.0, root, &component, starts, edges));
                    return Some(cycle);
                }
            }
        }
    }
    None
}

fn path(from: u32, to: u32, root: u32, component: &[u32], starts: &[u32], edges: &[u32]) -> Vec<(u32, usize)> {
    let mut parent = Map::default();
    parent.insert(from, (from, 0));
    let mut pending = vec![from];
    let mut head = 0;
    while !parent.contains_key(&to) {
        let u = pending[head];
        head += 1;
        for edge in starts[u as usize] as usize..starts[u as usize + 1] as usize {
            let v = edges[edge];
            if component[v as usize] == root && !parent.contains_key(&v) {
                parent.insert(v, (u, edge));
                pending.push(v);
            }
        }
    }
    let mut chain = Vec::new();
    let mut at = to;
    while at != from {
        let edge = parent[&at];
        chain.push(edge);
        at = edge.0;
    }
    chain.reverse();
    chain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starvation_is_not_a_fair_cycle_even_with_a_fair_exit() {
        // Agent 0 can loop, or agent 1 can exit. Only the loop is recurrent.
        assert_eq!(find(&[0, 2, 2], &[0, 1], &[progress(3, 1), progress(3, 2)], &[0, 1, 2], &[0, 0]), None);
    }

    #[test]
    fn a_fair_witness_can_join_two_cycles_in_one_component() {
        let walk = find(&[0, 2, 3, 4], &[1, 2, 0, 0], &[progress(3, 1), progress(3, 2), progress(0, 0), progress(0, 0)], &[0, 2, 3, 4], &[1, 2, 0, 0]).unwrap();
        assert_eq!(walk, [(0, 0), (1, 2), (0, 1), (2, 3)]);
    }

    #[test]
    fn intermittent_enablement_requires_activation() {
        let starts = [0, 2, 3, 3];
        let edges = [1, 2, 0];
        let reverse_starts = [0, 1, 2, 3];
        let reverse = [1, 0, 0];
        let credit = [progress(3, 1), progress(3, 2), progress(1, 1)];
        assert_eq!(find(&starts, &edges, &credit, &reverse_starts, &reverse), None);

        let credit = [progress(1, 1), progress(1, 0), progress(1, 1)];
        assert!(find(&starts, &edges, &credit, &reverse_starts, &reverse).is_some());
    }

}
