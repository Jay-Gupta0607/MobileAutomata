//! The command-line tool `explore`: exit statuses, output shapes and errors.
//! The tool calls the same `handle` as the WebAssembly build, so these also pin the request it builds.

use std::path::PathBuf;
use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_explore")).args(args).output().expect("the explore binary runs")
}
fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}
fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}
fn code(o: &Output) -> i32 {
    o.status.code().expect("exited normally")
}

/// A temporary file that removes itself.
struct Temp(PathBuf);
impl Temp {
    fn new(name: &str, text: &str) -> Temp {
        Temp::bytes(name, text.as_bytes())
    }
    fn bytes(name: &str, bytes: &[u8]) -> Temp {
        let path = std::env::temp_dir().join(format!("explore-test-{}-{}", std::process::id(), name));
        std::fs::write(&path, bytes).unwrap();
        Temp(path)
    }
    fn path(&self) -> &str {
        self.0.to_str().unwrap()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

const TREE: &str = "4 0 0-1,0-2,1-3";
const PATH4: &str = "4 0 0-1,1-2,2-3";

#[test]
fn play_reproduces_a_hand_trace_and_exits_zero() {
    let o = run(&["play", "--graph", TREE, "--rule", "agen6", "--prefer", "1 2 3 0"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let json = stdout(&o);
    assert!(json.contains("\"status\":\"explores\"") && json.contains("\"model\":\"paper\""), "{}", json);
    assert_eq!(json.matches("{\"cur\":").count(), 24, "the tree trace of the hand-trace workbook has 24 actions");
    assert!(json.contains("\"stopped_at\":0"), "{}", json);
}

#[test]
fn exact_search_of_agen6_exits_zero_and_is_repeatable() {
    let a = run(&["exact", "--graph", TREE, "--rule", "agen6"]);
    let b = run(&["exact", "--graph", TREE, "--rule", "agen6"]);
    assert_eq!(code(&a), 0);
    assert!(stdout(&a).contains("\"status\":\"explores\""));
    assert_eq!(stdout(&a), stdout(&b), "the same request gives the same answer");
}

#[test]
fn exit_statuses_follow_the_outcome() {
    // 1 fails: a table that stops on vertex 1
    let wrong = Temp::new("wrong.txt", "# stops on the wrong vertex\n0.10 1>0   # walk to vertex 1\n0.01 0>stop\n");
    let o = run(&["exact", "--graph", "2 0 0-1", "--k", "2", "--table", wrong.path()]);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains("\"reason\":\"stopped_off_start\""));
    // 2 undefined: no rule at all
    assert_eq!(code(&run(&["play", "--graph", "2 0 0-1", "--k", "2"])), 2);
    // 3 overflow: sigma* on Sketch I needs far more than the smallest cap
    assert_eq!(code(&run(&["exact", "--preset", "sketch1", "--rule", "sigma", "--cap", "1000"])), 3);
    // 4 unrefuted: every walk explores, which is not a proof
    assert_eq!(code(&run(&["walks", "--graph", PATH4, "--rule", "agen6"])), 4);
    // 5 unfinished: the budget runs out
    assert_eq!(code(&run(&["play", "--graph", PATH4, "--rule", "sigma", "--model", "paper", "--budget", "10"])), 5);
}

#[test]
fn a_table_file_may_carry_comments_and_blank_lines() {
    let t = Temp::new("table.txt", "\n# header\n0.10 1>0 # go\n\n0.01 0>1\n1.10 1>stop\n");
    let o = run(&["exact", "--graph", "2 0 0-1", "--k", "2", "--table", t.path()]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    assert!(stdout(&o).contains("\"stopped_at\":0"));
}

#[test]
fn the_graph_can_come_from_a_file_or_a_preset() {
    let g = Temp::new("graph.txt", "4 0\n0-1,0-2,\n1-3\n");
    let o = run(&["exact", "--graph-file", g.path(), "--rule", "agen6"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    // sigma* explores Sketch I, so every walk explores: unrefuted, after 3 deterministic and 4 random walks
    let p = run(&["walks", "--preset", "sketch1", "--rule", "sigma", "--k", "5", "--walks", "4"]);
    assert_eq!(code(&p), 4, "{}", stdout(&p));
    assert!(stdout(&p).contains("\"status\":\"unrefuted\"") && stdout(&p).contains("\"walks\":7"), "{}", stdout(&p));
}

#[test]
fn the_sketch1_preset_is_the_graph_of_the_page() {
    // the tool's copy of the preset must not drift from the one in the page
    let html = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("site").join("index.html")).unwrap();
    // the text of the sketch1 entry: after its key, after `text:`, between the quotes that follow
    let entry = &html[html.find("sketch1:").expect("the page defines the sketch1 preset")..];
    let after_key = entry[entry.find("text:").expect("the sketch1 preset has a text") + "text:".len()..].trim_start();
    let quote = after_key.chars().next().unwrap();
    assert!(quote == '"' || quote == '\'', "the preset text is a quoted string");
    let page_text = after_key[1..].split(quote).next().unwrap();
    let o = run(&["exact", "--preset", "sketch1", "--request"]);
    assert!(stdout(&o).lines().any(|l| l == format!("graph {}", page_text)), "{} vs the page: {}", stdout(&o), page_text);
}

#[test]
fn summary_is_one_line() {
    let o = run(&["exact", "--graph", TREE, "--rule", "agen6", "--summary"]);
    let text = stdout(&o);
    assert_eq!(text.lines().count(), 1, "{}", text);
    assert!(text.starts_with("explores (paper model)") && text.contains("stopped on vertex 0"), "{}", text);
    let bad = run(&["exact", "--graph", "2 0 0-1", "--k", "2", "--rule", "agen6", "--summary"]);
    assert_eq!(code(&bad), 64);
    assert!(stdout(&bad).starts_with("error: agen6 needs 6 colours"), "{}", stdout(&bad));
}

#[test]
fn request_shows_what_would_be_sent_without_running_it() {
    let o = run(&["play", "--graph", TREE, "--rule", "agen6", "--prefer", "1,2,3,0", "--request"]);
    assert_eq!(code(&o), 0);
    let text = stdout(&o);
    for line in ["cmd play", "k 6", "graph 4 0 0-1,0-2,1-3", "default agen6", "prefer 1 2 3 0"] {
        assert!(text.lines().any(|l| l == line), "missing {:?} in {:?}", line, text);
    }
    assert!(!text.contains("status"), "nothing is run");
    // edge pieces separated by spaces (or split over lines) are joined, not silently dropped
    let spaced = run(&["exact", "--graph", "3 0 0-1, 1-2, 0-2", "--rule", "agen6", "--request"]);
    assert!(stdout(&spaced).lines().any(|l| l == "graph 3 0 0-1,1-2,0-2"), "{}", stdout(&spaced));
    assert_eq!(code(&run(&["exact", "--graph", "1 0", "--rule", "agen6"])), 0, "a single vertex has no edges");
}

#[test]
fn answer_looks_up_one_row() {
    let o = run(&["answer", "--rule", "agen6", "--row", "4.001000"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let json = stdout(&o);
    assert!(json.contains("\"paint\":2") && json.contains("\"target\":-2"), "{}", json);
    assert_eq!(code(&run(&["answer", "--rule", "agen6"])), 64, "--row is required");
}

#[test]
fn usage_errors_exit_64_and_explain() {
    let cases: [&[&str]; 7] = [
        &[],
        &["frobnicate"],
        &["exact", "--rule", "agen6"],
        &["exact", "--graph", TREE, "--bogus"],
        &["exact", "--graph", TREE, "--cap", "many"],
        &["exact", "--graph", TREE, "--k"],
        &["exact", "--preset", "nowhere"],
    ];
    for args in cases {
        let o = run(args);
        assert_eq!(code(&o), 64, "{:?}", args);
        assert!(stderr(&o).contains("explore:") && stderr(&o).contains("usage:"), "{:?}: {}", args, stderr(&o));
    }
    // an engine error is reported too
    let o = run(&["exact", "--graph", "3 0 0-1", "--rule", "agen6"]);
    assert_eq!(code(&o), 64, "{}", stdout(&o));
    assert!(stdout(&o).contains("\"status\":\"error\""));
    // help is not an error
    let h = run(&["--help"]);
    assert_eq!(code(&h), 0);
    assert!(stdout(&h).contains("usage:") && stdout(&h).contains("exit status"));
}

#[test]
fn a_request_file_is_sent_exactly_as_written() {
    let req = "cmd play\nk 6\ngraph 3 0 0-1,1-2\ndefault agen6\nprefer 0 1 2\n";
    let f = Temp::new("request.req", req);
    let via_file = run(&["--request-file", f.path()]);
    let via_args = run(&["play", "--graph", "3 0 0-1,1-2", "--rule", "agen6", "--prefer", "0 1 2"]);
    assert_eq!(code(&via_file), 0, "{}", stderr(&via_file));
    assert_eq!(stdout(&via_file), stdout(&via_args), "the same request, the same answer");
    // it takes no command, and a missing file is a usage error
    assert_eq!(code(&run(&["play", "--request-file", f.path()])), 64);
    assert_eq!(code(&run(&["--request-file", "no-such-file.req"])), 64);
}

#[test]
fn prefer_must_be_vertex_numbers() {
    let o = run(&["play", "--graph", TREE, "--rule", "agen6", "--prefer", "1 two 0"]);
    assert_eq!(code(&o), 64, "{}", stdout(&o));
    assert!(stdout(&o).contains("\"two\"") || stdout(&o).contains("two is not a vertex number"), "{}", stdout(&o));
    // commas work as separators, a vertex outside the graph is still an error
    assert_eq!(code(&run(&["play", "--graph", TREE, "--rule", "agen6", "--prefer", "1,2,3,0"])), 0);
    assert_eq!(code(&run(&["play", "--graph", TREE, "--rule", "agen6", "--prefer", "1,9"])), 64);
}

#[test]
fn files_written_by_windows_tools_are_read_or_explained() {
    let bom = |text: &str| -> Vec<u8> { [&[0xEF, 0xBB, 0xBF][..], text.as_bytes()].concat() };
    // UTF-8 with a byte order mark (Notepad, `Out-File -Encoding utf8`) works for all three file options
    let g = Temp::bytes("bom-graph.txt", &bom("4 0 0-1,0-2,1-3"));
    assert_eq!(code(&run(&["exact", "--graph-file", g.path(), "--rule", "agen6"])), 0);
    let t = Temp::bytes("bom-table.txt", &bom("0.10 1>0\n0.01 0>1\n1.10 1>stop\n"));
    assert_eq!(code(&run(&["exact", "--graph", "2 0 0-1", "--k", "2", "--table", t.path()])), 0);
    let r = Temp::bytes("bom.req", &bom("cmd exact\nk 6\ngraph 3 0 0-1,1-2\ndefault agen6\n"));
    assert_eq!(code(&run(&["--request-file", r.path()])), 0);
    // UTF-16 (Windows PowerShell's `>`) is named, with the way out
    let utf16: Vec<u8> = [&[0xFF, 0xFE][..], &"4 0 0-1".encode_utf16().flat_map(|u| u.to_le_bytes()).collect::<Vec<u8>>()].concat();
    let u = Temp::bytes("utf16.txt", &utf16);
    let o = run(&["exact", "--graph-file", u.path(), "--rule", "agen6"]);
    assert_eq!(code(&o), 64);
    assert!(stderr(&o).contains("UTF-16") && stderr(&o).contains("Out-File -Encoding utf8"), "{}", stderr(&o));
    // anything else that is not UTF-8 is said so
    let bad = Temp::bytes("latin1.txt", &[0x34, 0x20, 0xC3, 0x28]);
    let o = run(&["exact", "--graph-file", bad.path(), "--rule", "agen6"]);
    assert_eq!(code(&o), 64);
    assert!(stderr(&o).contains("not valid UTF-8"), "{}", stderr(&o));
}

#[test]
fn options_that_do_not_belong_to_the_command_are_errors() {
    let cases: [&[&str]; 6] = [
        &["exact", "--graph", TREE, "--rule", "agen6", "--walks", "5"],
        &["exact", "--graph", TREE, "--rule", "agen6", "--budget", "100"],
        &["play", "--graph", TREE, "--rule", "agen6", "--cap", "2000"],
        &["walks", "--graph", TREE, "--rule", "agen6", "--prefer", "1"],
        &["exact", "--graph", TREE, "--rule", "agen6", "--row", "4.001000"],
        &["answer", "--graph", TREE, "--rule", "agen6", "--row", "4.001000"],
    ];
    for args in cases {
        let o = run(args);
        assert_eq!(code(&o), 64, "{:?}", args);
        assert!(stderr(&o).contains("does not apply") || stderr(&o).contains("takes no graph"), "{:?}: {}", args, stderr(&o));
    }
    // each option is still accepted by the commands that read it
    assert_eq!(code(&run(&["exact", "--graph", TREE, "--rule", "agen6", "--cap", "5000"])), 0);
    assert_eq!(code(&run(&["walks", "--graph", TREE, "--rule", "agen6", "--walks", "3", "--budget", "500"])), 4);
    assert_eq!(code(&run(&["play", "--graph", TREE, "--rule", "agen6", "--budget", "500"])), 0);
}

#[test]
fn numbers_outside_the_engines_limits_are_errors_not_adjusted() {
    let bad: [&[&str]; 6] = [
        &["exact", "--graph", TREE, "--rule", "agen6", "--cap", "999"],
        &["exact", "--graph", TREE, "--rule", "agen6", "--cap", "12000001"],
        &["walks", "--graph", TREE, "--rule", "agen6", "--walks", "100001"],
        &["play", "--graph", TREE, "--rule", "agen6", "--budget", "9"],
        &["walks", "--graph", TREE, "--rule", "agen6", "--budget", "5000001"],
        &["exact", "--graph", TREE, "--rule", "agen6", "--k", "7"],
    ];
    for args in bad {
        let o = run(args);
        assert_eq!(code(&o), 64, "{:?}", args);
        assert!(stderr(&o).contains("must be between"), "{:?}: {}", args, stderr(&o));
    }
    // the limits themselves are fine
    assert_eq!(code(&run(&["exact", "--graph", TREE, "--rule", "agen6", "--cap", "1000"])), 0);
    assert_eq!(code(&run(&["play", "--graph", TREE, "--rule", "agen6", "--budget", "10"])), 5);
    assert_eq!(code(&run(&["walks", "--graph", TREE, "--rule", "agen6", "--walks", "0"])), 4);
}

#[test]
fn a_closed_pipe_does_not_hide_the_outcome() {
    // `explore ... | head -c 0`: the reader goes away before the answer is written.  The exit status is
    // still the outcome's (0, explores), not a panic (101) from a failed print.
    let mut child = Command::new(env!("CARGO_BIN_EXE_explore"))
        .args(["exact", "--preset", "sketch1", "--rule", "agen6"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("the explore binary runs");
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert!(!String::from_utf8_lossy(&out.stderr).contains("panicked"), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn a_line_break_in_an_option_cannot_add_request_lines() {
    // without the check `--rule "sigma\nmodel paper"` sends two protocol lines
    let o = run(&["exact", "--graph", PATH4, "--rule", "sigma\nmodel paper", "--request"]);
    assert_eq!(code(&o), 64, "it printed the request: {}", stdout(&o));
    assert!(stderr(&o).contains("--rule") && stderr(&o).contains("single line"), "{}", stderr(&o));
    for args in [
        &["exact", "--graph", PATH4, "--rule", "sigma", "--model", "classic\ncap 5"][..],
        &["answer", "--rule", "agen6", "--row", "4.001000\ncmd exact"][..],
        &["exact", "--graph", PATH4, "--rule", "sigma\r\ncap 5"][..],
        &["exact", "--graph", PATH4, "--rule", "sig\tma"][..],
    ] {
        let o = run(args);
        assert_eq!(code(&o), 64, "{:?}", args);
        assert!(stderr(&o).contains("single line"), "{:?}: {}", args, stderr(&o));
    }
    // ordinary values, including a rule with parentheses and commas, are untouched
    let ok = run(&["exact", "--graph", PATH4, "--rule", "sweep(0,4,0)", "--request"]);
    assert_eq!(code(&ok), 0);
    assert!(stdout(&ok).lines().any(|l| l == "default sweep(0,4,0)"), "{}", stdout(&ok));
}

#[test]
fn a_request_file_takes_no_other_request_options() {
    let f = Temp::new("alone.req", "cmd exact\nk 6\ngraph 3 0 0-1,1-2\ndefault agen6\n");
    let table = Temp::new("alone-table.txt", "0.10 1>0\n");
    for extra in [&["--cap", "5000"][..], &["--rule", "sigma"], &["--graph", "3 0 0-1,1-2"], &["--k", "6"], &["--model", "classic"], &["--table", table.path()], &["--walks", "3"], &["--budget", "50"], &["--prefer", "1"], &["--row", "0.1"]] {
        let mut args = vec!["--request-file", f.path()];
        args.extend_from_slice(extra);
        let o = run(&args);
        assert_eq!(code(&o), 64, "{:?}: {}", extra, stdout(&o));
        assert!(stderr(&o).contains("--request-file is used alone"), "{:?}: {}", extra, stderr(&o));
    }
    // the options about output still go with it
    assert_eq!(code(&run(&["--request-file", f.path(), "--summary"])), 0);
    assert!(stdout(&run(&["--request-file", f.path(), "--request"])).contains("default agen6"));
}

#[test]
fn two_rules_on_one_table_line_are_an_error_not_a_silent_loss() {
    let t = Temp::new("twice.txt", "0.10 1>0 0.01 0>stop\n");
    let o = run(&["exact", "--graph", "2 0 0-1", "--k", "2", "--table", t.path()]);
    assert_eq!(code(&o), 64, "{}", stdout(&o));
    assert!(stdout(&o).contains("bad table line"), "{}", stdout(&o));
}

#[test]
fn the_algorithms_of_the_second_paper_bring_their_colours_and_explore_their_classes() {
    // (rule, its colours, a graph of its class): a 5-cycle, a bridge with a 4-cycle, the clique K4
    for (rule, k, graph) in [("atc3", 3, "5 0 0-1,1-2,2-3,3-4,0-4"), ("ac4", 4, "5 0 0-1,1-2,2-3,3-4,1-4"), ("aus5", 5, "4 0 0-1,0-2,0-3,1-2,1-3,2-3")] {
        // without --k the rule's own number of colours goes into the request
        let req = run(&["exact", "--graph", graph, "--rule", rule, "--request"]);
        assert!(stdout(&req).lines().any(|l| l == format!("k {}", k)), "{}: {}", rule, stdout(&req));
        let o = run(&["exact", "--graph", graph, "--rule", rule, "--summary"]);
        assert_eq!(code(&o), 0, "{}: {}", rule, stdout(&o));
        assert!(stdout(&o).starts_with("explores (paper model)") && stdout(&o).contains("stopped on vertex 0"), "{}: {}", rule, stdout(&o));
        // one colour fewer is an error that names the rule and its number
        let few = run(&["exact", "--graph", graph, "--k", &(k - 1).to_string(), "--rule", rule, "--summary"]);
        assert_eq!(code(&few), 64, "{}", rule);
        assert!(stdout(&few).starts_with(&format!("error: {} needs {} colours", rule, k)), "{}: {}", rule, stdout(&few));
    }
    // outside the class of A_TC3 it fails: a triangle with a pendant vertex, started on a vertex of the triangle that is
    // not the one the pendant hangs on (three colours cannot explore every subcubic pseudotree: Theorem 13 of the paper)
    let outside = run(&["exact", "--graph", "4 0 0-1,1-2,0-2,2-3", "--rule", "atc3", "--summary"]);
    assert_eq!(code(&outside), 1, "{}", stdout(&outside));
    // the help names them
    let help = stdout(&run(&["--help"]));
    for name in ["atc3", "ac4", "aus5", "agen6"] {
        assert!(help.contains(name), "--help does not mention {}", name);
    }
}

const DIAMOND: &str = "4 2 0-1,0-2,0-3,1-2,1-3";

#[test]
fn two_agents_explore_the_diamond_that_a_us5_alone_fails() {
    // the diamond (K4 minus an edge) is outside A_US5's class: one agent fails from this start, two agents explore it
    let one = run(&["exact", "--graph", DIAMOND, "--rule", "aus5", "--summary"]);
    assert_eq!(code(&one), 1, "{}", stdout(&one));
    let two = run(&["exact", "--graph", DIAMOND, "--agents", "2", "--summary"]);
    assert_eq!(code(&two), 0, "{}", stdout(&two));
    assert_eq!(stdout(&two).trim(), "explores (paper model, 2 agents), 78 positions, stopped on vertex 2");
    // naming the rule is optional, and a2c5 with two agents sets its own colours and request lines
    let req = stdout(&run(&["exact", "--graph", DIAMOND, "--agents", "2", "--request"]));
    for line in ["agents 2", "default a2c5", "k 5"] {
        assert!(req.lines().any(|l| l == line), "{}: {}", line, req);
    }
}

#[test]
fn two_agents_play_and_answer() {
    let o = run(&["play", "--graph", "3 0 0-1,1-2", "--agents", "2", "--prefer", "1 2 0"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let json = stdout(&o);
    assert!(json.contains("\"agents\":2") && json.contains("\"stopped_at\":0"), "{}", json);
    assert_eq!(json.matches("{\"agent\":").count(), 17, "the hand trace of the path has 17 steps");
    // the answer for one observation: both agents on a head with a candidate waiting and no mark left: rule 4, paint 1, target 4
    let a = run(&["answer", "--agents", "2", "--row", "4.11001@h"]);
    assert_eq!(code(&a), 0);
    assert!(stdout(&a).contains("\"paint\":1,\"target\":4,\"rule\":4"), "{}", stdout(&a));
}

#[test]
fn two_agents_refuse_what_is_for_one_agent() {
    for (args, text) in [
        (vec!["exact", "--graph", PATH4, "--agents", "2", "--rule", "aus5"], "two agents run the rule a2c5, a2c4 or a2c4n, not aus5"),
        (vec!["walks", "--graph", PATH4, "--agents", "2"], "`walks` is for one agent"),
        (vec!["exact", "--graph", PATH4, "--rule", "a2c5"], "a2c5 is a two-agent rule: add --agents 2"),
        (vec!["exact", "--graph", PATH4, "--agents", "3"], "--agents must be between 1 and 2"),
        (vec!["exact", "--graph", PATH4, "--agents", "2", "--k", "4", "--summary"], "error: a2c5 needs 5 colours"),
    ] {
        let o = run(&args);
        assert_eq!(code(&o), 64, "{:?}: {}", args, stdout(&o));
        assert!(stderr(&o).contains(text) || stdout(&o).contains(text), "{:?}: {} {}", args, stderr(&o), stdout(&o));
    }
    let t = Temp::new("two-agents-table.txt", "0.1 1>0\n");
    let o = run(&["exact", "--graph", PATH4, "--agents", "2", "--table", t.path()]);
    assert_eq!(code(&o), 64);
    assert!(stderr(&o).contains("--table is for one agent"), "{}", stderr(&o));
    let help = stdout(&run(&["--help"]));
    assert!(help.contains("a2c5") && help.contains("--agents"), "--help does not mention the two-agent rule");
}

#[test]
fn two_agents_that_act_together_run_the_four_colour_sheet() {
    // the diamond from a tip, which the older sheet got stuck on, is explored by every adversary
    let two = run(&["exact", "--graph", DIAMOND, "--agents", "2", "--rule", "a2c4", "--summary"]);
    assert_eq!(code(&two), 0, "{}", stdout(&two));
    assert_eq!(stdout(&two).trim(), "explores (paper model, 2 agents), 81 positions, stopped on vertex 2");
    // the rule brings its own number of colours and request lines
    let req = stdout(&run(&["exact", "--graph", DIAMOND, "--agents", "2", "--rule", "a2c4", "--request"]));
    for line in ["agents 2", "default a2c4", "k 4"] {
        assert!(req.lines().any(|l| l == line), "{}: {}", line, req);
    }
    // a play of the path: 16 joint steps, each with both agents' actions (the hand trace in joint.rs)
    let o = run(&["play", "--graph", "3 0 0-1,1-2", "--agents", "2", "--rule", "a2c4", "--prefer", "1 2 0"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let json = stdout(&o);
    assert!(json.contains("\"stopped_at\":0") && json.matches("\"second\":{").count() == 16, "{}", json);
    // one row is not enough to answer: a rule reads both agents' views
    let a = run(&["answer", "--agents", "2", "--rule", "a2c4", "--row", "1.0100@h"]);
    assert!(stdout(&a).contains("no answer for one row"), "{}", stdout(&a));
    // one colour fewer is an error that names the rule and its number; the rule is for two agents only
    let few = run(&["exact", "--graph", PATH4, "--agents", "2", "--rule", "a2c4", "--k", "3", "--summary"]);
    assert_eq!(code(&few), 64);
    assert!(stdout(&few).starts_with("error: a2c4 needs 4 colours"), "{}", stdout(&few));
    let one = run(&["exact", "--graph", PATH4, "--rule", "a2c4"]);
    assert_eq!(code(&one), 64);
    assert!(stderr(&one).contains("a2c4 is a two-agent rule: add --agents 2"), "{}", stderr(&one));
    assert!(stdout(&run(&["--help"])).contains("a2c4"), "--help does not mention a2c4");
}

#[test]
fn two_agents_that_do_not_communicate_run_the_neighbour_sheet() {
    // the diamond from a tip is explored by every adversary
    let two = run(&["exact", "--graph", DIAMOND, "--agents", "2", "--rule", "a2c4n", "--summary"]);
    assert_eq!(code(&two), 0, "{}", stdout(&two));
    assert_eq!(stdout(&two).trim(), "explores (paper model, 2 agents), 67 positions, stopped on vertex 2");
    // the rule brings its own number of colours and request lines
    let req = stdout(&run(&["exact", "--graph", DIAMOND, "--agents", "2", "--rule", "a2c4n", "--request"]));
    for line in ["agents 2", "default a2c4n", "k 4"] {
        assert!(req.lines().any(|l| l == line), "{}: {}", line, req);
    }
    // a play of the path: 16 steps, one agent each (the hand trace in two.rs)
    let o = run(&["play", "--graph", "3 0 0-1,1-2", "--agents", "2", "--rule", "a2c4n"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let json = stdout(&o);
    assert!(json.contains("\"stopped_at\":0"), "{}", json);
    assert_eq!(json.matches("{\"agent\":").count(), 16, "the hand trace of the path has 16 steps");
    // the two agents run different rules, so one row has no single answer
    let a = run(&["answer", "--agents", "2", "--rule", "a2c4n", "--row", "0.2000@h"]);
    assert!(stdout(&a).contains("no single answer"), "{}", stdout(&a));
    // one colour fewer is an error that names the rule and its number; the rule is for two agents only
    let few = run(&["exact", "--graph", PATH4, "--agents", "2", "--rule", "a2c4n", "--k", "3", "--summary"]);
    assert_eq!(code(&few), 64);
    assert!(stdout(&few).starts_with("error: a2c4n needs 4 colours"), "{}", stdout(&few));
    let one = run(&["exact", "--graph", PATH4, "--rule", "a2c4n"]);
    assert_eq!(code(&one), 64);
    assert!(stderr(&one).contains("a2c4n is a two-agent rule: add --agents 2"), "{}", stderr(&one));
    assert!(stdout(&run(&["--help"])).contains("a2c4n"), "--help does not mention a2c4n");
}

#[test]
fn directed_play_respects_arcs_and_undirected_play_can_reverse() {
    let args = ["play", "--graph", "3 1 0->1,1->2", "--rule", "chasewhite", "--directed"];
    let forward = run(&args);
    assert_eq!(code(&forward), 1, "{}", stdout(&forward));
    assert!(stdout(&forward).contains("\"directed\":true"));
    assert!(stdout(&forward).contains("\"options\":[2],\"next\":2"));
    assert!(stdout(&forward).contains("\"unvisited\":[0]"));

    let both = run(&["play", "--graph", "2 1 0-1", "--rule", "chasewhite"]);
    assert_eq!(code(&both), 0);
    assert!(stdout(&both).contains("\"options\":[0],\"next\":0"));
}

#[test]
fn largest_workbench_graph_plays_and_walks_with_vertex_255() {
    let edges = (1..256).map(|v| format!("{}->{}", v - 1, v)).collect::<Vec<_>>();
    let graph = format!("256 0 {}", edges.join(","));
    let played = run(&["play", "--graph", &graph, "--rule", "chasewhite", "--directed", "--prefer", "255"]);
    assert_eq!(code(&played), 0, "{}", stdout(&played));
    assert!(stdout(&played).contains("\"n\":256,\"large\":true"));
    assert!(stdout(&played).contains("\"next\":255"));
    let walked = run(&["walks", "--graph", &graph, "--rule", "chasewhite", "--walks", "2"]);
    assert_eq!(code(&walked), 4, "{}", stdout(&walked));
    assert!(stdout(&walked).contains("\"walks\":5"));
    assert_eq!(code(&run(&["exact", "--graph", &graph, "--rule", "chasewhite"])), 64);
    assert_eq!(code(&run(&["play", "--graph", "257 0"])), 64);
}

#[test]
fn timing_controls_joint_roles_and_faults_are_reported() {
    let base = ["play", "--graph", "2 0 0-1", "--agents", "2", "--rule", "a2c4"];
    let sync = run(&[&base[..], &["--timing", "sync"]].concat());
    assert_eq!(code(&sync), 0, "{}", stdout(&sync));
    assert!(stdout(&sync).contains("\"second\":"));
    let asynchronous = run(&[&base[..], &["--timing", "async"]].concat());
    assert_eq!(code(&asynchronous), 0, "{}", stdout(&asynchronous));
    assert!(!stdout(&asynchronous).contains("\"second\":"));
    assert!(stdout(&asynchronous).contains("\"timing\":\"async\""));

    let crash = run(&["exact", "--graph", "1 0", "--agents", "2", "--faults", "crash:0:0"]);
    assert_eq!(code(&crash), 0, "{}", stdout(&crash));
    assert!(stdout(&crash).contains("\"crashed\":0"));
    assert!(stdout(&crash).contains("\"faults\":{\"type\":\"crash\",\"agent\":0,\"step\":0}"));
    let args = [&base[..], &["--timing", "async", "--faults", "byzantine:0:7", "--budget", "12"]].concat();
    let faulty = run(&args);
    assert!(stdout(&faulty).contains("\"target\":-5"));
    assert!(stdout(&faulty).contains("\"type\":\"byzantine\""));
    assert_eq!(stdout(&faulty), stdout(&run(&args)));
    assert_eq!(code(&run(&[&base[..], &["--faults", "crash:2:0"]].concat())), 64);
}

#[test]
fn whiteboard_reads_writes_and_saturates_without_altering_colour_rows() {
    let table = Temp::new("whiteboard-table", "0.10000@0 0>stay@1\n0.10000@1 0>0@0\n");
    for cmd in ["exact", "play"] {
        let output = run(&[cmd, "--graph", "2 0 0->1", "--whiteboard", "1", "--table", table.path()]);
        assert_eq!(code(&output), 0, "{}", stdout(&output));
        assert!(stdout(&output).contains("\"whiteboard\":{\"bits\":1,\"max\":1,\"values\":[0,0]}"));
        assert!(stdout(&output).contains("\"next\":1"));
    }
    let visit = run(&["play", "--graph", "2 1 0->1", "--rule", "chasewhite", "--whiteboard", "2"]);
    assert_eq!(code(&visit), 1);
    assert!(stdout(&visit).contains("\"values\":[0,3]"));
    assert_eq!(code(&run(&["play", "--graph", "2 0 0-1", "--whiteboard", "17"])), 64);
}

#[test]
fn table_files_cannot_inject_request_keys() {
    for text in [" end # close\ncap 12000000\n", "table\n", "walks 99999\n", "budget\n", "0.10 1>0\rmodel paper\n"] {
        let table = Temp::new("unsafe-table.txt", text);
        let out = run(&["exact", "--graph", PATH4, "--cap", "1000", "--table", table.path(), "--request"]);
        assert_eq!(code(&out), 64, "{text:?}");
        assert!(stdout(&out).is_empty());
        assert!(stderr(&out).contains("--table line 1"), "{}", stderr(&out));
    }
}
