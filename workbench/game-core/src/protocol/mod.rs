//! The engine's text interface: a request in a small line protocol, an answer in JSON.
//! The web page (through `game-wasm`) and the command line `explore` (`game-cli`) both
//! talk to the engine this way, so they give the same answer to the same request.  The
//! protocol keeps no state: every request carries the position it is about.

use crate::*;

pub(crate) mod two_agents;

// ------------------------------------------------------------------ JSON out
pub(crate) fn js(s: &str) -> String {
    let mut o = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}
pub(crate) fn list(v: &[u8]) -> String {
    format!("[{}]", v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","))
}
pub(crate) fn mask_list(m: u32) -> String {
    list(&(0..32u8).filter(|&v| m >> v & 1 == 1).collect::<Vec<_>>())
}
pub(crate) fn target_json(t: u8) -> String {
    if t == STAY {
        "-1".into()
    } else if t == STOP {
        "-2".into()
    } else {
        t.to_string()
    }
}
/// `,"rule":N` for an answer that comes from a numbered rule of the paper, else nothing (so the answers
/// of the other rules keep their shape).
pub(crate) fn rule_json(rule: Option<u8>) -> String {
    rule.map_or(String::new(), |n| format!(",\"rule\":{}", n))
}
pub(crate) fn trace_json(t: &Trace, k: u8) -> String {
    let steps: Vec<String> = t
        .steps
        .iter()
        .map(|s| format!("{{\"cur\":{},\"row\":{},\"paint\":{},\"target\":{},\"options\":{},\"next\":{}}}", s.cur, js(&s.row.text(k)), s.act.paint, target_json(s.act.target), list(&s.options), s.next.map_or("null".to_string(), |u| u.to_string())))
        .collect();
    format!("{{\"repeat_at\":{},\"unvisited\":{},\"stopped_at\":{},\"steps\":[{}]}}", t.repeat_at.map_or("null".to_string(), |r| r.to_string()), mask_list(t.unvisited), t.stopped_at.map_or("null".to_string(), |v| v.to_string()), steps.join(","))
}
/// Why a play ended badly in the paper model.
pub(crate) fn fail_reason(t: &Trace) -> &'static str {
    match t.stopped_at {
        None => "never_stops",
        Some(_) if t.unvisited != 0 => "stopped_early",
        // a stop on the start vertex with every vertex visited is a win, so it is never a failure
        Some(_) => "stopped_off_start",
    }
}
/// Paper model: the three parts of exploring, reported separately.
pub(crate) fn indicators(t: &Trace, start: u8) -> String {
    format!("{{\"visited_all\":{},\"stopped\":{},\"stopped_at_start\":{}}}", t.unvisited == 0, t.stopped_at.is_some(), t.stopped_at == Some(start))
}
/// `paper`: the outcome is for the paper's model, which adds `model`, and for a trace also
/// `indicators` and (for a failure) `reason`.
pub(crate) fn outcome_json(o: &Outcome, k: u8, paper: bool, start: u8) -> String {
    let model = format!("\"model\":\"{}\"", if paper { "paper" } else { "classic" });
    let extra = |t: &Trace, fails: bool| -> String {
        if !paper {
            return String::new();
        }
        let reason = if fails { format!(",\"reason\":\"{}\"", fail_reason(t)) } else { String::new() };
        format!(",\"indicators\":{}{}", indicators(t, start), reason)
    };
    match o {
        Outcome::Explores { positions, trace } => format!("{{\"status\":\"explores\",{},\"positions\":{}{},\"trace\":{}}}", model, positions, extra(trace, false), trace_json(trace, k)),
        Outcome::Fails { positions, method, trace } => format!("{{\"status\":\"fails\",{},\"positions\":{},\"method\":{}{},\"trace\":{}}}", model, positions, js(method), extra(trace, true), trace_json(trace, k)),
        Outcome::Undefined { row, path } => format!("{{\"status\":\"undefined\",{},\"row\":{},\"path\":{}}}", model, js(&row.text(k)), trace_json(path, k)),
        Outcome::Overflow { positions } => format!("{{\"status\":\"overflow\",{},\"positions\":{}}}", model, positions),
        Outcome::Unrefuted { walks } => format!("{{\"status\":\"unrefuted\",{},\"walks\":{}}}", model, walks),
        Outcome::Unfinished { trace } => format!("{{\"status\":\"unfinished\",{},\"trace\":{}}}", model, trace_json(trace, k)),
    }
}
pub(crate) fn err(msg: &str) -> String {
    format!("{{\"status\":\"error\",\"message\":{}}}", js(msg))
}

