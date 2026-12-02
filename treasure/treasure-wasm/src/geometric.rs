//! Discrete geometric search. One tick gives each agent its speed in unit moves,
//! in simultaneous substeps. Discovery requires an honest agent to occupy the target.

use crate::hunt::{mix, MoveMode, TreasureMotion};
use crate::{js, opt, Request};
use std::collections::BTreeSet;
use std::fmt::Write;

#[derive(Default, Debug)]
pub(crate) struct Options {
    pub domain: Option<String>,
    pub communication: Option<String>,
    pub radius: Option<String>,
    pub sender: Option<String>,
    pub speeds: Option<String>,
    pub faults: Option<String>,
}

impl Options {
    pub fn present(&self) -> bool {
        self.domain.is_some() || self.communication.is_some() || self.radius.is_some() || self.sender.is_some() || self.speeds.is_some() || self.faults.is_some()
    }
}

type Point = (i64, i64);
const DIRECTIONS: [Point; 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

#[derive(Clone, Copy)]
enum Domain {
    Line,
    Plane,
}

impl Domain {
    fn name(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Plane => "plane",
        }
    }

    fn point(self, text: &str) -> Result<Point, String> {
        let bad = || format!("{} treasure: expected {}", self.name(), if matches!(self, Self::Line) { "x" } else { "x,y" });
        let (x, y) = match self {
            Self::Line => (text, "0"),
            Self::Plane => text.split_once(',').ok_or_else(bad)?,
        };
        Ok((x.trim().parse().map_err(|_| bad())?, y.trim().parse().map_err(|_| bad())?))
    }
}

#[derive(Clone, Copy)]
enum Communication {
    FaceToFace,
    Range(u64),
    SenderReceiver(usize),
    Wireless,
}

impl Communication {
    fn name(self) -> &'static str {
        match self {
            Self::FaceToFace => "f2f",
            Self::Range(_) => "range",
            Self::SenderReceiver(_) => "sr",
            Self::Wireless => "wireless",
        }
    }

    fn reaches(self, source_id: usize, from: &Agent, to: &Agent) -> bool {
        // Unit grid segments can intersect at a shared endpoint at the same
        // time, or halfway through a swap on the same segment.
        let swap = from.previous == to.position && to.previous == from.position;
        match self {
            Self::FaceToFace => from.position == to.position || swap,
            Self::Range(r) => swap || from.position.0.abs_diff(to.position.0)
                .saturating_add(from.position.1.abs_diff(to.position.1)) <= r,
            Self::SenderReceiver(sender) => source_id == sender,
            Self::Wireless => true,
        }
    }
}

#[derive(Clone, Copy)]
enum Fault {
    None,
    Crash(usize, u64),
    Byzantine(usize, Byzantine),
}

impl Fault {
    fn parse(text: &str, agents: usize) -> Result<Self, String> {
        let bad = || format!("faults: expected none, crash:<agent>:<tick> or byzantine:<agent>:<seed>[:silent], with agent in 0..{agents}");
        if text == "none" {
            return Ok(Self::None);
        }
        let (kind, fields) = text.split_once(':').ok_or_else(bad)?;
        let (id, param) = fields.split_once(':').ok_or_else(bad)?;
        let id = id.parse().ok().filter(|&id| id < agents).ok_or_else(bad)?;
        match kind {
            "crash" => Ok(Self::Crash(id, param.parse().map_err(|_| bad())?)),
            "byzantine" => {
                let (seed, silent) = match param {
                    "silent" => ("0", true),
                    _ => param.strip_suffix(":silent").map_or((param, false), |seed| (seed, true)),
                };
                Ok(Self::Byzantine(id, Byzantine { seed: seed.parse().map_err(|_| bad())?, silent }))
            }
            _ => Err(bad()),
        }
    }
}

struct Route {
    leg: u32,
    left: u64,
}

impl Route {
    fn new() -> Self {
        Self { leg: 0, left: 1 }
    }

    fn next(&mut self, domain: Domain, id: usize, position: Point) -> Point {
        let direction = match domain {
            Domain::Line => {
                let target = (1i64 << self.leg) * if (self.leg as usize + id) % 2 == 0 { 1 } else { -1 };
                if position.0 + (target - position.0).signum() == target {
                    self.leg += 1;
                }
                ((target - position.0).signum(), 0)
            }
            Domain::Plane => {
                let direction = DIRECTIONS[(self.leg as usize + id) % 4];
                self.left -= 1;
                if self.left == 0 {
                    self.leg += 1;
                    self.left = u64::from(self.leg / 2 + 1);
                }
                direction
            }
        };
        (position.0 + direction.0, position.1 + direction.1)
    }
}

