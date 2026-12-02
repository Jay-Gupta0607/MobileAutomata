use std::io::Write;
use std::process::{Command, Stdio};

fn run(protocol: &str) -> Vec<String> {
    let mut cli = Command::new(env!("CARGO_BIN_EXE_dma_cli")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    cli.stdin.take().unwrap().write_all(protocol.as_bytes()).unwrap();
    let output = cli.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap().lines().map(str::to_owned).collect()
}

#[test]
fn directed_edge_labels_are_used_at_arrival_and_never_allow_reverse_traversal() {
    let output = run(
        "cmd build\ngraph custom\ngraph.n 3\nedges 0.0->1.7,1.0->2.0\nstrategy basic\ntermination never\n---\ncmd step\ncount 2\n---\ncmd step",
    );
    assert!(output[0].contains("\"directedEdges\":[0,1]"));
    assert!(output[1].contains("\"cur\":2"));
    assert!(output[1].contains("\"input\":\"(7, 1, e)\""));
    assert!(output[2].contains("\"status\":\"No transition\""));
    assert!(output[2].contains("\"moves\":2"));
}

#[test]
fn a_custom_rule_can_name_a_sparse_directed_exit() {
    let output = run("cmd build\ngraph custom\ngraph.n 2\nedges 0.7->1.4\nset start abstain 7\n---\ncmd step");
    assert!(output[1].contains("\"cur\":1"));
    assert!(output[1].contains("\"entry\":4"));
    assert!(output[1].contains("\"moves\":1"));
}

#[test]
fn temporal_schedule_blocks_then_retries_the_whole_action_and_resets() {
    let output = run("cmd build\ngraph path\ngraph.n 3\ntemporal 0-1:2:1\n---\ncmd step\n---\ncmd step\n---\ncmd reset\n---\ncmd step");
    assert!(output[0].contains("\"dynamics\":\"temporal\""));
    assert!(output[1].contains("\"status\":\"Edge unavailable\""));
    assert!(output[1].contains("\"cur\":0,\"start\":0,\"entry\":null,\"carried\":1"));
    assert!(output[1].contains("\"steps\":1,\"moves\":0"));
    assert!(output[2].contains("\"cur\":1"));
    assert!(output[2].contains("\"pebbles\":[0]"));
    assert_eq!(output[1], output[4]);

    let interval = run("cmd build\ngraph cycle\ngraph.n 3\nstart 1\ndynamics 1-interval\nstrategy basic\ntermination never\nset start abstain 1\n---\ncmd step\n---\ncmd step");
    assert!(interval[1].contains("\"status\":\"Edge unavailable\""), "{}", interval[1]);
    assert!(interval[2].contains("\"cur\":2"));
}

#[test]
fn agents_share_pebbles_in_round_robin_order_and_reset_to_their_starts() {
    let output = run("cmd build\ngraph path\ngraph.n 3\nagents 3\nstarts 0,0,2\ntermination never\n---\ncmd step\n---\ncmd step\n---\ncmd step\n---\ncmd reset");
    assert!(output[0].contains("\"visited\":2"));
    assert!(output[1].contains("\"activeAgent\":0"));
    assert!(output[2].contains("\"activeAgent\":1"));
    assert!(output[2].contains("drop (no-op: full)"));
    assert!(output[3].contains("\"activeAgent\":2"));
    assert!(output[3].contains("\"pebbles\":[0,2]"));
    assert!(output[4].contains("\"cur\":2,\"start\":2,\"entry\":null,\"carried\":1"));
    assert!(output[4].contains("\"pebbles\":[]"));
}

#[test]
fn starts_infer_team_size_and_directed_presets_warn() {
    let output = run("cmd build\ngraph custom\ngraph.n 2\nedges 0.0->1.0,1.0->0.0\nstarts 0,1\nsvg 0");
    assert!(output[0].contains("\"agents\":[{\"cur\":0,\"start\":0"));
    assert!(output[0].contains("{\"cur\":1,\"start\":1"));
    assert!(output[0].contains("Standard strategy presets assume undirected graphs"));
}
