//! The `dma` command line: commands, exit status, and the same answers as the engine.

use std::io::Write;
use std::process::{Command, Stdio};

fn dma(args: &[&str], stdin: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_dma"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("runs");
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn run_summarises_a_run_that_halts() {
    let (code, out, _) = dma(&["run", "--graph", "cycle", "--param", "n=8", "--budget", "inf"], "");
    assert_eq!(code, 0, "{}", out);
    assert!(out.contains("graph: 8 vertices, 8 edges, root 0"), "{}", out);
    assert!(out.contains("visited 8 of 8 vertices; pebbles placed 8"), "{}", out);
    assert!(out.contains("halted at vertex"), "{}", out);
}

#[test]
fn trace_prints_one_line_per_step() {
    let (code, out, _) = dma(&["run", "--graph", "path", "--param", "n=4", "--budget", "inf", "--trace"], "");
    assert_eq!(code, 0);
    let steps: Vec<&str> = out.lines().filter(|l| l.contains(" reads ")).collect();
    assert_eq!(steps.len(), 10);
    assert!(steps[0].contains("at 0    reads (⊥, 1)"), "{}", steps[0]);
    assert!(steps[9].contains("(halts: All nodes pebbled)"), "{}", steps[9]);
}

#[test]
fn a_run_that_does_not_halt_exits_1() {
    let (code, out, _) = dma(&["run", "--graph", "path", "--param", "n=4", "--max", "50"], "");
    assert_eq!(code, 1);
    assert!(out.contains("still running at vertex") && out.contains("after 50 steps (--max 50)"), "{}", out);
}

#[test]
fn json_is_the_engines_answer() {
    let (code, out, _) = dma(&["run", "--json", "--graph", "cycle", "--param", "n=6", "--budget", "inf"], "");
    assert_eq!(code, 0);
    let mut engine = dma_core::Engine::new();
    engine.handle("cmd build\nsvg 0\ngraph cycle\ngraph.n 6\nbudget inf");
    assert_eq!(out.trim(), engine.handle("cmd run\nmax 100000\nsvg 0"));
}

#[test]
fn request_answers_each_command_as_the_page_gets_it() {
    let input = "cmd build\ngraph path\ngraph.n 6\nsvg 0\ncmd step\ncount 3\nsvg 0\ncmd phi\nset 2 0 e abstain 0\nsvg 0\n";
    let (code, out, _) = dma(&["request"], input);
    assert_eq!(code, 0);
    let answers: Vec<&str> = out.lines().collect();
    assert_eq!(answers.len(), 3);
    let mut engine = dma_core::Engine::new();
    assert_eq!(answers[0], engine.handle("cmd build\ngraph path\ngraph.n 6\nsvg 0"));
    assert_eq!(answers[1], engine.handle("cmd step\ncount 3\nsvg 0"));
    assert_eq!(answers[2], engine.handle("cmd phi\nset 2 0 e abstain 0\nsvg 0"));
}

#[test]
fn set_and_strategy_params_reach_the_engine() {
    let (code, out, _) = dma(&["run", "--json", "--graph", "cycle", "--param", "n=5", "--strategy", "basic", "--budget", "0", "--termination", "never", "--set", "2 0 e abstain 1", "--max", "3"], "");
    assert_eq!(code, 1, "{}", out);
    assert!(out.contains("\"steps\":3"), "{}", out);
    let (code, _, err) = dma(&["run", "--strategy", "priority", "--strategy-param", "delta=2", "--max", "10"], "");
    assert!(code == 0 || code == 1, "{}", err);
}

#[test]
fn usage_errors_exit_64_with_a_message() {
    for (args, want) in [
        (vec![], "usage: dma"),
        (vec!["frob"], "unknown command frob"),
        (vec!["run", "--graph", "nope"], "unknown graph type nope"),
        (vec!["run", "--param", "n"], "--param takes KEY=VALUE"),
        (vec!["run", "--set", "2 9 e abstain 0"], "set: port 9 is not below degree 2"),
        (vec!["run", "--max", "x"], "--max takes a whole number of steps"),
        (vec!["catalog", "--graph", "path"], "takes no graph or automaton options"),
        (vec!["run", "--file", "x"], "--file is for `dma request`"),
    ] {
        let (code, out, err) = dma(&args, "");
        assert_eq!(code, 64, "{:?}", args);
        assert!(err.contains(want) || out.contains(want), "{:?}: {} {}", args, out, err);
    }
}
