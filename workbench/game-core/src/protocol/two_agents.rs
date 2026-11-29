//! The protocol for two agents (`agents 2`): their answers in JSON.

use super::*;
use crate::two::*;

// ------------------------------------------------------------------ JSON
pub(crate) fn target_json2(t: u8) -> String {
    match t {
        STAY => "-1".into(),
        STOP => "-2".into(),
        WAIT => "-3".into(),
        PARTNER => "-4".into(),
        c => c.to_string(),
    }
}

/// One step as JSON.  A step of the turn-taking rule has the keys below; a joint step adds `"paints":false` when its
/// first role does not repaint, and `"second"`, the second role in the same keys.
pub(crate) fn step_json2(s: &Step2) -> String {
    format!(
        "{{\"agent\":{},\"cur\":{},\"other\":{},\"row\":{},\"paint\":{},\"target\":{},\"options\":{},\"next\":{},\"rule\":{}{}{}}}",
        s.agent,
        s.cur,
        s.other,
        js(&s.row),
        s.act.paint,
        target_json2(s.act.target),
        list(&s.options),
        s.next.map_or("null".to_string(), |u| u.to_string()),
        s.rule,
        if s.paints { "" } else { ",\"paints\":false" },
        s.second.as_ref().map_or(String::new(), |t| format!(",\"second\":{}", step_json2(t)))
    )
}

pub(crate) fn trace_json2(g: &Graph, t: &Trace2) -> String {
    let steps: Vec<String> = t.steps.iter().map(step_json2).collect();
    let stopped_at = if over(&t.end) && t.end.a == t.end.b { t.end.a.to_string() } else { "null".to_string() };
    format!(
        "{{\"repeat_at\":{},\"unvisited\":{},\"stopped_at\":{},\"stuck\":{},\"agents\":[{},{}],\"steps\":[{}]}}",
        t.repeat_at.map_or("null".to_string(), |r| r.to_string()),
        mask_list(g.full() & !t.end.vis),
        stopped_at,
        t.stuck,
        t.end.a,
        t.end.b,
        steps.join(",")
    )
}

/// Why a play ended badly: `never_stops`, `stopped_early`, `stopped_off_start`, or `stuck` (neither agent can act).
pub(crate) fn fail_reason2(g: &Graph, t: &Trace2) -> &'static str {
    let e = &t.end;
    if over(e) {
        if e.vis != g.full() {
            "stopped_early"
        } else {
            "stopped_off_start"
        }
    } else if t.stuck {
        "stuck"
    } else {
        "never_stops"
    }
}

pub(crate) fn indicators2(g: &Graph, t: &Trace2) -> String {
    let e = &t.end;
    format!("{{\"visited_all\":{},\"stopped\":{},\"stopped_at_start\":{}}}", e.vis == g.full(), over(e), over(e) && e.a == g.s && e.b == g.s)
}

pub(crate) fn outcome_json2(g: &Graph, o: &Outcome2) -> String {
    let head = "\"model\":\"paper\",\"agents\":2";
    match o {
        Outcome2::Explores { positions, trace } => format!("{{\"status\":\"explores\",{},\"positions\":{},\"indicators\":{},\"trace\":{}}}", head, positions, indicators2(g, trace), trace_json2(g, trace)),
        Outcome2::Fails { positions, method, trace } => format!("{{\"status\":\"fails\",{},\"positions\":{},\"method\":{},\"indicators\":{},\"reason\":\"{}\",\"trace\":{}}}", head, positions, js(method), indicators2(g, trace), fail_reason2(g, trace), trace_json2(g, trace)),
        Outcome2::Undefined { row, path } => format!("{{\"status\":\"undefined\",{},\"row\":{},\"path\":{}}}", head, js(row), trace_json2(g, path)),
        Outcome2::Overflow { positions } => format!("{{\"status\":\"overflow\",{},\"positions\":{}}}", head, positions),
        Outcome2::Unfinished { trace } => format!("{{\"status\":\"unfinished\",{},\"trace\":{}}}", head, trace_json2(g, trace)),
    }
}