#[derive(Clone, Copy)]
struct Byzantine {
    seed: u32,
    silent: bool,
}

struct Agent {
    position: Point,
    previous: Point,
    route: Route,
    speed: u8,
    distance: u64,
    crashed: bool,
    byzantine: Option<Byzantine>,
    located: Option<Point>,
    heard: Option<Point>,
    received_report: bool,
    received_false_report: bool,
}

impl Agent {
    fn new(speed: u8) -> Self {
        Self {
            position: (0, 0),
            previous: (0, 0),
            route: Route::new(),
            speed,
            distance: 0,
            crashed: false,
            byzantine: None,
            located: None,
            heard: None,
            received_report: false,
            received_false_report: false,
        }
    }

    fn advance(&mut self, domain: Domain, id: usize) {
        self.distance += 1;
        self.position = match self.byzantine {
            None => self.route.next(domain, id, self.position),
            Some(fault) => {
                let roll = mix(fault.seed ^ mix(self.distance as u32)) as usize;
                let (dx, dy) = match domain {
                    Domain::Line => DIRECTIONS[2 * (roll % 2)],
                    Domain::Plane => DIRECTIONS[roll % 4],
                };
                (self.position.0 + dx, self.position.1 + dy)
            }
        };
    }

    fn report(&self, gossip: bool) -> Option<Point> {
        if self.crashed {
            return None;
        }
        match self.byzantine {
            Some(fault) if fault.silent => None,
            Some(_) => Some((self.position.0 + 1, self.position.1)),
            None => self.located.or(if gossip { self.heard } else { None }),
        }
    }

    fn honest_live(&self) -> bool {
        !self.crashed && self.byzantine.is_none()
    }
}

struct Search {
    domain: Domain,
    communication: Communication,
    agents: Vec<Agent>,
    target: Point,
    first_found: Option<(usize, u64, u8, Point)>,
    verified: BTreeSet<Point>,
    ticks: u64,
}

impl Search {
    fn observe(&mut self, active: bool, substep: u8) {
        if active {
            for (i, agent) in self.agents.iter_mut().enumerate() {
                if !agent.honest_live() {
                    continue;
                }
                if agent.position == self.target {
                    agent.located = Some(self.target);
                    self.verified.insert(self.target);
                    self.first_found.get_or_insert((i, self.ticks, substep, self.target));
                } else if agent.heard == Some(agent.position) {
                    agent.heard = None;
                }
            }
        }
        // Agents forward coordinates over face-to-face meetings and check
        // sightings by visiting coordinates along their own routes. Snapshot
        // outgoing reports so a new claim can be relayed on a later substep.
        let gossip = matches!(self.communication, Communication::FaceToFace);
        let mut incoming = [None; 16];
        for (i, source) in self.agents.iter().enumerate() {
            let Some(claim) = source.report(gossip) else { continue };
            for (j, receiver) in self.agents.iter().enumerate() {
                if i != j && receiver.honest_live() && self.communication.reaches(i, source, receiver) {
                    // The score records truth independently of the receiver.
                    // The receiver sees only the coordinate, from any sender.
                    let verified = self.verified.contains(&claim);
                    let (heard, any_true, any_false) = incoming[j].get_or_insert((claim, false, false));
                    *heard = claim;
                    *any_true |= verified;
                    *any_false |= !verified;
                }
            }
        }
        for (agent, report) in self.agents.iter_mut().zip(incoming) {
            if let Some((claim, verified, unverified)) = report {
                agent.heard = Some(claim);
                agent.received_report |= verified;
                agent.received_false_report |= unverified;
            }
        }
    }

    fn crash(&mut self, fault: Fault) {
        if let Fault::Crash(id, tick) = fault {
            if tick == self.ticks {
                self.agents[id].crashed = true;
            }
        }
    }

    fn finished(&self) -> bool {
        self.first_found.is_some()
            && self.agents.iter().filter(|a| a.honest_live()).all(|a| a.located.is_some() || a.received_report)
    }

    fn move_target(&mut self, motion: TreasureMotion, seed: u32) {
        if let Some((index, mode)) = motion.departure(self.ticks) {
            let length = match self.domain {
                Domain::Line => 2,
                Domain::Plane => 4,
            };
            let d = match mode {
                MoveMode::Forward => 0,
                MoveMode::Bounce => 2 * ((index - 1) % 2) as usize,
                MoveMode::Random => (mix(seed ^ mix(index as u32)) % length) as usize * (4 / length as usize),
            };
            self.target.0 = self.target.0.saturating_add(DIRECTIONS[d].0);
            self.target.1 = self.target.1.saturating_add(DIRECTIONS[d].1);
        }
    }

