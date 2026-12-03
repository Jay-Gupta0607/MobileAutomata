use crate::graph::{self, Graph};
use crate::hunt::{self, Run, SeqKind, Sequence};
use crate::protocol::{js, vertex, Engine};
use crate::{draw, protocol};

fn path_of(kind: &str, edges: &str, start: Option<&str>, treasure: Option<&str>, seq: SeqKind) -> (Vec<String>, Run) {
    let g = graph::build(kind, &[], edges).unwrap();
    let s = start.map_or(g.start, |v| vertex(&g, v, "start").unwrap());
    let t = treasure.map_or(g.treasure.unwrap_or_else(|| g.farthest(s)), |v| vertex(&g, v, "treasure").unwrap());
    let mut run = Run::new(g, s, t, seq, 1);
    let mut p = vec![run.graph.name(run.cur)];
    while run.step().is_some() {
        p.push(run.graph.name(run.cur));
    }
    (p, run)
}

#[test]
fn the_example_reproduces_the_atlas_figure() {
    let (p, run) = path_of("example", "", None, None, SeqKind::Example);
    assert_eq!(p.join(""), "sacbsadasaceft");
    assert_eq!((run.moves, run.found_phase, run.d, run.ed), (13, Some(8), 3, 7));
    let per: Vec<u64> = run.log.iter().map(|l| l.moves).collect();
    assert_eq!(per, vec![1, 2, 4, 6]);
}

#[test]
fn random_terms_match_the_javascript_engine() {
    // values printed by the atlas simulator's engine.js
    assert_eq!([0, 1, 2, 3, 0xdead_beef].map(hunt::mix), [0, 1_753_845_952, 3_507_691_905, 1_408_362_973, 3_861_431_939]);
    for (seed, n, i, want) in [(1, 8, 0, 1), (1, 8, 1, 5), (1, 8, 511, 7), (7, 16, 100, 5), (123_456, 32, 32_767, 1), (4_294_967_295, 4, 3, 3)] {
        assert_eq!(Sequence::new(SeqKind::N3, n, seed).term(i), want, "seed {} N {} i {}", seed, n, i);
    }
    assert_eq!(Sequence::new(SeqKind::N2, 16, 5).term(7), 12);
}

#[test]
fn every_family_and_sequence_finds_the_treasure() {
    for t in graph::GRAPH_TYPES {
        for seq in SeqKind::ALL {
            let (_, run) = path_of(t.key, "0-1,1-2,2-3,3-0,2-4", None, None, seq);
            assert!(run.found && run.cur == run.treasure, "{} {:?}", t.key, seq);
            run.graph.adj.iter().enumerate().for_each(|(v, row)| {
                row.iter().enumerate().for_each(|(q, &(u, r))| assert_eq!(run.graph.adj[u][r], (v, q), "{} ports", t.key))
            });
        }
    }
}

#[test]
fn custom_edge_lists() {
    let user = "32 0 0-1,0-2,2-3,0-4,2-5,3-6,0-7,5-8,0-9,6-10,9-11,6-12,12-13,4-14,6-15,15-16,0-17,2-18,11-19,18-20,4-21,17-22,4-23,6-24,16-25,3-26,16-27,18-28,17-29,15-30,19-31,3-4,6-20,5-31,1-6,11-20,13-30,9-30,5-24,6-19,9-29,22-28,9-15";
    let g = graph::build("custom", &[], user).unwrap();
    assert_eq!((g.n, g.m(), g.start), (32, 43, 0));
    assert_eq!(g.adj[0].iter().map(|e| e.0).collect::<Vec<_>>(), vec![1, 2, 4, 7, 9, 17], "ports follow the list");
    let g = graph::build("custom", &[], "0.1-1.0, 1.1-2.0 ,0.0-2.1").unwrap();
    assert_eq!(g.adj[0], vec![(2, 1), (1, 0)]);
    assert_eq!(graph::build("custom", &[], "  6 2\n0-1, 1-2 ;2-3\n3-4,4-5,5-0,0-1, ").unwrap().m(), 6);
    for bad in ["", "1 0 0-0", "201 0 0-1", "3 3 0-1,1-2", "3 0 0-1,1-3", "3 0 0-1,1-1", "3 0 0-1,1_2", "3 0", "5 0 0-1,1-2,3-4", "0.0-1.0,1-2", "0.0-1.0,0.0-2.0", "0.1-1.0"] {
        assert!(graph::build("custom", &[], bad).is_err(), "should refuse {:?}", bad);
    }
}