// ------------------------------------------------------------------ the request protocol
/// Lines of `key value`.  Keys: `cmd` (`step`, `exact`, `walks`, `play`, `answer`),
/// `k`, `graph` (`n s u-v,...`), `default` (a formula name), `cap`, `walks`,
/// `budget`, `colours` (space-separated, for `step`), `cur`, `vis`
/// (space-separated visited vertices), `row` (for `answer`), `model`
/// (`classic` or `paper`; default `classic`, or `paper` when the default rule
/// is one of the papers' algorithms: `agen6`, `atc3`, `ac4`, `aus5`); the block
/// between a line `table` and a line `end` lists `row action` pairs.
pub(crate) struct Request {
    cmd: String,
    k: u8,
    graph: Option<Result<Graph, String>>,
    table: Map<Row, Action>,
    bad_rows: Vec<String>,
    default: Option<Formula>,
    bad_default: Option<String>,
    cap: usize,
    walks: usize,
    budget: usize,
    colours: Vec<u8>,
    cur: Option<u8>,
    vis: Vec<u8>,
    row: Option<String>,
    model: String,
    prefer: Vec<u8>,
    bad_prefer: Vec<String>,
    /// `agents 1` (default) or `agents 2`; anything else is an error
    agents: Option<u8>,
    /// the name after `default`, as written (two agents have one built-in rule that is not a `Formula`)
    default_raw: String,
    /// two agents: the second agent's vertex, and one stopped flag per agent
    cur2: Option<u8>,
    term: Vec<u8>,
}

pub(crate) fn parse_request(input: &str) -> Request {
    let mut r = Request { cmd: String::new(), k: 5, graph: None, table: Map::default(), bad_rows: Vec::new(), default: None, bad_default: None, cap: 1_000_000, walks: 64, budget: 200_000, colours: Vec::new(), cur: None, vis: Vec::new(), row: None, model: String::new(), prefer: Vec::new(), bad_prefer: Vec::new(), agents: Some(1), default_raw: String::new(), cur2: None, term: Vec::new() };
    let mut in_table = false;
    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if in_table {
            if line == "end" {
                in_table = false;
                continue;
            }
            // exactly two tokens, `own.bag paint>target`: a third would be dropped without a word
            let mut it = line.split_whitespace();
            let (row, act, extra) = (it.next(), it.next(), it.next());
            match (row.and_then(Row::parse), act.and_then(Action::parse), extra) {
                (Some(row), Some(act), None) => {
                    r.table.insert(row, act);
                }
                _ => r.bad_rows.push(line.to_string()),
            }
            continue;
        }
        let (key, val) = match line.split_once(char::is_whitespace) {
            Some((k, v)) => (k, v.trim()),
            None => (line, ""),
        };
        match key {
            "cmd" => r.cmd = val.to_string(),
            "k" => r.k = val.parse().unwrap_or(5),
            "graph" => r.graph = Some(Graph::parse(val)),
            "agents" => r.agents = val.parse::<u8>().ok().filter(|&a| a == 1 || a == 2),
            "cur2" => r.cur2 = val.parse().ok(),
            "term" => r.term = val.split_whitespace().filter_map(|x| x.parse().ok()).collect(),
            "default" => {
                r.default_raw = val.to_string();
                if val.is_empty() || val == "none" {
                    r.default = None;
                } else {
                    match Formula::parse(val) {
                        Some(f) => r.default = Some(f),
                        None => r.bad_default = Some(val.to_string()),
                    }
                }
            }
            "cap" => r.cap = val.parse().unwrap_or(1_000_000),
            "walks" => r.walks = val.parse().unwrap_or(64),
            "budget" => r.budget = val.parse().unwrap_or(200_000),
            "colours" => r.colours = val.split_whitespace().filter_map(|x| x.parse().ok()).collect(),
            "cur" => r.cur = val.parse().ok(),
            "vis" => r.vis = val.split_whitespace().filter_map(|x| x.parse().ok()).collect(),
            "row" => r.row = Some(val.to_string()),
            "model" => r.model = val.to_string(),
            "prefer" => {
                // a later `prefer` line replaces an earlier one; a token that is not a vertex number is an error
                r.prefer.clear();
                for tok in val.split_whitespace() {
                    match tok.parse::<u8>() {
                        Ok(v) => r.prefer.push(v),
                        Err(_) => r.bad_prefer.push(tok.to_string()),
                    }
                }
            }
            "table" => in_table = true,
            _ => {}
        }
    }
    r
}

/// Whether the request runs the paper's model (see `Rule::terminating`).
/// With no `model` key it is the paper model whenever the rule can stop (`default agen6` or another
/// algorithm of the papers, or a table row answering `stop`): judged as the classic game a stop would silently mean
/// "stay" and the verdict would ignore where, or whether, the agent stops.
pub(crate) fn resolve_model(model: &str, default: &Option<Formula>, table_can_stop: bool) -> Result<bool, String> {
    match model {
        "paper" => Ok(true),
        "classic" => Ok(false),
        "" => Ok(table_can_stop || default.as_ref().map_or(false, |f| f.paper_algorithm().is_some())),
        other => Err(format!("unknown model {} (classic or paper)", other)),
    }
}

