use std::io::Write;
use std::process::{Command, Stdio};

fn run(protocol: &str) -> Vec<String> {
    let mut cli = Command::new(env!("CARGO_BIN_EXE_treasure_cli")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    cli.stdin.take().unwrap().write_all(protocol.as_bytes()).unwrap();
    let output = cli.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap().lines().map(str::to_owned).collect()
}

#[test]
fn graph_treasure_appears_then_moves_and_returns_to_its_original_position_on_reset() {
    let output = run(
        "cmd build\ngraph path\ngraph.n 4\ntreasure 0\ntreasure_delay 1\ntreasure_move 1:bounce\n---\ncmd step\n---\ncmd step\n---\ncmd reset",
    );
    assert!(output[0].contains("\"found\":false"));
    assert!(output[0].contains("\"active\":false"));
    assert!(output[1].contains("\"active\":true"));
    assert!(output[1].contains("\"treasure\":0"));
    assert!(output[2].contains("\"treasure\":1"));
    assert!(output[3].contains("\"treasure\":0"));
    assert!(output[3].contains("\"moves\":0"));
}

#[test]
fn geometric_cli_supports_line_plane_speeds_and_each_communication_model() {
    let output = run("cmd geometric\ndomain line\ntreasure 1\nspeeds 1,2\ncount 1\ncommunication f2f\n---\ncmd geometric\ndomain line\ntreasure 1\nspeeds 1,2\ncount 1\ncommunication sr\nradius 2\n---\ncmd geometric\ndomain plane\ntreasure 1,0\nspeeds 1,2\ncount 1\ncommunication wireless");
    assert!(output[0].contains("\"found\":true"));
    assert!(output[0].contains("\"allInformed\":false"));
    assert!(output[0].contains("\"speed\":2,\"distance\":2"));
    assert!(output[1].contains("\"allInformed\":true"));
    assert!(output[1].contains("\"radius\":2"));
    assert!(output[2].contains("\"domain\":\"plane\""));
    assert!(output[2].contains("\"allInformed\":true"));
}

#[test]
fn faults_crash_or_send_false_reports_without_faking_a_discovery() {
    let output = run("cmd geometric\ntreasure 1\nspeeds 1,2\ncount 1\nfaults crash:0:0\n---\ncmd geometric\ntreasure 1000\nspeeds 1,2\ncount 1\nfaults byzantine:0:7\ncommunication wireless\n---\ncmd geometric\ntreasure 1\nfaults crash:1:0");
    assert!(output[0].contains("\"distance\":1,\"crashed\":true"));
    assert!(output[0].contains("\"found\":false"));
    assert!(output[1].contains("\"byzantine\":true"));
    assert!(output[1].contains("\"receivedFalseReport\":true"));
    assert!(output[1].contains("\"found\":false"));
    assert!(output[2].contains("\"status\":\"error\""));
}