    fn json(&self, fault: &str, motion: TreasureMotion) -> String {
        let discovery = self.first_found.map_or("null".to_string(), |(id, tick, substep, (x, y))| {
            format!("{{\"agent\":{id},\"tick\":{tick},\"substep\":{substep},\"position\":[{x},{y}]}}")
        });
        let mut output = format!(
            "{{\"status\":\"ok\",\"domain\":\"{}\",\"communication\":\"{}\",\"faults\":{},\"ticks\":{},\"treasure\":[{},{}],\"found\":{},\"discovery\":{},\"treasureActive\":{},\"agents\":[",
            self.domain.name(), self.communication.name(), js(fault), self.ticks, self.target.0, self.target.1, self.first_found.is_some(), discovery, self.ticks >= motion.delay,
        );
        for (id, a) in self.agents.iter().enumerate() {
            if id > 0 {
                output.push(',');
            }
            let _ = write!(output,
                "{{\"id\":{id},\"position\":[{},{}],\"speed\":{},\"distance\":{},\"crashed\":{},\"byzantine\":{},\"located\":{},\"receivedReport\":{},\"receivedFalseReport\":{}}}",
                a.position.0, a.position.1, a.speed, a.distance, a.crashed, a.byzantine.is_some(), a.located.is_some(), a.received_report, a.received_false_report,
            );
        }
        let radius = match self.communication {
            Communication::Range(r) => Some(r),
            _ => None,
        };
        let _ = write!(output, "],\"radius\":{}", opt(radius));
        if let Communication::SenderReceiver(sender) = self.communication {
            let _ = write!(output, ",\"sender\":{sender}");
        }
        let _ = write!(output, ",\"allInformed\":{}}}", self.finished());
        output
    }
}

