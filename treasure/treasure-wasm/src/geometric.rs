//! Discrete geometric search. One tick gives each live agent its speed in unit moves,
//! in simultaneous substeps. Discovery requires an honest agent to occupy the target.

use crate::hunt::{mix, MoveMode, TreasureMotion};
use crate::{js, opt, Request};
use std::fmt::Write;

#[derive(Default, Debug)]
pub(crate) struct Options {
    pub domain: Option<String>,
    pub communication: Option<String>,
    pub radius: Option<String>,
    pub speeds: Option<String>,
    pub faults: Option<String>,
}

impl Options {
    pub fn present(&self) -> bool {
        self.domain.is_some() || self.communication.is_some() || self.radius.is_some() || self.speeds.is_some() || self.faults.is_some()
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
    ShortRange(u64),
    Wireless,
}

impl Communication {
    fn name(self) -> &'static str {
        match self {
            Self::FaceToFace => "f2f",
            Self::ShortRange(_) => "sr",
            Self::Wireless => "wireless",
        }
    }

    fn reaches(self, from: Point, to: Point) -> bool {
        match self {
            Self::FaceToFace => from == to,
            Self::ShortRange(r) => from.0.abs_diff(to.0).saturating_add(from.1.abs_diff(to.1)) <= r,
            Self::Wireless => true,
        }
    }
}

#[derive(Clone, Copy)]
enum Fault {
    None,
    Crash(usize, u64),
    Byzantine(usize, u32),
}

impl Fault {
    fn parse(text: &str, agents: usize) -> Result<Self, String> {
        let bad = || format!("faults: expected none, crash:<agent>:<tick> or byzantine:<agent>:<seed>, with agent in 0..{agents}");
        if text == "none" {
            return Ok(Self::None);
        }
        let (kind, fields) = text.split_once(':').ok_or_else(bad)?;
        let (id, param) = fields.split_once(':').ok_or_else(bad)?;
        let id = id.parse().ok().filter(|&id| id < agents).ok_or_else(bad)?;
        match kind {
            "crash" => Ok(Self::Crash(id, param.parse().map_err(|_| bad())?)),
            "byzantine" => Ok(Self::Byzantine(id, param.parse().map_err(|_| bad())?)),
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

struct Agent {
    position: Point,
    route: Route,
    speed: u8,
    distance: u64,
    crashed: bool,
    byzantine: Option<u32>,
    located: bool,
    received_report: bool,
    received_false_report: bool,
}

impl Agent {
    fn new(speed: u8) -> Self {
        Self {
            position: (0, 0),
            route: Route::new(),
            speed,
            distance: 0,
            crashed: false,
            byzantine: None,
            located: false,
            received_report: false,
            received_false_report: false,
        }
    }

    fn advance(&mut self, domain: Domain, id: usize) {
        self.distance += 1;
        self.position = match self.byzantine {
            None => self.route.next(domain, id, self.position),
            Some(seed) => {
                let roll = mix(seed ^ mix(self.distance as u32)) as usize;
                let (dx, dy) = match domain {
                    Domain::Line => DIRECTIONS[2 * (roll % 2)],
                    Domain::Plane => DIRECTIONS[roll % 4],
                };
                (self.position.0 + dx, self.position.1 + dy)
            }
        };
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
    ticks: u64,
}

impl Search {
    fn observe(&mut self, active: bool, substep: u8) {
        if active {
            for (i, agent) in self.agents.iter_mut().enumerate() {
                if agent.honest_live() && agent.position == self.target {
                    agent.located = true;
                    self.first_found.get_or_insert((i, self.ticks, substep, self.target));
                }
            }
        }
        // A reported sighting is distinct from personal discovery. Direct reports from
        // discoverers and Byzantine agents are delivered to receivers within range.
        for i in 0..self.agents.len() {
            let source = &self.agents[i];
            let false_report = source.byzantine.is_some();
            if source.crashed || !(source.located || false_report) {
                continue;
            }
            let position = source.position;
            for (j, receiver) in self.agents.iter_mut().enumerate() {
                if i == j || !receiver.honest_live() || !self.communication.reaches(position, receiver.position) {
                    continue;
                }
                if false_report {
                    receiver.received_false_report = true;
                } else {
                    receiver.received_report = true;
                }
            }
        }
    }

    fn finished(&self) -> bool {
        self.first_found.is_some() && self.agents.iter().filter(|a| a.honest_live()).all(|a| a.located || a.received_report)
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
                a.position.0, a.position.1, a.speed, a.distance, a.crashed, a.byzantine.is_some(), a.located, a.received_report, a.received_false_report,
            );
        }
        let radius = match self.communication {
            Communication::ShortRange(r) => Some(r),
            _ => None,
        };
        let _ = write!(output, "],\"radius\":{},\"allInformed\":{}}}", opt(radius), self.finished());
        output
    }
}

/// `cmd geometric`: domain line|plane, treasure x or x,y, speeds 1,2,... (one
/// per agent), communication f2f|sr|wireless, radius (sr, default 2), faults
/// as above, and count/max (ticks, default 256, at most 100000).
pub(crate) fn run(request: &Request) -> Result<String, String> {
    let options = &request.geometric;
    let domain = match options.domain.as_deref().unwrap_or("line") {
        "line" => Domain::Line,
        "plane" => Domain::Plane,
        _ => return Err("domain: expected line or plane".into()),
    };
    let communication = match options.communication.as_deref().unwrap_or("f2f") {
        "f2f" => Communication::FaceToFace,
        "sr" => {
            Communication::ShortRange(options.radius.as_deref().unwrap_or("2").parse().map_err(|_| "radius: expected a nonnegative integer")?)
        }
        "wireless" => Communication::Wireless,
        _ => return Err("communication: expected f2f, sr, or wireless".into()),
    };
    if options.radius.is_some() && !matches!(communication, Communication::ShortRange(_)) {
        return Err("radius requires communication sr".into());
    }
    let target = domain.point(request.treasure.as_deref().ok_or("geometric search requires a treasure coordinate")?)?;
    let speeds: Result<Vec<u8>, _> = options.speeds.as_deref().unwrap_or("1").split(',').map(|s| s.trim().parse()).collect();
    let speeds = speeds
        .ok()
        .filter(|s| s.len() <= 16 && s.iter().all(|v| (1..=32).contains(v)))
        .ok_or("speeds: expected 1 to 16 comma-separated speeds in 1..=32")?;
    let fault_text = options.faults.as_deref().unwrap_or("none");
    let fault = Fault::parse(fault_text, speeds.len())?;
    let max_speed = *speeds.iter().max().unwrap();
    let mut search = Search { domain, communication, target, agents: speeds.into_iter().map(Agent::new).collect(), first_found: None, ticks: 0 };
    if let Fault::Byzantine(id, seed) = fault {
        search.agents[id].byzantine = Some(seed);
    }

    let motion = request.motion(TreasureMotion::default());
    if let Fault::Crash(id, 0) = fault {
        search.agents[id].crashed = true;
    }
    search.observe(motion.delay == 0, 0);
    let budget = request.count.unwrap_or(256).min(100_000);
    while search.ticks < budget && !search.finished() {
        if let Fault::Crash(id, tick) = fault {
            if tick == search.ticks {
                search.agents[id].crashed = true;
            }
        }
        if !search.agents.iter().any(Agent::honest_live) || search.finished() {
            break;
        }
        for substep in 1..=max_speed {
            for (id, agent) in search.agents.iter_mut().enumerate() {
                if !agent.crashed && substep <= agent.speed {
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
            search.move_target(motion, request.seed.unwrap_or(1));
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
}
