//! Explicit timing for two-agent runs. Synchronous actions share a read snapshot.
//! In asynchronous a2c4, the adversary chooses which role of a planned joint
//! action executes first. The other role then executes its saved observation.

use super::*;
use fair_cycles::{progress, MIRROR};
use std::hash::Hash;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Pending {
    snapshot: Pos2,
    agent: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct State {
    pos: Pos2,
    pending: Option<Pending>,
    countdown: Option<u64>,
    crashed: Option<u8>,
}

#[derive(Clone, Copy)]
struct Schedule {
    model: Model,
    timing: Timing,
    fault: FaultModel,
    board_bits: u8,
}

impl Schedule {
    fn root(self, g: &Graph) -> State {
        let countdown = match self.fault {
            FaultModel::Crash { step, .. } => Some(step),
            _ => None,
        };
        let mut state = State { pos: root(g), pending: None, countdown, crashed: None };
        self.crash(&mut state);
        state
    }

    fn crash(self, state: &mut State) {
        if state.countdown != Some(0) {
            return;
        }
        state.countdown = None;
        if let FaultModel::Crash { agent, .. } = self.fault {
            if !state.pos.stopped(agent) {
                state.crashed = Some(agent);
                stop(&mut state.pos, agent);
                if state.pending.is_some_and(|p| p.agent == agent) {
                    state.pending = None;
                }
            }
        }
    }

    fn byzantine(self) -> Option<u8> {
        match self.fault {
            FaultModel::Byzantine { agent, .. } => Some(agent),
            _ => None,
        }
    }

    fn over(self, s: &State) -> bool {
        (0..2).all(|id| Some(id) == self.byzantine() || s.pos.stopped(id))
    }

    fn won(self, g: &Graph, s: &State) -> bool {
        self.over(s) && s.pos.vis == g.full()
            && (0..2).all(|id| Some(id) == s.crashed.or(self.byzantine()) || s.pos.at(id) == g.s)
    }

    fn choices(self, g: &Graph, p: &Pos2, agent: u8, joint: Option<&super::super::joint::Joint>, exact: bool) -> Result<Vec<Step2>, Obs2> {
        if p.stopped(agent) {
            return Ok(vec![]);
        }
        if let FaultModel::Byzantine { agent: bad, seed } = self.fault {
            if agent == bad {
                let options: Vec<_> = g.neighbours(p.at(agent)).collect();
                let o = observe(g, p.chi, p.at(agent), p.at(1 - agent));
                let step = |paint, next| {
                    let act = Action { paint, target: BYZANTINE };
                    let mut step = step_from(g, p, agent, &o, act, 0, next, self.model.need());
                    step.options.clone_from(&options);
                    step
                };
                if exact {
                    return Ok((0..self.model.need()).flat_map(|paint| {
                        std::iter::once(None).chain(options.iter().copied().map(Some)).map(move |next| step(paint, next))
                    }).collect());
                }
                let mut hasher = Fx::default();
                (seed, p, agent).hash(&mut hasher);
                let value = hasher.finish();
                let next = options.get((value % (options.len() as u64 + 1)) as usize).copied();
                let paint = ((value >> 32) % u64::from(self.model.need())) as u8;
                return Ok(vec![step(paint, next)]);
            }
        }
        if self.model == Model::Joint {
            let Some(j) = joint else { return Ok(vec![]) };
            let Some(role) = j.roles.iter().find(|r| r.agent == agent) else { return Ok(vec![]) };
            if role.options.is_empty() && !matches!(role.act.target, STOP | STAY) {
                return Ok(vec![]);
            }
            return Ok(with_destinations(Step2 {
                agent,
                cur: role.cur,
                other: role.other,
                row: role.row.clone(),
                act: role.act,
                rule: j.id,
                options: role.options.clone(),
                next: None,
                paints: role.paints,
                second: None,
            }));
        }
        Ok(match act_of(g, p, agent, self.model)? {
            Act2::Acts(o, act, id) => with_destinations(step_from(g, p, agent, &o, act, id, None, self.model.need())),
            _ => vec![],
        })
    }

    fn transitions(self, g: &Graph, s: &State, exact: bool) -> Result<Vec<(Step2, State, u8)>, Obs2> {
        if self.over(s) {
            return Ok(vec![]);
        }
        let snapshot = s.pending.map_or(s.pos, |p| p.snapshot);
        let joint = (self.model == Model::Joint).then(|| super::super::joint::joint_of(g, &snapshot)).flatten();
        let emit = |first: &Step2, second: Option<&Step2>, pending, credit| {
            let mut next = *s;
            next.pending = pending;
            self.apply(&mut next, first);
            if let Some(role) = second {
                self.apply(&mut next, role);
            }
            next.countdown = next.countdown.map(|t| t - 1);
            if !self.over(&next) {
                self.crash(&mut next);
            }
            let mut step = first.clone();
            step.second = second.cloned().map(Box::new);
            (step, next, credit)
        };
        if let Some(pending) = s.pending {
            let choices = self.choices(g, &snapshot, pending.agent, joint.as_ref(), exact)?;
            return Ok(choices.iter().map(|step| emit(step, None, None, progress(1 << step.agent, 1 << step.agent))).collect());
        }
        let a = self.choices(g, &snapshot, 0, joint.as_ref(), exact)?;
        let b = self.choices(g, &snapshot, 1, joint.as_ref(), exact)?;
        if self.model == Model::Joint
            && joint.as_ref().is_some_and(|j| j.blocked)
            && s.crashed.is_none()
            && !matches!(self.fault, FaultModel::Byzantine { .. })
        {
            return Ok(vec![]);
        }
        let mut transitions = Vec::new();
        if self.timing == Timing::Sync && !a.is_empty() && !b.is_empty() {
            for first in &a {
                for second in &b {
                    transitions.push(emit(first, Some(second), None, 3));
                }
            }
        } else {
            // At a symmetric position, exchanging both agent labels gives
            // the omitted transition. Joint roles must also have equal actions.
            let symmetric = exact && matches!(self.fault, FaultModel::None)
                && self.model.identical() && s.pos.together() && !a.is_empty() && !b.is_empty()
                && a[0].act == b[0].act && a[0].paints == b[0].paints && a[0].options == b[0].options;
            let honest = self.byzantine().map_or(3, |id| 3 & !(1 << id));
            let enabled = (u8::from(!a.is_empty()) | (u8::from(!b.is_empty()) << 1)) & honest;
            for (choices, other) in [(&a, &b), (&b, &a)] {
                for step in choices {
                    if symmetric && step.agent == 1 {
                        continue;
                    }
                    let pending = (self.model == Model::Joint && self.byzantine().is_none() && !other.is_empty()).then_some(Pending { snapshot, agent: 1 - step.agent });
                    // Interleaved identical rules can service both labels by
                    // alternating mirror-image traversals of the walk. Joint
                    // actions service their second role in the pending step.
                    let credit = if symmetric && self.model != Model::Joint {
                        progress(enabled, 3) | MIRROR
                    } else {
                        progress(enabled, (1 << step.agent) & honest)
                    };
                    transitions.push(emit(step, None, pending, credit));
                }
            }
        }
        Ok(transitions)
    }

    fn apply(self, state: &mut State, step: &Step2) {
        apply_step(&mut state.pos, step, Some(step.agent) != self.byzantine());
    }

    fn trace(self, state: State, steps: Vec<Step2>, repeat_at: Option<usize>, stuck: bool) -> Trace2 {
        // Built-in rules never read the whiteboard. Replaying the selected
        // witness gives its board without making board values search state.
        let board = (self.board_bits > 0).then(|| {
            let mut values = [0u16; MAXN];
            let max = u16::MAX >> (16 - self.board_bits);
            for step in &steps {
                for role in std::iter::once(step).chain(step.second.as_deref()) {
                    let value = &mut values[role.cur as usize];
                    *value = value.saturating_add(1).min(max);
                }
            }
            (self.board_bits, values)
        });
        Trace2 { steps, repeat_at, stuck, end: state.pos, crashed: state.crashed, byzantine: self.byzantine(), board }
    }

    fn exact(self, g: &Graph, cap: usize) -> Outcome2 {
        exact_game_with(
            cap,
            self.model,
            self.root(g),
            |s| s.pos,
            |s| self.over(s),
            |s| self.won(g, s),
            self.timing == Timing::Async,
            |s| Ok(self.transitions(g, s, true)?.into_iter().map(|(_, next, credit)| (next, credit)).collect()),
            |chain, mut repeat_at, cycle_edges| {
                let end = *chain.last().unwrap();
                let mut symmetric_at = None;
                let mut steps: Vec<_> = chain.windows(2).enumerate().map(|(i, pair)| {
                    let mut transitions = self.transitions(g, &pair[0], true).unwrap().into_iter();
                    let cycle_index = repeat_at.and_then(|start| i.checked_sub(start));
                    let (step, _, credit) = match cycle_index.and_then(|k| cycle_edges.get(k)) {
                        Some(&edge) => transitions.nth(edge),
                        None => transitions.find(|(_, next, _)| *next == pair[1]),
                    }.unwrap();
                    if cycle_index.is_some() && credit & MIRROR != 0 {
                        symmetric_at = Some(i);
                    }
                    step
                }).collect();
                let mut end = end;
                if let Some(i) = symmetric_at {
                    let start = repeat_at.unwrap();
                    let cycle: Vec<_> = steps[i..].iter().chain(&steps[start..i]).cloned().collect();
                    steps.truncate(i);
                    steps.extend(cycle.iter().cloned());
                    steps.extend(cycle.into_iter().map(|mut step| {
                        step.agent = 1 - step.agent;
                        step
                    }));
                    repeat_at = Some(i);
                    end = chain[i];
                }
                let stuck = !self.over(&end) && repeat_at.is_none() && matches!(self.transitions(g, &end, true), Ok(v) if v.is_empty());
                self.trace(end, steps, repeat_at, stuck)
            },
        )
    }

    fn play(self, g: &Graph, pref: &[u8], budget: usize) -> Outcome2 {
        let mut state = self.root(g);
        let mut steps = Vec::new();
        let mut seen: Map<(State, u8), usize> = Map::default();
        let mut first = 0u8;
        let method = play_method(pref);
        let rank = |step: &Step2| step.next.map_or(usize::MAX, |v| pref.iter().position(|&p| p == v).unwrap_or(usize::MAX - 1));
        loop {
            let trace = |steps, repeat_at, stuck| self.trace(state, steps, repeat_at, stuck);
            if self.over(&state) {
                return if self.won(g, &state) {
                    Outcome2::Explores { positions: 0, trace: trace(steps, None, false) }
                } else {
                    Outcome2::Fails { positions: 0, method, trace: trace(steps, None, false) }
                };
            }
            if steps.len() >= budget {
                return Outcome2::Unfinished { trace: trace(steps, None, false) };
            }
            if let Some(repeat) = seen.insert((state, first), steps.len()) {
                return Outcome2::Fails { positions: 0, method, trace: trace(steps, Some(repeat), false) };
            }
            let choices = match self.transitions(g, &state, false) {
                Ok(v) => v,
                Err(row) => return Outcome2::Undefined { row: row.text(self.model.need()), path: trace(steps, None, false) },
            };
            let choice = choices.into_iter().min_by_key(|(step, _, _)| (step.agent != first, rank(step), step.second.as_deref().map(&rank)));
            let Some((step, next, _)) = choice else {
                return Outcome2::Fails { positions: 0, method, trace: trace(steps, None, true) };
            };
            first = 1 - step.agent;
            steps.push(step);
            state = next;
        }
    }
}

fn with_destinations(mut step: Step2) -> Vec<Step2> {
    if step.options.is_empty() {
        return vec![step];
    }
    let mut choices = Vec::new();
    for i in 0..step.options.len() {
        step.next = Some(step.options[i]);
        choices.push(step.clone());
    }
    choices
}

fn stop(pos: &mut Pos2, agent: u8) {
    if agent == 0 {
        pos.ta = true;
    } else {
        pos.tb = true;
    }
}

fn apply_step(pos: &mut Pos2, step: &Step2, honest: bool) {
    if step.paints {
        pos.chi = paint(pos.chi, step.cur, step.act.paint);
    }
    if step.act.target == STOP {
        stop(pos, step.agent);
    }
    if let Some(to) = step.next {
        if step.agent == 0 {
            pos.a = to;
        } else {
            pos.b = to;
        }
        if honest {
            pos.vis |= 1 << to;
        }
    }
}

pub(super) fn handle(g: &Graph, r: &Request, m: Model) -> String {
    if let Some(token) = r.bad_prefer.first() {
        return err(&format!("prefer: bad vertex {}", token));
    }
    if let Some(bad) = r.prefer.iter().find(|&&v| v >= g.n) {
        return err(&format!("prefer: vertex {} is not in the graph (0..{})", bad, g.n - 1));
    }
    let schedule = Schedule {
        model: m,
        timing: r.timing.unwrap_or(if m == Model::Joint { Timing::Sync } else { Timing::Async }),
        fault: r.faults.unwrap_or(FaultModel::None),
        board_bits: r.whiteboard,
    };
    let outcome = match r.cmd.as_str() {
        "exact" => schedule.exact(g, r.cap.clamp(1_000, 12_000_000)),
        "play" => schedule.play(g, &r.prefer, r.budget.clamp(10, 5_000_000)),
        _ => unreachable!(),
    };
    let fault = match schedule.fault {
        FaultModel::None => "\"none\"".to_string(),
        FaultModel::Crash { agent, step } => format!("{{\"type\":\"crash\",\"agent\":{agent},\"step\":{step}}}"),
        FaultModel::Byzantine { agent, seed } => format!("{{\"type\":\"byzantine\",\"agent\":{agent},\"seed\":{seed}}}"),
    };
    let mut json = outcome_json2(g, &outcome);
    json.pop();
    json.push_str(&format!(",\"timing\":\"{}\",\"faults\":{fault}}}", schedule.timing.name()));
    json
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asynchronous_joint_game_branches_on_role_order() {
        let g = Graph::parse("2 0 0-1").unwrap();
        let schedule = Schedule { model: Model::Joint, timing: Timing::Async, fault: FaultModel::None, board_bits: 0 };
        let actions = schedule.transitions(&g, &schedule.root(&g), false).unwrap();
        assert_eq!(actions.iter().map(|(step, _, _)| step.agent).collect::<Vec<_>>(), [0, 1]);
        for (step, state, _) in actions {
            let next = schedule.transitions(&g, &state, false).unwrap();
            assert_eq!(next.len(), 1);
            assert_eq!(next[0].0.agent, 1 - step.agent);
            assert!(next[0].1.pending.is_none());
        }
    }

    #[test]
    fn crash_cancels_a_pending_role_and_freezes_its_position() {
        let g = Graph::parse("2 0 0-1").unwrap();
        let schedule = Schedule { model: Model::Joint, timing: Timing::Async, fault: FaultModel::Crash { agent: 1, step: 1 }, board_bits: 1 };
        let actions = schedule.transitions(&g, &schedule.root(&g), false).unwrap();
        let (_, state, _) = &actions[0];
        assert_eq!(state.crashed, Some(1));
        assert_eq!(state.pos.b, 0);
        assert!(state.pending.is_none());
        assert_eq!(schedule.trace(*state, vec![actions[0].0.clone()], None, false).board.unwrap().1[..2], [1, 0]);
        assert!(schedule.transitions(&g, state, false).unwrap().iter().all(|(s, q, _)| s.agent == 0 && q.pos.b == 0));
    }

    #[test]
    fn byzantine_moves_are_seeded_and_can_only_use_outgoing_arcs() {
        let g = Graph::parse("3 1 0->1,1->2").unwrap();
        let schedule =
            Schedule { model: Model::Joint, timing: Timing::Async, fault: FaultModel::Byzantine { agent: 0, seed: 5 }, board_bits: 0 };
        let state = schedule.root(&g);
        let step = &schedule.choices(&g, &state.pos, 0, None, false).unwrap()[0];
        assert_eq!(step.act.target, BYZANTINE);
        assert_eq!(step.options, [2]);
        assert!(matches!(step.next, None | Some(2)));
    }

    #[test]
    fn byzantine_actions_never_supply_honest_coverage() {
        let g = Graph::parse("2 0 0-1").unwrap();
        let schedule = Schedule { model: Model::Joint, timing: Timing::Async,
            fault: FaultModel::Byzantine { agent: 0, seed: 7 }, board_bits: 0 };
        let mut state = schedule.root(&g);
        let choices = schedule.choices(&g, &state.pos, 0, None, true).unwrap();
        assert_eq!(choices.len(), 2 * usize::from(Model::Joint.need()));
        for colour in 0..Model::Joint.need() {
            assert!(choices.iter().any(|s| s.act.paint == colour && s.next.is_none()));
            assert!(choices.iter().any(|s| s.act.paint == colour && s.next == Some(1)));
        }
        schedule.apply(&mut state, choices.iter().find(|s| s.next == Some(1)).unwrap());
        stop(&mut state.pos, 1);
        assert!(schedule.over(&state));
        assert!(!schedule.won(&g, &state));
        assert_eq!(state.pos.vis, 1);
        state.pos.vis = g.full();
        assert!(schedule.won(&g, &state));
        assert!(!state.pos.stopped(0));
    }

    #[test]
    fn exact_byzantine_verdict_is_adversarial_and_seed_independent() {
        let full = Graph::parse("1 0").unwrap();
        let path = Graph::parse("2 0 0-1").unwrap();
        for seed in [0, 7, 271] {
            let schedule = Schedule { model: Model::Joint, timing: Timing::Async,
                fault: FaultModel::Byzantine { agent: 0, seed }, board_bits: 0 };
            assert!(matches!(schedule.exact(&full, 1000), Outcome2::Explores { .. }));
            assert!(matches!(schedule.exact(&path, 1000), Outcome2::Fails { .. }));
        }
    }

    #[test]
    fn unused_board_bits_preserve_async_state_count_and_symmetry() {
        let g = Graph::parse("2 0 0-1").unwrap();
        let mut schedule = Schedule { model: Model::Turns, timing: Timing::Async, fault: FaultModel::None, board_bits: 0 };
        let steps = schedule.transitions(&g, &schedule.root(&g), true).unwrap();
        assert!(steps.iter().all(|(step, _, _)| step.agent == 0));
        assert!(!steps.is_empty());
        let Outcome2::Explores { positions, .. } = schedule.exact(&g, 1000) else { panic!("path should be explored") };
        schedule.board_bits = 16;
        let Outcome2::Explores { positions: with_board, trace } = schedule.exact(&g, 1000) else { panic!("unused board must preserve the verdict") };
        assert_eq!(with_board, positions);
        assert!(trace.board.unwrap().1[..2].iter().all(|&value| value > 0));
    }

}
