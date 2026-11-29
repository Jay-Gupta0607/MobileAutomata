//! The `treasure` command line: commands, exit status, and the same answers as the engine.

use std::io::Write;
use std::process::{Command, Stdio};

fn treasure(args: &[&str], stdin: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_treasure"))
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
fn run_summarises_the_example_as_the_atlas_figure() {
    let (code, out, _) = treasure(&["run"], "");
    assert_eq!(code, 0);
    assert!(out.contains("start s, treasure t, at distance d = 3 (e(d) = 7 edges)"), "{}", out);
    assert!(out.contains("phase N = 8: 6 of 8 moves"), "{}", out);
    assert!(out.contains("found the treasure in phase N = 8 after 13 moves"), "{}", out);
}

#[test]
fn trace_prints_one_line_per_move() {
    let (code, out, _) = treasure(&["run", "--trace"], "");
    assert_eq!(code, 0);
    let moves: Vec<&str> = out.lines().filter(|l| l.contains("leaves by")).collect();
    assert_eq!(moves.len(), 13);
    assert!(moves[0].contains("at s, entered by 0, x = 2: leaves by (0 + 2) mod 2 = 0, into a by 0"), "{}", moves[0]);
    assert!(moves[12].ends_with("(the treasure)"), "{}", moves[12]);
}

#[test]
fn max_stops_early_and_exits_1() {
    let (code, out, _) = treasure(&["run", "--max", "5"], "");
    assert_eq!(code, 1);
    assert!(out.contains("not found after 5 moves (--max 5)"), "{}", out);
}

#[test]
fn json_is_the_engines_answer() {
    let (code, out, _) = treasure(&["run", "--json"], "");
    assert_eq!(code, 0);
    let mut engine = treasure_core::Engine::new();
    engine.handle("cmd build\nsvg 0");
    assert_eq!(out.trim(), engine.handle("cmd run\nmax 5000000\nsvg 0"));
    let (code, out, _) = treasure(&["run", "--json", "--graph", "nope"], "");
    assert_eq!(code, 64);
    assert!(out.starts_with("{\"status\":\"error\""), "{}", out);
}

#[test]
fn batch_writes_one_csv_line_per_seed() {
    let (code, out, _) = treasure(&["batch", "--graph", "grid", "--rows", "4", "--cols", "4", "--sequence", "n2", "--seeds", "1..5"], "");
    assert_eq!(code, 0, "{}", out);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "seed,found,moves,found_phase,guaranteed_phase,n,m,d,ed");
    assert_eq!(lines.len(), 6);
    assert!(lines[1..].iter().enumerate().all(|(i, l)| l.starts_with(&format!("{},true,", i + 1)) && l.ends_with(",16,16,24,6,24")), "{}", out);
}

#[test]
fn request_answers_each_command_as_the_page_gets_it() {
    let input = "cmd build\ngraph path\ngraph.n 9\nsvg 0\ncmd step\ncount 2\nsvg 0\ncmd run\nsvg 0\n";
    let (code, out, _) = treasure(&["request"], input);
    assert_eq!(code, 0);
    let answers: Vec<&str> = out.lines().collect();
    assert_eq!(answers.len(), 3);
    let mut engine = treasure_core::Engine::new();
    assert_eq!(answers[0], engine.handle("cmd build\ngraph path\ngraph.n 9\nsvg 0"));
    assert_eq!(answers[1], engine.handle("cmd step\ncount 2\nsvg 0"));
    assert_eq!(answers[2], engine.handle("cmd run\nsvg 0"));
}

#[test]
fn svg_writes_the_picture() {
    let path = std::env::temp_dir().join(format!("treasure-cli-test-{}.svg", std::process::id()));
    let (code, _, _) = treasure(&["run", "--svg", path.to_str().unwrap()], "");
    assert_eq!(code, 0);
    let svg = std::fs::read_to_string(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert!(svg.starts_with("<svg") && svg.contains("and has been found"), "{}", &svg[..svg.len().min(200)]);
}

#[test]
fn usage_errors_exit_64_with_a_message() {
    for (args, want) in [
        (vec![], "usage: treasure"),
        (vec!["frob"], "unknown command frob"),
        (vec!["run", "--graph", "nope"], "unknown graph type nope"),
        (vec!["run", "--seeds", "1..3"], "--seeds is for `treasure batch`"),
        (vec!["batch"], "batch needs --seeds A..B"),
        (vec!["batch", "--seeds", "3..1"], "--seeds takes A..B with 1 <= A <= B"),
        (vec!["run", "--max", "x"], "--max takes a whole number of moves"),
        (vec!["run", "--edges"], "--edges needs a value"),
        (vec!["catalog", "--n", "3"], "takes no graph or sequence options"),
    ] {
        let (code, out, err) = treasure(&args, "");
        assert_eq!(code, 64, "{:?}", args);
        assert!(err.contains(want) || out.contains(want), "{:?}: {} {}", args, out, err);
    }
}
