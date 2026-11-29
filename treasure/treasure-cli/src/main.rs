//! Command-line front end of the Treasure Hunt simulator (`treasure-core`).
//!
//! `run` and `batch` start the run the way the engine does (`protocol::start`, so the
//! options, the defaults and the messages are the page's) and then drive it directly;
//! `--json`, `catalog` and `request` print the engine's own JSON answers, the same as the
//! web page gets for the same request.  No dependencies.

use std::io::{Read, Write};
use std::process::ExitCode;
use treasure_core::hunt::{Run, MAX_MOVES};
use treasure_core::{draw, protocol, Engine};

const USAGE: &str = "\
usage: treasure <command> [options]

commands
  run       build the graph, place the start and the treasure, and run the phases N = 1, 2, 4, ...
            until the agent stands on the treasure (or --max moves): a summary, phase by phase
  batch     the same run for every sequence seed in --seeds A..B: one CSV line per run
  catalog   the graph families and the sequences, with their parameters (JSON)
  request   requests in the engine's line protocol from --file FILE or standard input; every line
            `cmd ...` starts a new request; one JSON answer per line, as the web page gets them

graph
  --graph TYPE        example | path | cycle | grid | tree | random | custom (default example)
  --n N               vertices (path, cycle, tree, random)
  --rows R --cols C   grid size
  --graph-seed S      seed of a random tree or graph
  --edges TEXT        custom graph: u-v,u-v,... (ports in list order) or u.pu-v.pv,... (explicit ports),
                      either one optionally after \"n start\" (the workbench's import format)
  --start V           the start s (default: the family's; the example's names s, a, b, ... work too)
  --treasure V        the treasure v* (default: the example's t unless it is the start, else a farthest vertex)
  --portseed P        number the ports at random (seeded); 0 keeps the family's

sequences
  --sequence KIND     example | n3 | n2 (default example: the atlas example's short sequences, then N^3)
  --seed S            seed of the random sequences (default 1)

output
  --max M             stop after M moves (default and at most 5000000)
  --trace             (run) one line per move
  --json              (run) the engine's JSON answer at the end of the run instead of the summary
  --svg FILE          (run) write the picture at the end of the run
  --seeds A..B        (batch) the sequence seeds, e.g. 1..100

Parameters out of range are taken to the nearest end, as on the page.
exit status: 0 the treasure is found, 1 not found within the moves allowed, 64 usage or engine error

examples
  treasure run
  treasure run --graph grid --rows 6 --cols 6 --sequence n2 --trace
  treasure batch --graph random --n 40 --graph-seed 3 --sequence n3 --seeds 1..50
  printf 'cmd build\\ngraph path\\ngraph.n 9\\ncmd run\\nsvg 0\\n' | treasure request";

struct Opts {
    command: String,
    lines: Vec<String>,
    max: u64,
    trace: bool,
    json: bool,
    svg: Option<String>,
    seeds: Option<(u32, u32)>,
    file: Option<String>,
}

fn fail(msg: &str) -> ExitCode {
    eprintln!("treasure: {}", msg);
    ExitCode::from(64)
}

fn parse_args(args: &[String]) -> Result<Opts, String> {
    let command = args.first().cloned().ok_or("no command (run, batch, catalog or request); see treasure --help")?;
    let mut o = Opts { command, lines: Vec::new(), max: MAX_MOVES, trace: false, json: false, svg: None, seeds: None, file: None };
    let mut i = 1;
    let value = |i: &mut usize, flag: &str| -> Result<String, String> {
        *i += 1;
        args.get(*i).cloned().ok_or_else(|| format!("{} needs a value", flag))
    };
    while i < args.len() {
        let flag = args[i].as_str();
        // the options that are request lines, as the page sends them
        let line = match flag {
            "--graph" => Some("graph"),
            "--n" => Some("graph.n"),
            "--rows" => Some("graph.rows"),
            "--cols" => Some("graph.cols"),
            "--graph-seed" => Some("graph.seed"),
            "--edges" => Some("edges"),
            "--start" => Some("start"),
            "--treasure" => Some("treasure"),
            "--portseed" => Some("portseed"),
            "--sequence" => Some("sequence"),
            "--seed" => Some("seed"),
            _ => None,
        };
        if let Some(key) = line {
            let v = value(&mut i, flag)?;
            o.lines.push(format!("{} {}", key, v.replace(['\r', '\n'], " ")));
        } else {
            match flag {
                "--max" => {
                    let v = value(&mut i, flag)?;
                    o.max = v.parse::<u64>().map_err(|_| format!("--max takes a whole number of moves (got {})", v))?.min(MAX_MOVES);
                }
                "--trace" => o.trace = true,
                "--json" => o.json = true,
                "--svg" => o.svg = Some(value(&mut i, flag)?),
                "--file" => o.file = Some(value(&mut i, flag)?),
                "--seeds" => {
                    let v = value(&mut i, flag)?;
                    let (a, b) = v.split_once("..").ok_or_else(|| format!("--seeds takes A..B, e.g. 1..100 (got {})", v))?;
                    let (a, b) = (a.trim().parse::<u32>(), b.trim().parse::<u32>());
                    match (a, b) {
                        (Ok(a), Ok(b)) if 1 <= a && a <= b => o.seeds = Some((a, b)),
                        _ => return Err(format!("--seeds takes A..B with 1 <= A <= B (got {})", v)),
                    }
                }
                other => return Err(format!("unknown option {} (see treasure --help)", other)),
            }
        }
        i += 1;
    }
    let only = |cmd: &str, used: bool, what: &str| if used && o.command != cmd { Err(format!("{} is for `treasure {}`", what, cmd)) } else { Ok(()) };
    only("run", o.trace, "--trace")?;
    only("run", o.json, "--json")?;
    only("run", o.svg.is_some(), "--svg")?;
    only("batch", o.seeds.is_some(), "--seeds")?;
    only("request", o.file.is_some(), "--file")?;
    if o.command == "batch" && o.seeds.is_none() {
        return Err("batch needs --seeds A..B".into());
    }
    if o.command == "batch" && o.lines.iter().any(|l| l.starts_with("seed ")) {
        return Err("batch takes the sequence seeds from --seeds, not --seed".into());
    }
    if (o.command == "catalog" || o.command == "request") && !o.lines.is_empty() {
        return Err(format!("`treasure {}` takes no graph or sequence options", o.command));
    }
    if o.trace && o.json {
        return Err("--trace and --json do not go together".into());
    }
    Ok(o)
}

/// Runs to the treasure, the cap of the engine, or `max` moves; prints the moves with `trace`.
fn drive(run: &mut Run, max: u64, trace: &mut dyn FnMut(&Run, &treasure_core::hunt::Move)) {
    while run.moves < max {
        match run.step() {
            Some(m) => trace(run, &m),
            None => break,
        }
    }
}

fn summary(run: &Run, max: u64) -> String {
    let g = &run.graph;
    let mut s = format!(
        "graph: {} vertices, {} edges; start {}, treasure {}, at distance d = {} (e(d) = {} edges)\nsequences: {}, seed {}\n",
        g.n,
        g.m(),
        g.name(run.start),
        g.name(run.treasure),
        run.d,
        run.ed,
        run.kind.name(),
        run.seed
    );
    for l in &run.log {
        s += &format!("phase N = {}: {} of {} moves\n", l.size, l.moves, l.len);
    }
    let gp = run.guaranteed_phase();
    if run.found {
        s += &format!(
            "found the treasure in phase N = {} after {} moves; a universal exploration sequence is sure to reach it from N = {}, the first N >= n = {}",
            run.found_phase.unwrap_or(0),
            run.moves,
            gp,
            g.n
        );
    } else if run.stopped {
        s += &format!("stopped after {} moves (the engine's cap) without finding the treasure", run.moves);
    } else {
        s += &format!("not found after {} moves (--max {})", run.moves, max);
    }
    s
}

fn read_input(file: &Option<String>) -> Result<String, String> {
    let mut text = String::new();
    match file {
        Some(f) => text = std::fs::read_to_string(f).map_err(|e| format!("cannot read {}: {}", f, e))?,
        None => {
            std::io::stdin().read_to_string(&mut text).map_err(|e| format!("cannot read standard input: {}", e))?;
        }
    }
    Ok(text.trim_start_matches('\u{feff}').to_string())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{}", USAGE);
        return if args.is_empty() { ExitCode::from(64) } else { ExitCode::SUCCESS };
    }
    let o = match parse_args(&args) {
        Ok(o) => o,
        Err(e) => return fail(&e),
    };
    let out = std::io::stdout();
    let mut out = out.lock();
    let build = o.lines.join("\n");
    match o.command.as_str() {
        "catalog" => {
            let _ = writeln!(out, "{}", protocol::catalog());
            ExitCode::SUCCESS
        }
        "request" => {
            let text = match read_input(&o.file) {
                Ok(t) => t,
                Err(e) => return fail(&e),
            };
            let mut engine = Engine::new();
            let mut request = String::new();
            let mut answer = |req: &str, out: &mut dyn Write| {
                if !req.trim().is_empty() {
                    let _ = writeln!(out, "{}", engine.handle(req));
                }
            };
            for line in text.lines() {
                if line.trim_start().starts_with("cmd ") && !request.trim().is_empty() {
                    answer(&request, &mut out);
                    request.clear();
                }
                request.push_str(line);
                request.push('\n');
            }
            answer(&request, &mut out);
            ExitCode::SUCCESS
        }
        "run" => {
            if o.json {
                let mut engine = Engine::new();
                let built = engine.handle(&format!("cmd build\nsvg 0\n{}", build));
                if built.starts_with("{\"status\":\"error\"") {
                    let _ = writeln!(out, "{}", built);
                    return ExitCode::from(64);
                }
                let _ = writeln!(out, "{}", engine.handle(&format!("cmd run\nmax {}\nsvg 0", o.max)));
                let found = engine.session().is_some_and(|s| s.run.found);
                return if found { ExitCode::SUCCESS } else { ExitCode::from(1) };
            }
            let mut session = match protocol::start(&build) {
                Ok(s) => s,
                Err(e) => return fail(&e),
            };
            let mut print_move = |run: &Run, m: &treasure_core::hunt::Move| {
                let g = &run.graph;
                let _ = writeln!(
                    out,
                    "{:>7}  N = {:<5} term {:<4} at {}, entered by {}, x = {}: leaves by ({} + {}) mod {} = {}, into {} by {}{}",
                    run.moves,
                    m.size,
                    m.term + 1,
                    g.name(m.from),
                    m.p,
                    m.x,
                    m.p,
                    m.x,
                    m.degree,
                    m.exit,
                    g.name(m.to),
                    m.arrive,
                    if run.found { "  (the treasure)" } else { "" }
                );
            };
            let mut quiet = |_: &Run, _: &treasure_core::hunt::Move| {};
            drive(&mut session.run, o.max, if o.trace { &mut print_move } else { &mut quiet });
            let _ = writeln!(out, "{}", summary(&session.run, o.max));
            if let Some(path) = &o.svg {
                if let Err(e) = std::fs::write(path, draw::svg(&session.run, &session.pos)) {
                    return fail(&format!("cannot write {}: {}", path, e));
                }
            }
            if session.run.found {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        "batch" => {
            let (a, b) = o.seeds.unwrap_or((1, 1));
            let _ = writeln!(out, "seed,found,moves,found_phase,guaranteed_phase,n,m,d,ed");
            let mut all = true;
            for seed in a..=b {
                let mut session = match protocol::start(&format!("{}\nseed {}", build, seed)) {
                    Ok(s) => s,
                    Err(e) => return fail(&e),
                };
                let run = &mut session.run;
                drive(run, o.max, &mut |_, _| {});
                all &= run.found;
                let _ = writeln!(
                    out,
                    "{},{},{},{},{},{},{},{},{}",
                    seed,
                    run.found,
                    run.moves,
                    run.found_phase.map_or(String::new(), |p| p.to_string()),
                    run.guaranteed_phase(),
                    run.graph.n,
                    run.graph.m(),
                    run.d,
                    run.ed
                );
            }
            if all {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        other => fail(&format!("unknown command {} (run, batch, catalog or request)", other)),
    }
}