/// Runs one request: lines of `key value` (see [`Request`]), answered in JSON.
pub fn handle(input: &str) -> String {
    let r = parse_request(input);
    if !(2..=MAXK as u8).contains(&r.k) {
        return err(&format!("k must be between 2 and {}", MAXK));
    }
    match r.agents {
        None => return err("agents must be 1 or 2"),
        Some(2) => return two_agents::handle(&r),
        _ => {}
    }
    if let Some(bad) = &r.bad_default {
        return err(&format!("unknown default rule {}", bad));
    }
    if let Some((name, need)) = r.default.as_ref().and_then(|f| f.paper_algorithm()) {
        if r.k < need {
            return err(&format!("{} needs {} colours (k {})", name, need, need));
        }
    }
    if !r.bad_rows.is_empty() {
        return err(&format!("bad table line: {}", r.bad_rows[0]));
    }
    if let Some(tok) = r.bad_prefer.first() {
        return err(&format!("prefer: {} is not a vertex number", tok));
    }
    for (row, act) in &r.table {
        if row.own >= r.k || act.paint >= r.k || (act.target != STAY && act.target != STOP && act.target >= r.k) || row.cnt[r.k as usize..].iter().any(|&c| c > 0) {
            return err(&format!("table entry {} {} uses a colour outside 0..{}", row.text(r.k), act.text(), r.k - 1));
        }
    }
    let table_can_stop = r.table.values().any(|a| a.target == STOP);
    let terminating = match resolve_model(&r.model, &r.default, table_can_stop) {
        Ok(t) => t,
        Err(e) => return err(&e),
    };
    let rule = Rule { k: r.k, table: r.table, default: r.default, terminating };
    if r.cmd == "answer" {
        // the rule's answer on one row, for the rule editor
        let Some(text) = r.row.as_deref().and_then(Row::parse) else { return err("row: expected own.bag") };
        return match rule.answer(&text) {
            Answer::Table(a) => format!("{{\"status\":\"ok\",\"defined\":true,\"source\":\"table\",\"paint\":{},\"target\":{}}}", a.paint, target_json(a.target)),
            Answer::Default(a) => format!("{{\"status\":\"ok\",\"defined\":true,\"source\":\"default\",\"paint\":{},\"target\":{}{}}}", a.paint, target_json(a.target), rule_json(rule.rule_number(&text))),
            Answer::Undefined => "{\"status\":\"ok\",\"defined\":false}".to_string(),
        };
    }
    let g = match r.graph {
        Some(Ok(g)) => g,
        Some(Err(e)) => return err(&e),
        None => return err("graph: missing"),
    };
    match r.cmd.as_str() {
        "step" => {
            // the rule's move from a given position
            let Some(cur) = r.cur else { return err("cur: missing") };
            if cur >= g.n || r.colours.len() != g.n as usize || r.colours.iter().any(|&c| c >= r.k) {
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
            let row = row_at(&g, chi, cur);
            let (a, source) = match rule.answer(&row) {
                Answer::Table(a) => (a, "table"),
                Answer::Default(a) => (a, "default"),
                Answer::Undefined => return format!("{{\"status\":\"ok\",\"row\":{},\"degree\":{},\"defined\":false}}", js(&row.text(r.k)), row.degree()),
            };
            let opts = options(&g, chi, cur, a.target);
            let auto = auto_choice(&g, vis, &opts);
            format!("{{\"status\":\"ok\",\"row\":{},\"degree\":{},\"defined\":true,\"source\":\"{}\",\"paint\":{},\"target\":{},\"options\":{},\"auto\":{},\"explored\":{}{}}}", js(&row.text(r.k)), row.degree(), source, a.paint, target_json(a.target), list(&opts), auto.map_or("null".to_string(), |u| u.to_string()), vis == g.full(), rule_json(rule.rule_number(&row)))
        }
        "exact" => {
            let cap = r.cap.clamp(1_000, 12_000_000);
            outcome_json(&exact_game(&g, &rule, cap), r.k, rule.terminating, g.s)
        }
        "walks" => outcome_json(&walks(&g, &rule, r.walks.min(100_000), r.budget.clamp(10, 5_000_000)), r.k, rule.terminating, g.s),
        "play" => {
            // one execution under an adversary with a stated preference order (`prefer v1 v2 ...`)
            if let Some(&bad) = r.prefer.iter().find(|&&v| v >= g.n) {
                return err(&format!("prefer: vertex {} is not in the graph (0..{})", bad, g.n - 1));
            }
            outcome_json(&play(&g, &rule, &r.prefer, r.budget.clamp(10, 5_000_000)), r.k, rule.terminating, g.s)
        }
        other => err(&format!("unknown cmd {}", other)),
    }
}