#[test]
fn protocol_round_trip() {
    let mut e = Engine::new();
    let mut handle = |req: &str| e.handle(req);
    assert!(handle("cmd catalog").contains("\"random\""));
    assert!(handle("cmd step").contains("no run yet"));
    let b = handle("cmd build\ngraph example\nsvg 0");
    assert!(b.contains("\"n\":8") && b.contains("\"treasure\":5") && !b.contains("\"svg\""), "{}", b);
    let s = handle("cmd step\ncount 3\nsvg 0");
    assert!(s.contains("\"moves\":3") && s.contains("\"cur\":2"), "{}", s);
    let s = handle("cmd phase\nsvg 0");
    assert!(s.contains("\"moves\":7") && s.contains("\"N\":8"), "{}", s);
    let s = handle("cmd run");
    assert!(s.contains("\"found\":true") && s.contains("\"moves\":13") && s.contains("<svg"), "{}", s);
    let s = handle("cmd place\ntreasure d\nsvg 0");
    assert!(s.contains("\"treasure\":4") && s.contains("\"moves\":0") && s.contains("\"d\":2"), "{}", s);
    let s = handle("cmd place\nstart d\nsvg 0");
    assert!(s.contains("\"found\":true") && s.contains("\"foundPhase\":1"), "{}", s);
    let s = handle("cmd ports\nportseed 7\nsvg 0");
    assert!(s.contains("\"portseed\":7") && s.contains("\"start\":4"), "{}", s);
    let s = handle("cmd sequence\nsequence n2\nseed 3\nsvg 0");
    assert!(s.contains("\"sequence\":\"n2\"") && s.contains("\"seed\":3"), "{}", s);
    assert!(handle("cmd build\ngraph nope").contains("unknown graph type"));
    assert!(handle("cmd build\ngraph path\nstart 99").contains("not in the graph"));
    assert!(handle("cmd build\ngraph custom\nedges 0-1,2-3").contains("not connected"));
    assert!(handle("cmd frob").contains("unknown cmd"));
    assert!(handle("cmd build\ngraph path\ngraph.zz 3").contains("no parameter"));
    // a failed build keeps the run there was
    assert!(handle("cmd state\nsvg 0").contains("\"sequence\":\"n2\""));
}

/// An answer without the end of the timeline, to compare a jump with a fresh run.
fn without_reached(a: &str) -> String {
    let i = a.find(",\"reached\":").unwrap_or_else(|| panic!("no reached: {}", a));
    let j = a[i + 11..].find(|c: char| !c.is_ascii_digit()).map_or(a.len(), |k| i + 11 + k);
    format!("{}{}", &a[..i], &a[j..])
}

