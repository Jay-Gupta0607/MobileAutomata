//! Command-line front end of the DMA simulator (`dma-core`).
//!
//! `run` starts the run the way the engine does (`protocol::start`, so the options, the
//! defaults and the messages are the page's) and then steps it directly; `--json`,
//! `catalog` and `request` print the engine's own JSON answers, the same as the web page
//! gets for the same request.  No dependencies.

use dma_core::sim::{Sim, StepResult};
use dma_core::{draw, protocol, Engine};
use std::io::{Read, Write};
use std::process::ExitCode;

/// The engine's limit on the steps of one `cmd run` (and so of `--max`).
const MAX_STEPS: u64 = 10_000_000;

const USAGE: &str = "\
usage: dma <command> [options]

commands
  run       build the graph and Φ, and step the automaton until the run halts (or --max steps): a summary
  catalog   the graph families, strategies and termination conditions, with their parameters (JSON)
  request   requests in the engine's line protocol from --file FILE or standard input; every line
            `cmd ...` starts a new request; one JSON answer per line, as the web page gets them

graph
  --graph TYPE            path | cycle | tree | classD | classCI | ladder | triangle | custom (default tree)
  --param KEY=VALUE       a parameter of the family (repeatable), e.g. --param n=12 --param seed=7
  --edges TEXT            custom graph: u-v,u-v,... or u.pu-v.pv,... with explicit ports (and --param n=N)
  --start V               the root (default: the family's)

automaton
  --strategy KEY          basic | basicPebble | priority | priorityPebble (default basicPebble)
  --strategy-param K=V    delta, p or q of a priority walk (repeatable)
  --set ENTRY             a Φ entry applied after the preset (repeatable):
                          \"start <action> <port>\" or \"<d> <p> <e|f> <action> <port>\"
  --budget N|inf          pebbles carried at the start (default 1)
  --termination KEY       never | all-pebbled | return-to-start | exhausted (default all-pebbled)

output
  --max N                 at most N steps (default 100000, at most 10000000)
  --trace                 (run) one line per step
  --json                  (run) the engine's JSON answer at the end of the run instead of the summary
  --svg FILE              (run) write the picture at the end of the run

Parameters out of range are taken to the nearest end, as on the page.
exit status: 0 the run halted, 1 still running after --max steps, 64 usage or engine error

examples
  dma run --graph cycle --param n=8 --budget inf
  dma run --graph triangle --strategy priorityPebble --strategy-param delta=3 --termination never --max 500 --trace
  printf 'cmd build\\ngraph path\\ngraph.n 6\\ncmd run\\nsvg 0\\n' | dma request";

struct Opts {
    command: String,
    lines: Vec<String>,
    max: u64,
    trace: bool,
    json: bool,
    svg: Option<String>,
    file: Option<String>,
}

fn fail(msg: &str) -> ExitCode {
    eprintln!("dma: {}", msg);
    ExitCode::from(64)
}

fn key_value(flag: &str, v: &str) -> Result<(String, String), String> {
    v.split_once('=').map(|(k, x)| (k.trim().to_string(), x.trim().to_string())).filter(|(k, _)| !k.is_empty()).ok_or_else(|| format!("{} takes KEY=VALUE (got {})", flag, v))
}

fn parse_args(args: &[String]) -> Result<Opts, String> {
    let command = args.first().cloned().ok_or("no command (run, catalog or request); see dma --help")?;
    let mut o = Opts { command, lines: Vec::new(), max: 100_000, trace: false, json: false, svg: None, file: None };
    let mut i = 1;
    let value = |i: &mut usize, flag: &str| -> Result<String, String> {
        *i += 1;
        args.get(*i).cloned().ok_or_else(|| format!("{} needs a value", flag))
    };
    while i < args.len() {
        let flag = args[i].as_str();
        let one_line = |v: String| v.replace(['\r', '\n'], " ");
        match flag {
            "--graph" => o.lines.push(format!("graph {}", one_line(value(&mut i, flag)?))),
            "--edges" => o.lines.push(format!("edges {}", one_line(value(&mut i, flag)?))),
            "--start" => o.lines.push(format!("start {}", one_line(value(&mut i, flag)?))),
            "--strategy" => o.lines.push(format!("strategy {}", one_line(value(&mut i, flag)?))),
            "--budget" => o.lines.push(format!("budget {}", one_line(value(&mut i, flag)?))),
            "--termination" => o.lines.push(format!("termination {}", one_line(value(&mut i, flag)?))),
            "--set" => o.lines.push(format!("set {}", one_line(value(&mut i, flag)?))),
            "--param" => {
                let (k, v) = key_value(flag, &value(&mut i, flag)?)?;
                o.lines.push(format!("graph.{} {}", k, one_line(v)));
            }
            "--strategy-param" => {
                let (k, v) = key_value(flag, &value(&mut i, flag)?)?;
                o.lines.push(format!("strategy.{} {}", k, one_line(v)));
            }
            "--max" => {
                let v = value(&mut i, flag)?;
                o.max = v.parse::<u64>().map_err(|_| format!("--max takes a whole number of steps (got {})", v))?.min(MAX_STEPS);
            }
            "--trace" => o.trace = true,
            "--json" => o.json = true,
            "--svg" => o.svg = Some(value(&mut i, flag)?),
            "--file" => o.file = Some(value(&mut i, flag)?),
            other => return Err(format!("unknown option {} (see dma --help)", other)),
        }
        i += 1;
    }
    let only = |cmd: &str, used: bool, what: &str| if used && o.command != cmd { Err(format!("{} is for `dma {}`", what, cmd)) } else { Ok(()) };
    only("run", o.trace, "--trace")?;
    only("run", o.json, "--json")?;
    only("run", o.svg.is_some(), "--svg")?;
    only("request", o.file.is_some(), "--file")?;
    if (o.command == "catalog" || o.command == "request") && !o.lines.is_empty() {
        return Err(format!("`dma {}` takes no graph or automaton options", o.command));
    }
    if o.trace && o.json {
        return Err("--trace and --json do not go together".into());
    }
    Ok(o)
}

fn summary(sim: &Sim, strategy: &str, max: u64) -> String {
    let visited = sim.visited.iter().filter(|&&b| b).count();
    let budget = sim.budget.map_or("inf".to_string(), |b| b.to_string());
    let carried = sim.carried.map_or("inf".to_string(), |c| c.to_string());
    let mut s = format!(
        "graph: {} vertices, {} edges, root {}\nautomaton: {}, budget {}, termination {}\n{} steps, {} moves; visited {} of {} vertices; pebbles placed {}, carried {}\n",
        sim.graph.n,
        sim.graph.edges.len(),
        sim.start,
        strategy,
        budget,
        sim.termination.name(),
        sim.steps,
        sim.moves,
        visited,
        sim.graph.n,
        sim.placed(),
        carried
    );
    if sim.terminated {
        s += &format!("halted at vertex {}: {}", sim.cur, sim.halt.unwrap_or("terminated"));
    } else {
        s += &format!("still running at vertex {} after {} steps (--max {})", sim.cur, sim.steps, max);
    }
    s
}

fn trace_line(sim: &Sim, at: usize, r: &StepResult) -> String {
    format!(
        "{:>7}  at {:<4} reads {:<14} {:<10} {}{}",
        sim.steps,
        at,
        r.input.as_deref().unwrap_or("-"),
        r.action,
        r.exit_port.map_or(String::new(), |p| format!("leaves by {}  ", p)),
        r.halt.map_or(String::new(), |h| format!("(halts: {})", h))
    )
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
                let halted = engine.session().is_some_and(|s| s.sim.terminated);
                return if halted { ExitCode::SUCCESS } else { ExitCode::from(1) };
            }
            let mut session = match protocol::start(&build) {
                Ok(s) => s,
                Err(e) => return fail(&e),
            };
            let strategy = o.lines.iter().find_map(|l| l.strip_prefix("strategy ")).unwrap_or("basicPebble").to_string();
            let sim = &mut session.sim;
            // the engine's `cmd run` loop: step until the run halts, at most `max` steps
            for _ in 0..o.max {
                if sim.terminated {
                    break;
                }
                let at = sim.cur;
                let r = sim.step();
                if o.trace {
                    let _ = writeln!(out, "{}", trace_line(sim, at, &r));
                }
            }
            let _ = writeln!(out, "{}", summary(sim, &strategy, o.max));
            if let Some(path) = &o.svg {
                if let Err(e) = std::fs::write(path, draw::svg(&session.sim, &session.pos)) {
                    return fail(&format!("cannot write {}: {}", path, e));
                }
            }
            if session.sim.terminated {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        other => fail(&format!("unknown command {} (run, catalog or request)", other)),
    }
}