// ------------------------------------------------------------------ the request
/// A request with `agents 2`.  Keys as for one agent, plus `cur2` (the second agent's vertex) and `term` (two flags,
/// 1 = that agent has stopped) for `step`; the rule is the built-in `default a2c5`; `walks` is not offered.
pub(crate) fn handle(r: &Request) -> String {
    let Some(m) = Model::of(&r.default_raw) else {
        return err(&format!("two agents run a built-in rule: {}, {} or {} (default {})", NAME, crate::joint::NAME, NAME_N, NAME));
    };
    if r.k < m.need() {
        return err(&format!("{} needs {} colours (k {})", m.name(), m.need(), m.need()));
    }
    if !r.table.is_empty() || !r.bad_rows.is_empty() {
        return err(&format!("two agents: rule tables are not supported, the built-in rule is {}", m.name()));
    }
    if r.model == "classic" {
        return err("two agents are judged by the paper model (every vertex visited, both stopped on the start)");
    }
    if r.cmd == "answer" {
        if m == Model::Joint {
            return err("a2c4 reads both agents' views at once, so it has no answer for one row: use step, exact or play");
        }
        if m == Model::Neighbour {
            return err("a2c4n gives the two agents different rules, so one row has no single answer: use step, exact or play");
        }
        let Some(o) = r.row.as_deref().and_then(Obs2::parse) else { return err("row: expected own.bag@p, e.g. 4.20100@h") };
        return match a2c5(&o) {
            Some((a, rule)) => format!("{{\"status\":\"ok\",\"defined\":true,\"source\":\"default\",\"paint\":{},\"target\":{},\"rule\":{}}}", a.paint, target_json2(a.target), rule),
            None => "{\"status\":\"ok\",\"defined\":false}".to_string(),
        };
    }
    let g = match &r.graph {
        Some(Ok(g)) => g,
        Some(Err(e)) => return err(e),
        None => return err("graph: missing"),
    };
    match r.cmd.as_str() {
        "step" => {
            let (Some(cur), Some(cur2)) = (r.cur, r.cur2) else { return err("cur and cur2: missing") };
            if cur >= g.n || cur2 >= g.n || r.colours.len() != g.n as usize || r.colours.iter().any(|&c| c >= m.need()) || r.term.len() != 2 {
                return err("step: bad position");
            }
            let mut chi = 0u128;
            for (v, &c) in r.colours.iter().enumerate() {
                chi = paint(chi, v as u8, c);
            }
            let mut vis = 1u32 << g.s;
            for &v in &r.vis {
                if v < g.n {
                    vis |= 1 << v;
                }
            }
            vis |= 1 << cur | 1 << cur2;
            let p = Pos2 { chi, a: cur, b: cur2, ta: r.term[0] != 0, tb: r.term[1] != 0, vis };
            if over(&p) {
                return "{\"status\":\"ok\",\"over\":true}".to_string();
            }
            if m == Model::Joint {
                // both agents act in one step: the step's first role in the usual keys, the second under `second`,
                // and `choose`, the vertices the adversary picks from (the role that moves to a colour; else none)
                return match crate::joint::joint_of(g, &p) {
                    Some(j) if !j.blocked => {
                        let st = crate::joint::step_of(&j, [None, None]);
                        let choose = j.choose();
                        let auto = auto_choice(g, vis, &choose);
                        format!(
                            "{{\"status\":\"ok\",\"joint\":true,\"defined\":true,\"source\":\"default\",\"step\":{},\"choose\":{},\"auto\":{},\"explored\":{},\"rule\":{},\"tag\":\"{}\"}}",
                            step_json2(&st),
                            list(&choose),
                            auto.map_or("null".to_string(), |u| u.to_string()),
                            vis == g.full(),
                            j.id,
                            crate::joint::LABELS[j.id as usize]
                        )
                    }
                    _ => "{\"status\":\"ok\",\"stuck\":true}".to_string(),
                };
            }
            match enabled(g, &p, m) {
                Err(o) => format!("{{\"status\":\"ok\",\"row\":{},\"defined\":false}}", js(&o.text(m.need()))),
                Ok(None) => "{\"status\":\"ok\",\"stuck\":true}".to_string(),
                Ok(Some((i, o, a, rule))) => {
                    let st = step_from(g, &p, i, &o, a, rule, None, m.need());
                    let auto = auto_choice(g, vis, &st.options);
                    format!(
                        "{{\"status\":\"ok\",\"agent\":{},\"cur\":{},\"other\":{},\"row\":{},\"degree\":{},\"defined\":true,\"source\":\"default\",\"paint\":{},\"target\":{},\"options\":{},\"auto\":{},\"explored\":{},\"rule\":{}}}",
                        i,
                        st.cur,
                        st.other,
                        js(&st.row),
                        o.deg(),
                        a.paint,
                        target_json2(a.target),
                        list(&st.options),
                        auto.map_or("null".to_string(), |u| u.to_string()),
                        vis == g.full(),
                        rule
                    )
                }
            }
        }
        "exact" => outcome_json2(g, &exact_game_m(g, r.cap.clamp(1_000, 12_000_000), m)),
        "play" => {
            if let Some(&bad) = r.prefer.iter().find(|&&v| v >= g.n) {
                return err(&format!("prefer: vertex {} is not in the graph (0..{})", bad, g.n - 1));
            }
            outcome_json2(g, &play_m(g, &r.prefer, r.budget.clamp(10, 5_000_000), m))
        }
        "walks" => err("walks are not offered for two agents: use exact or play"),
        other => err(&format!("unknown cmd {}", other)),
    }
}