fn moves_of(a: &str) -> u64 {
    let i = a.find("\"moves\":").unwrap() + 8;
    a[i..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap()
}

#[test]
fn back_and_goto_replay_the_moves_of_the_run() {
    // a run of 1755 moves, to the phase N = 64
    let build = "cmd build\ngraph tree\ngraph.n 40\nsequence n2\nseed 12\nsvg 0";
    let mut a = Engine::new();
    a.handle(build);
    let end = a.handle("cmd run\nsvg 0");
    let reached = moves_of(&end);
    assert!(end.contains("\"found\":true") && reached == 1755, "{}", end);
    assert!(end.contains(&format!("\"reached\":{}", reached)));
    for k in [0, 1, 63, 64, 65, reached / 3, reached / 2, reached - 1, reached, 5] {
        let mut b = Engine::new();
        b.handle(build);
        let want = b.handle(&format!("cmd step\ncount {}", k));
        let got = a.handle(&format!("cmd goto\nto {}", k));
        assert_eq!(without_reached(&got), without_reached(&want), "move {}", k);
    }
    // back, then the phase and the run from there are the ones of a fresh run
    let back = a.handle("cmd back\ncount 2\nsvg 0");
    assert_eq!(moves_of(&back), 3);
    let mut b = Engine::new();
    b.handle(build);
    b.handle("cmd step\ncount 3");
    assert_eq!(without_reached(&a.handle("cmd phase\nsvg 0")), without_reached(&b.handle("cmd phase\nsvg 0")));
    assert_eq!(a.handle("cmd run\nsvg 0"), end);
    assert_eq!(a.handle("cmd goto\nto 99999999\nsvg 0"), end);
    assert!(a.handle("cmd goto").contains("give the move"));
    assert!(a.handle("cmd goto\nto -1").contains("0 or more"));
    // a reset or a change of the run starts a new timeline
    assert!(a.handle("cmd reset\nsvg 0").contains("\"reached\":0"));
    a.handle("cmd step\ncount 9");
    assert!(a.handle("cmd sequence\nseed 4\nsvg 0").contains("\"reached\":0"));
}

#[test]
fn engines_are_independent_and_start_gives_the_same_run() {
    // two engines do not share a run, and protocol::start builds the run a build request would
    let (mut a, mut b) = (Engine::new(), Engine::new());
    a.handle("cmd build\ngraph grid\ngraph.rows 3\ngraph.cols 3");
    assert!(b.handle("cmd state").contains("no run yet"));
    let s = protocol::start("graph grid\ngraph.rows 3\ngraph.cols 3").unwrap();
    let run = &a.session().unwrap().run;
    assert_eq!((s.run.start, s.run.treasure, s.run.graph.adj.clone(), s.pos.clone()), (run.start, run.treasure, run.graph.adj.clone(), a.session().unwrap().pos.clone()));
    assert_eq!(protocol::start("graph nope").err().unwrap_or_default(), "unknown graph type nope (example, path, cycle, grid, tree, random, custom)");
    assert_eq!(protocol::start("seed x").err().unwrap_or_default(), "seed must be a whole number (got \"x\")");
}

#[test]
fn numbers_out_of_range_and_bad_lines() {
    let mut e = Engine::new();
    let mut handle = |req: &str| e.handle(req);
    handle("cmd build\ngraph example\nsvg 0");
    // seeds beyond 32 bits, or below their least value, are taken to the nearest end
    for (given, want) in [("99999999999", 4_294_967_295u64), ("99999999999999999999999", 4_294_967_295), ("-5", 1), ("0", 1), ("7", 7)] {
        let s = handle(&format!("cmd sequence\nseed {}\nsvg 0", given));
        assert!(s.contains(&format!("\"seed\":{},", want)), "seed {}: {}", given, s);
    }
    assert!(handle("cmd ports\nportseed 99999999999\nsvg 0").contains("\"portseed\":4294967295"));
    assert!(handle("cmd ports\nportseed -3\nsvg 0").contains("\"portseed\":0"));
    // graph parameters are clamped too, and the messages say what is wrong
    assert!(handle("cmd build\ngraph path\ngraph.n 99999999999999999999\nsvg 0").contains("\"n\":200,"));
    for (req, want) in [
        ("cmd sequence\nseed abc", "seed must be a whole number (got \"abc\")"),
        ("cmd sequence\nseed 1.5", "seed must be a whole number (got \"1.5\")"),
        ("cmd step\ncount -5", "count must be a whole number of moves, 0 or more (got \"-5\")"),
        ("cmd build\ngraph tree\ngraph.n abc", "graph.n must be a whole number (got \"abc\")"),
        ("cmd state\nfrob 3", "unknown line \"frob 3\""),
        ("cmd place\nstart", "start: no vertex given"),
    ] {
        let s = handle(req);
        assert!(s.contains(&js(want)), "{}: {}", req, s);
    }
}

#[test]
fn edge_lists_with_spaces_and_port_messages() {
    for (text, n, m) in [("0 - 1, 1 -2,2- 3", 4, 3), ("0 . 0 - 1 . 0 , 1.1 - 2.0", 3, 2), ("4 0  0 - 1  1 - 2  2 - 3", 4, 3)] {
        let g = graph::build("custom", &[], text).unwrap_or_else(|e| panic!("{}: {}", text, e));
        assert_eq!((g.n, g.m()), (n, m), "{}", text);
    }
    for (text, want) in [
        ("0.1-1.0", "vertex 0 has no port 0: its 1 edge must use the port 0"),
        ("0.0-1.0,0.2-2.0", "vertex 0 has no port 1: its 2 edges must use the ports 0 … 1"),
        ("0 1-2", "bad edge"),
        // numbers far out of range are refused before any arithmetic on them (they used to wrap or run out of memory)
        ("0.4294967295-1.0", "edge 0.4294967295-1.0: port 4294967295 is too large"),
        ("0.1000000-1.0", "port 1000000 is too large"),
        ("0-4294967295", "edge 0-4294967295: vertex 4294967295 is beyond the 200 vertices allowed (0 … 199)"),
        ("0-200", "vertex 200 is beyond the 200 vertices allowed"),
        ("0-18446744073709551616", "bad edge"),
    ] {
        let e = graph::build("custom", &[], text).err().unwrap_or_default();
        assert!(e.contains(want), "{}: {}", text, e);
    }
    assert!(graph::build("custom", &[], "0-199").err().unwrap_or_default().contains("not connected"));
    // a long run of spaces costs linear time
    let t0 = std::time::Instant::now();
    let g = graph::build("custom", &[], &format!("0 -{}1,1-2", " ".repeat(300_000))).unwrap();
    assert_eq!((g.n, g.m()), (3, 2));
    assert!(t0.elapsed().as_secs_f64() < 2.0, "300 000 spaces took {:?}", t0.elapsed());
}

#[test]
fn the_example_keeps_its_treasure_unless_it_is_the_start() {
    let t = |req: &str| {
        let s = Engine::new().handle(&format!("cmd build\ngraph example\n{}\nsvg 0", req));
        s.split("\"treasure\":").nth(1).and_then(|x| x.split(',').next()).unwrap_or("?").to_string()
    };
    assert_eq!(t(""), "5", "the example's t");
    assert_eq!(t("start a"), "5", "another start keeps t");
    assert_eq!(t("start t"), "2", "from t the treasure is a farthest vertex: b, at distance 4 (t d a c b)");
    assert_eq!(t("start a\ntreasure f"), "7", "a treasure given wins");
}

#[test]
fn drawn_vertices_keep_apart() {
    let mut lists: Vec<String> = Vec::new();
    // a clique with a tail: the stress layout puts the clique's vertices close together
    let mut es: Vec<String> = (0..12).flat_map(|i| (i + 1..12).map(move |j| format!("{}-{}", i, j))).collect();
    es.extend((12..30).map(|v| format!("{}-{}", v - 1, v)));
    lists.push(es.join(","));
    let mut graphs: Vec<Graph> = lists.iter().map(|l| graph::build("custom", &[], l).unwrap()).collect();
    for n in [6i64, 16, 40, 200] {
        for seed in 1..=6i64 {
            graphs.push(graph::build("random", &[("n".into(), n), ("seed".into(), seed)], "").unwrap());
        }
    }
    for g in &graphs {
        let pos = draw::layout(g);
        for i in 0..g.n {
            for j in i + 1..g.n {
                let d = ((pos[i].0 - pos[j].0).powi(2) + (pos[i].1 - pos[j].1).powi(2)).sqrt();
                assert!(d >= draw::MIN_GAP - 1.0, "n {}: vertices {} and {} are {:.1} apart", g.n, i, j, d);
            }
        }
    }
}

#[test]
fn shuffled_ports_keep_the_drawing() {
    for kind in ["tree", "random", "grid", "example"] {
        let s = protocol::start(&format!("graph {}\nportseed 99", kind)).unwrap();
        assert_ne!(s.run.graph.adj, s.base.adj, "{}: the ports are shuffled", kind);
        assert_eq!(s.pos, draw::layout(&s.base), "{}: drawn as the family is", kind);
    }
}

#[test]
fn the_marks_keep_clear_of_the_edges_and_of_each_other() {
    // every family, the start and the treasure on one vertex or two, at vertices of degree up to 4
    let mut cases = 0;
    for kind in ["example", "path", "cycle", "grid", "tree", "random"] {
        let g = graph::build(kind, &[], "").unwrap();
        let pos = draw::layout(&g);
        for v in 0..g.n {
            if g.degree(v) > 4 {
                continue;
            }
            for t in [v, g.farthest(v)] {
                let run = Run::new(g.clone(), v, t, SeqKind::N3, 1);
                let [a_s, a_star, a_v] = draw::mark_dirs(&run, &pos);
                let room = |a: f64, at: usize| draw::edge_dirs(&run, &pos, at).iter().map(|&b| draw::apart(a, b)).fold(std::f64::consts::PI, f64::min);
                let deg = 30f64.to_radians();
                assert!(room(a_s, v) >= deg && room(a_star, t) >= deg && room(a_v, t) >= deg, "{} s {} t {}: a mark is on an edge", kind, v, t);
                assert!(draw::apart(a_star, a_v) >= deg, "{} s {} t {}: the star is on v*", kind, v, t);
                if v == t {
                    assert!(draw::apart(a_s, a_star) >= deg && draw::apart(a_s, a_v) >= deg, "{} s = t = {}: s is on a mark of the treasure", kind, v);
                }
                cases += 1;
            }
        }
    }
    assert!(cases > 100, "{} cases", cases);
}