/// `cmd geometric`: domain line|plane, treasure x or x,y, speeds 1,2,... (one
/// per agent), communication f2f|sr|range|wireless, radius (range, default 2), faults
/// as above, and count/max (ticks, default 256, at most 100000).
pub(crate) fn run(request: &Request) -> Result<String, String> {
    let options = &request.geometric;
    let domain = match options.domain.as_deref().unwrap_or("line") {
        "line" => Domain::Line,
        "plane" => Domain::Plane,
        _ => return Err("domain: expected line or plane".into()),
    };
    let target = domain.point(request.treasure.as_deref().ok_or("geometric search requires a treasure coordinate")?)?;
    let speeds: Result<Vec<u8>, _> = options.speeds.as_deref().unwrap_or("1").split(',').map(|s| s.trim().parse()).collect();
    let speeds = speeds
        .ok()
        .filter(|s| s.len() <= 16 && s.iter().all(|v| (1..=32).contains(v)))
        .ok_or("speeds: expected 1 to 16 comma-separated speeds in 1..=32")?;
    let mode = options.communication.as_deref().unwrap_or("f2f");
    let communication = match mode {
        "f2f" => Communication::FaceToFace,
        "sr" if options.radius.is_none() => Communication::SenderReceiver(
            options.sender.as_deref().unwrap_or("0").parse::<usize>().ok().filter(|&id| id < speeds.len())
                .ok_or("sender: expected an agent ID")?
        ),
        "range" | "radius" | "sr" => Communication::Range(
            options.radius.as_deref().unwrap_or("2").parse().map_err(|_| "radius: expected a nonnegative integer")?
        ),
        "wireless" => Communication::Wireless,
        _ => return Err("communication: expected f2f, sr, range, or wireless".into()),
    };
    if options.radius.is_some() && !matches!(communication, Communication::Range(_)) {
        return Err("radius requires communication range".into());
    }
    if options.sender.is_some() && !matches!(communication, Communication::SenderReceiver(_)) {
        return Err("sender requires communication sr".into());
    }
    let fault_text = options.faults.as_deref().unwrap_or("none");
    let fault = Fault::parse(fault_text, speeds.len())?;
    let max_speed = *speeds.iter().max().unwrap();
    let mut search = Search { domain, communication, target, agents: speeds.into_iter().map(Agent::new).collect(), first_found: None, verified: BTreeSet::new(), ticks: 0 };
    if let Fault::Byzantine(id, seed) = fault {
        search.agents[id].byzantine = Some(seed);
    }

    let motion = request.motion(TreasureMotion::default());
    search.crash(fault);
    search.observe(motion.delay == 0, 0);
    let budget = request.count.unwrap_or(256).min(100_000);
    while search.ticks < budget && !search.finished() {
        for substep in 1..=max_speed {
            for (id, agent) in search.agents.iter_mut().enumerate() {
                agent.previous = agent.position;
                if substep <= agent.speed {
                    agent.advance(domain, id);
                }
            }
            search.observe(search.ticks >= motion.delay, substep);
            if search.finished() {
                break;
            }
        }
        search.ticks += 1;
        if !search.finished() {
            search.crash(fault);
            search.move_target(motion, request.seed.unwrap_or(1));
            for agent in &mut search.agents {
                agent.previous = agent.position;
            }
            search.observe(search.ticks >= motion.delay, 0);
        }
    }
    Ok(search.json(fault_text, motion))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn cow_path_hits_doubling_endpoints_in_alternating_directions() {
        let mut route = Route::new();
        let mut at = (0, 0);
        for step in 1..=22 {
            at = route.next(Domain::Line, 0, at);
            if let Some(expected) = [(1, 1), (4, -2), (10, 4), (22, -8)].iter().find(|(i, _)| *i == step) {
                assert_eq!(at, (expected.1, 0));
            }
        }
    }

    #[test]
    fn square_spiral_covers_the_first_rings_without_revisiting_cells() {
        let mut route = Route::new();
        let mut at = (0, 0);
        let mut seen = BTreeSet::from([at]);
        for _ in 0..48 {
            at = route.next(Domain::Plane, 0, at);
            assert!(seen.insert(at));
        }
        assert!((-3..=3).all(|x| (-3..=3).all(|y| seen.contains(&(x, y)))));
    }

    #[test]
    fn crossing_counts_as_a_meeting_in_f2f_and_zero_radius_range() {
        for (target, ticks) in [(10, 16), (-8, 8), (4, 4)] {
            for mode in ["f2f", "range\nradius 0"] {
                let response = crate::handle(&format!("cmd geometric\nspeeds 4,1\ntreasure {target}\ncommunication {mode}"));
                assert!(response.contains(&format!("\"ticks\":{ticks},")), "{response}");
                assert!(response.contains("\"allInformed\":true"), "{response}");
            }
        }
    }

    #[test]
    fn sender_reports_globally_but_receivers_do_not_transmit() {
        let base = "cmd geometric\nspeeds 4,1\ntreasure 4\ncount 3\n";
        for (mode, informed) in [
            ("sr", true), ("sr\nsender 1", false), ("range\nradius 0", false),
            ("radius\nradius 10", true), ("sr\nradius 10", true),
        ] {
            let response = crate::handle(&format!("{base}communication {mode}"));
            assert!(response.contains(&format!("\"allInformed\":{informed}")), "{response}");
        }
    }

    #[test]
    fn crashed_agent_moves_and_silent_byzantine_does_not_report() {
        let response = crate::handle("cmd geometric\nspeeds 1\ntreasure 1\ncount 2\nfaults crash:0:0");
        assert!(response.contains("\"position\":[0,0],\"speed\":1,\"distance\":2,\"crashed\":true"), "{response}");
        assert!(response.contains("\"found\":false"));
        for (fault, disputed) in [("7", true), ("7:silent", false), ("silent", false)] {
            let response = crate::handle(&format!(
                "cmd geometric\nspeeds 1,1\ntreasure 1000\ncommunication wireless\ncount 2\nfaults byzantine:0:{fault}"
            ));
            assert_eq!(response.contains("\"receivedFalseReport\":true"), disputed, "{response}");
            assert!(response.contains("\"found\":false"));
        }
    }

    #[test]
    fn face_to_face_receivers_relay_a_claim_without_visiting_it() {
        let mut search = Search {
            domain: Domain::Line, communication: Communication::FaceToFace,
            agents: (0..3).map(|_| Agent::new(1)).collect(),
            target: (4, 0), first_found: None, verified: BTreeSet::new(), ticks: 0,
        };
        search.agents[0].position = (4, 0);
        search.agents[2].position = (1, 0);
        search.observe(true, 0);
        search.agents[0].position = (0, 0);
        search.observe(true, 0);
        assert!(search.agents[1].received_report);
        assert!(!search.agents[2].received_report);
        search.agents[1].position = (1, 0);
        search.observe(true, 0);
        assert!(search.agents[2].received_report);
        assert!(search.agents[2].located.is_none() && search.finished());
    }

}
