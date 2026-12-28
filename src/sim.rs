pub mod recorder;
use recorder::{Tape, Kind};
use crate::controller::{self, Command, Program, Request};
use crate::runtime::Runtime;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
pub const CAPACITY_MJ: f64 = 30.0;
pub const SHOT_MJ: f64 = 5.0;
const TURRET_RAD_PER_SEC: f32 = 1.38;
pub const COIL_US: u64 = 16_000_000;
pub const JUMP_US: u64 = 4 * COIL_US;

pub fn jump_coils(time_us: u64) -> u64 {
    time_us.min(JUMP_US) / COIL_US
}

pub const DT: f32 = 0.05;
#[derive(Clone, Debug, Default)]
pub struct WeaponBay {
    pub heading: f32,
    pub desired_heading: f32,
    pub beam: Option<(Vec2, u64, bool)>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct WeaponObservation {
    pub shot_cost: f64,
    pub heading: f32,
}

#[derive(Clone, Debug)]
pub struct DebugMarker {
    pub world_heading: f32,
    pub distance: Option<f32>,
}
#[derive(Clone)]
pub struct Contact {
    pub id: u32,
    pub pos: Vec2,
    pub vel: Vec2,
    closing_speed: f32,
    tangent_speed: f32,
}
impl Contact {
    fn new(id: u32, bearing: f32, range: f32, closing_speed: f32, tangent_speed: f32) -> Self {
        let radial = Vec2::from_angle(bearing.rem_euclid(std::f32::consts::TAU));
        let pos = radial * range;
        Contact {
            id,
            pos,
            vel: -pos.normalize() * closing_speed + radial.perp() * tangent_speed,
            closing_speed,
            tangent_speed,
        }
    }
    fn advance(&mut self, dt: f32) {
        if self.tangent_speed == 0.0 {
            self.pos += self.vel * dt;
            return;
        }
        // Integrate constant radial and tangential speeds along a logarithmic spiral.
        let radius = self.pos.length();
        let remaining = radius - self.closing_speed * dt;
        if remaining <= IMPACT_RADIUS {
            self.pos = Vec2::ZERO;
            return;
        }
        let turn = self.tangent_speed / self.closing_speed * (radius / remaining).ln();
        let radial = Vec2::from_angle(turn).rotate(self.pos / radius);
        self.pos = radial * remaining;
        self.vel = -radial * self.closing_speed + radial.perp() * self.tangent_speed;
    }
}
pub(crate) const IMPACT_RADIUS: f32 = 35.0;
const IMPACT_DAMAGE: f32 = 49.0;
#[derive(Clone, Copy, Default)]
pub struct Controls {
    pub heading: f32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TargetObservation {
    pub id: u32,
    pub distance: f32,
    pub relative_bearing: f32,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub sample_us: u64,
    pub hull: f32,
    pub energy: f64,
    pub capacity: f64,
    pub power: f64,
    #[serde(default)]
    pub weapons: Vec<WeaponObservation>,
    pub targets: Vec<TargetObservation>,
    pub heading: f32,
    pub tick: u64,
}
#[derive(Clone, Copy, Default)]
pub struct LineActivity {
    pub last_tick: u64,
    pub executions: u64,
}
impl LineActivity {
    pub fn brightness(self, tick: u64) -> f32 {
        let age = tick.saturating_sub(self.last_tick) as f32 * DT;
        if age >= 2.0 {
            0.0
        } else {
            2.0_f32.powf(-age / 0.35)
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Level {
    #[default]
    Interdiction,
    Barrage,
    Crossfire,
    Priority,
    PriorityWaves,
    DeadReckoning,
    Custom(&'static crate::scenario::Plan),
}
impl Level {
    pub const ALL: [Self; 6] = [
        Self::Interdiction, Self::Barrage, Self::Crossfire,
        Self::Priority, Self::PriorityWaves, Self::DeadReckoning,
    ];

    pub fn try_plan(self) -> Result<&'static crate::scenario::Plan, &'static String> {
        use crate::scenario;
        match self {
            Self::Interdiction => scenario::INTERDICTION.as_ref(),
            Self::Barrage => scenario::BARRAGE.as_ref(),
            Self::Crossfire => scenario::CROSSFIRE.as_ref(),
            Self::Priority => scenario::PRIORITY.as_ref(),
            Self::PriorityWaves => scenario::PRIORITY_WAVES.as_ref(),
            Self::DeadReckoning => scenario::DEAD_RECKONING.as_ref(),
            Self::Custom(plan) => Ok(plan),
        }
    }
    fn plan(self) -> &'static crate::scenario::Plan {
        self.try_plan().expect("Invalid level configuration")
    }
    pub fn name(self) -> &'static str {
        &self.plan().name
    }
    pub fn cadence(self) -> &'static str {
        &self.plan().cadence
    }
    fn launch_tick(self, index: u32) -> Option<u64> {
        self.plan().launches.get(index as usize).map(|launch| launch.tick)
    }
    fn contact(self, index: u32) -> Contact {
        let launch = &self.plan().launches[index as usize];
        Contact::new(index + 1, launch.bearing, launch.range, launch.closing_speed, launch.tangential_speed)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Channel { Combat, Systems, Errors, Comms, Output }
#[derive(Clone)]
pub struct LogEntry {
    pub time_us: u64,
    pub channel: Channel,
    pub message: String,
}
#[derive(Resource)]
pub struct Combat {
    pub tape: Option<Tape>,
    pub tick: u64,
    pub level: Level,
    pub ship: crate::loadout::ShipClass,
    pub extra_bays: Vec<WeaponBay>,
    pub hull: f32,
    pub energy: f64,
    pub contacts: Vec<Contact>,
    pub controls: Controls,
    pub turret: f32,
    /// Hull orientation in world radians; independent of the weapon mount.
    pub ship_heading: f32,
    pub program: Program,
    pub pending: Option<Program>,
    runtime: Option<Runtime>,
    queued: Vec<Command>,
    pub runtime_error: Option<String>,
    pub now_us: u64,
    pub cycles: u64,
    cpu_us: u64,
    started_us: u64,
    resume_sample: Option<Snapshot>,
    // Each fire call yields the VM until its own result is returned.
    fire_result: Option<controller::FireResult>,
    pub snapshot: Snapshot,
    pub clock_hz: u32,
    pub runs: u64,
    pub last_latency: u64,
    pub kills: u32,
    pub shots: u32,
    pub logs: VecDeque<LogEntry>,
    pub beam: Option<(Vec2, u64, bool)>,
    pub complete: bool,
    pub paused: bool,
    pub markers: BTreeMap<String, DebugMarker>,
    next_id: u32,
    pub active_line: usize,
    pub line_activity: BTreeMap<usize, LineActivity>,
    pub variable_values: BTreeMap<String, (controller::VariableValue, u64)>,
}
impl Default for Combat {
    fn default() -> Self {
        Self::new(Level::Interdiction)
    }
}
impl Combat {
    pub fn new(level: Level) -> Self {
        Self::with_ship(level, crate::loadout::ShipClass::Needle)
    }
    pub fn with_ship(level: Level, ship: crate::loadout::ShipClass) -> Self {
        let mut s = Self::initial(level,ship);
        s.start_controller();
        s
    }
    pub(crate) fn start_controller(&mut self) {
        let mut tape = Tape::default();
        tape.deploy(0, &self.program);
        self.tape = Some(tape);
        match Runtime::new(&self.program) {
            Ok(runtime) => self.runtime = Some(runtime),
            Err(error) => self.runtime_error = Some(error),
        }
        self.log(Channel::Comms, &format!("{}: {}. Third impact destroys hull.",self.level.name(), self.level.cadence()));
    }
    pub(crate) fn initial(level:Level,ship:crate::loadout::ShipClass)->Self {
        let mut s = Self {
            tape: None,
            tick: 0,
            level,
            ship,
            extra_bays: vec![WeaponBay::default(); ship.spec().bays - 1],
            hull: 100.0,
            energy: CAPACITY_MJ,
            contacts: vec![],
            controls: Controls::default(),
            turret: 0.0,
            ship_heading: std::f32::consts::FRAC_PI_2,
            program: controller::compile(controller::STARTER).unwrap(),
            pending: None,
            runtime: None,
            queued: vec![],
            runtime_error: None,
            now_us: 0,
            cycles: 0,
            cpu_us: 0,
            started_us: 0,
            resume_sample: None,
            fire_result: None,
            snapshot: Snapshot {
                sample_us: 0,
                hull: 100.,
                energy: CAPACITY_MJ, capacity: CAPACITY_MJ, power: ship.spec().power_mw,
                weapons: vec![],
                targets: Vec::new(),
                heading: 0.0,
                tick: 0,
            },
            clock_hz: 500,
            runs: 0,
            last_latency: 0,
            kills: 0,
            shots: 0,
            logs: VecDeque::new(),
            beam: None,
            complete: false,
            paused: false,
            markers: BTreeMap::new(),
            next_id: 1,
            active_line: 0,
            line_activity: BTreeMap::new(),
            variable_values: BTreeMap::new(),
        };
        s.launch_due();
        s.observe();
        s
    }
}
impl Combat {
    pub fn is_running(&self) -> bool {
        self.runtime.is_some()
    }
    pub fn outcome(&self) -> &'static str {
        if self.hull <= 0.0 {
            "SHIP LOST"
        } else if self.level == Level::Interdiction {
            "JUMP COMPLETE"
        } else {
            "SECTOR CLEAR"
        }
    }

    fn log(&mut self, channel: Channel, message: &str) {
        let entry = LogEntry {time_us:self.now_us, channel, message:message.into()};
        if let Some(tape) = &mut self.tape {tape.feed.push(entry.clone());}
        self.logs.push_front(entry);
        self.logs.truncate(80);
    }
    fn launch_due(&mut self) {
        while self.level.launch_tick(self.next_id - 1) == Some(self.tick) {
            self.spawn_contact();
            if self.tick > 0 {
                self.log(Channel::Combat, &format!("M{:02}   New hostile missile track",self.next_id-1));
            }
        }
    }
    fn spawn_contact(&mut self) {
        self.contacts.push(self.level.contact(self.next_id - 1));
        self.next_id += 1;
    }
    fn observe(&mut self) {
        let mut targets: Vec<_> = self
            .contacts
            .iter()
            .filter(|contact| contact.pos.length() <= self.ship.spec().optics)
            .map(|contact| TargetObservation {
                id: contact.id,
                distance: contact.pos.length(),
                relative_bearing: ship_relative(
                    contact.pos.y.atan2(contact.pos.x),
                    self.ship_heading,
                ),
            })
            .collect();
        targets.sort_by(|a, b| a.distance.total_cmp(&b.distance).then(a.id.cmp(&b.id)));
        let weapons = std::iter::once(WeaponObservation {
            heading: ship_relative(self.turret, self.ship_heading),
            shot_cost: SHOT_MJ,
        })
        .chain(self.extra_bays.iter().map(|bay| WeaponObservation {
            heading: ship_relative(bay.heading, self.ship_heading),
            shot_cost: SHOT_MJ,
        }))
        .collect();
        self.snapshot = Snapshot {
            sample_us: self.now_us,
            hull: self.hull,
            energy: self.energy, capacity: CAPACITY_MJ, power: self.ship.spec().power_mw,
            weapons,
            targets,
            heading: ship_relative(self.turret, self.ship_heading),
            tick: self.tick,
        };
    }
    pub fn step(&mut self) {
        if self.complete || self.paused {
            return;
        }
        if let Some(program) = self.pending.take() {
            match Runtime::new(&program) {
                Ok(runtime) => {
                    self.runtime = Some(runtime);
                    self.program = program;
                    self.active_line = 0;
                    if let Some(tape)=&mut self.tape { tape.deploy(self.now_us,&self.program); }
                    self.runtime_error = None;
                    self.line_activity.clear();
                    self.variable_values.clear();
                    self.resume_sample = None;
                    self.fire_result = None;
                    self.cpu_us = self.now_us;
                    self.started_us = self.now_us;
                    self.log(Channel::Systems, "Controller deployed; new snapshot captured.");
                }
                Err(error) => {
                    if let Some(tape) = &mut self.tape {
                        tape.event(self.now_us, Kind::System, 0, error.clone());
                    }
                    self.log(Channel::Errors, &error);
                    self.runtime_error = Some(error);
                }
            }
        }
        // Bevy batches work, but each VM exchange has its own virtual time.
        let end = self.now_us + 50_000;
        let period = 1_000_000 / u64::from(self.clock_hz);
        // Changing frequency cannot retroactively complete a partial instruction.
        if self.cpu_us + period <= self.now_us {
            self.cpu_us = self.now_us;
        }
        if !self.queued.is_empty() {
            self.integrate(0.0);
        }
        while self.runtime.is_some() && self.cpu_us + period <= end {
            self.advance_to(self.cpu_us);
            self.observe();
            let budget = ((end - self.cpu_us) / period) as u32;
            let result = self.runtime.as_mut().unwrap().step(Request {
                fire_result: self.fire_result.take(),
                budget,
                snapshot: self
                    .resume_sample
                    .take()
                    .unwrap_or_else(|| self.snapshot.clone()),
                now_us: self.cpu_us,
                cycle_us: period,
                cycles: self.cycles,
            });
            match result {
                Ok(slice) => {
                    if let Some(tape)=&mut self.tape { tape.trace(self.cpu_us,period,&slice); }
                    if let Some(&(_,line))=slice.lines.last() { self.active_line=line; }
                    self.cpu_us += u64::from(slice.used) * period;
                    self.cycles += u64::from(slice.used);
                    if !slice.commands.is_empty() {
                        self.advance_to(self.cpu_us);
                        self.queued = slice.commands;
                        self.integrate(0.0);
                    }
                    for (_, key, value) in slice.values {
                        self.variable_values.insert(key, (value, self.cpu_us));
                    }
                    for (_, line) in slice.lines {
                        self.active_line = line;
                        let activity = self.line_activity.entry(line).or_default();
                        activity.last_tick = self.tick;
                        activity.executions += 1;
                    }
                    if slice.done {
                        self.runs += 1;
                        self.last_latency = self.cpu_us - self.started_us;
                        self.started_us = self.cpu_us;
                        if slice.used == 0 {
                            self.cpu_us += period;
                        }
                    }
                    if let Some(wake) = slice.wake_us {
                        self.cpu_us = self.cpu_us.max(wake);
                    }
                    if let Some(error) = slice.error {
                        if let Some(tape) = &mut self.tape {
                            tape.event(self.cpu_us.min(end), Kind::System, self.active_line, error.clone());
                        }
                        self.log(Channel::Errors, &error);
                        self.runtime_error = Some(error);
                        self.runtime = None;
                    }
                }
                Err(error) => {
                    if let Some(tape) = &mut self.tape {
                        tape.event(self.now_us, Kind::System, 0, error.clone());
                    }
                    self.log(Channel::Errors, &error);
                    self.runtime_error = Some(error);
                    self.runtime = None;
                }
            }
            // A fractional cycle can straddle a pump boundary. Keep its start
            // time so the next window accounts for it exactly once.
        }
        if self.runtime.is_some() && self.cpu_us < end {
            self.advance_to(self.cpu_us);
            self.observe();
            self.resume_sample = Some(self.snapshot.clone());
        }
        self.advance_to(end);
        if let Some(tape)=&mut self.tape { tape.boundary(self.now_us, self.clock_hz, self.cycles); }
        self.tick += 1;
        self.launch_due();
        self.observe();
        if self.hull <= 0.0 {
            self.complete = true;
            self.log(Channel::Comms, "SHIP LOST. Reset encounter to retry.");
        } else if self.level == Level::Interdiction {
            let online = jump_coils(self.now_us);
            if online > jump_coils(self.now_us - 50_000) {
                let status = format!("Jump drive  {online}/4 coils online");
                self.log(Channel::Systems, &status);
                if let Some(tape) = &mut self.tape {
                    tape.event(self.now_us, Kind::System, 0, status);
                }
            }
            if self.now_us >= JUMP_US {
                self.complete = true;
                self.log(Channel::Comms, "JUMP COMPLETE. Ship escaped.");
            }
        } else if self.level.launch_tick(self.next_id - 1).is_none() && self.contacts.is_empty() {
            self.complete = true;
            self.log(Channel::Comms, "SECTOR CLEAR. Encounter complete.");
        }
    }

    fn advance_to(&mut self, end: u64) {
        if end > self.now_us && let Some(tape)=&mut self.tape { tape.advance(end); }
        while self.now_us < end {
            let mut next = end;
            for contact in &self.contacts {
                let until_impact = ((contact.pos.length() - IMPACT_RADIUS) / contact.closing_speed * 1e6).ceil().max(1.) as u64;
                next = next.min(self.now_us + until_impact);
            }
            let seconds = (next - self.now_us) as f64 / 1e6;
            self.energy = (self.energy + self.ship.spec().power_mw * seconds).min(CAPACITY_MJ);
            let dt = (next - self.now_us) as f32 / 1e6;
            self.now_us = next;
            self.integrate(dt);
        }
    }
    fn integrate(&mut self, dt: f32) {
        if !self.queued.is_empty() && let Some(tape)=&mut self.tape {
            tape.commands(self.now_us,self.active_line,&self.queued);
        }
        let mut fire = false;
        let mut extra_fire = vec![false; self.extra_bays.len()];
        for command in std::mem::take(&mut self.queued) {
            match command {
                Command::Aim(angle) if angle.is_finite() => {
                    self.controls.heading = wrap(self.ship_heading - angle)
                }
                Command::Aim(_) => {}
                Command::AimBay { bay, angle } => {
                    if angle.is_finite() {
                        if bay == 0 {
                            self.controls.heading = wrap(self.ship_heading - angle);
                        } else if let Some(b) = self.extra_bays.get_mut(bay - 1) {
                            b.desired_heading = wrap(self.ship_heading - angle);
                        }
                    }
                }
                Command::FireBay(bay) => {
                    if bay == 0 {
                        fire = true;
                    } else if let Some(fire) = extra_fire.get_mut(bay - 1) {
                        *fire = true;
                    }
                }
                Command::PointMarker { id, heading, dist } => {
                    if heading.is_finite() && dist.is_finite() && dist >= 0.0 {
                        self.markers.insert(
                            id,
                            DebugMarker {
                                world_heading: wrap(self.ship_heading - heading),
                                distance: Some(dist),
                            },
                        );
                    }
                }
                Command::AngleMarker { id, heading } => {
                    if heading.is_finite() {
                        self.markers.insert(
                            id,
                            DebugMarker {
                                world_heading: wrap(self.ship_heading - heading),
                                distance: None,
                            },
                        );
                    }
                }
                Command::ClearMarker(id) => {
                    self.markers.remove(&id);
                }
                Command::ClearAllMarkers => self.markers.clear(),
            }
        }
        if dt > 0.0 {
            for c in &mut self.contacts {
                c.advance(dt);
            }
        }
        let count = self.contacts.len();
        self.contacts.retain(|c| c.pos.length() > IMPACT_RADIUS);
        let impacts = count - self.contacts.len();
        if impacts > 0 {
            self.hull = (self.hull - impacts as f32 * IMPACT_DAMAGE).max(0.0);
            if let Some(tape)=&mut self.tape {
                tape.event(self.now_us,Kind::Impact,0,format!("Impact ×{impacts}  hull {:.0}%",self.hull));
            }
            self.log(Channel::Combat, "IMPACT. Hull integrity reduced.");
        }
        let max_turn = TURRET_RAD_PER_SEC * dt;
        let delta = wrap(self.controls.heading - self.turret);
        self.turret += delta.clamp(-max_turn, max_turn);
        let mut bays = vec![WeaponBay {
            heading: self.turret,
            desired_heading: self.controls.heading,
            beam: self.beam,
        }];
        for bay in &mut self.extra_bays {
            bay.heading += wrap(bay.desired_heading - bay.heading).clamp(-max_turn, max_turn);
        }
        bays.append(&mut self.extra_bays);
        for (index, bay) in bays.iter_mut().enumerate() {
            let fire = if index == 0 {
                fire
            } else {
                extra_fire[index - 1]
            };
            if !fire { continue; }
            let reason = (self.energy < SHOT_MJ).then_some("INSUFFICIENT_ENERGY");
            self.fire_result = Some(controller::FireResult {
                timestamp: self.now_us as f64 / 1e6,
                reason: reason.map(String::from),
            });
            if let Some(reason)=reason {
                if let Some(tape)=&mut self.tape {
                    tape.event(self.now_us,Kind::Fire,self.active_line,format!("Bay {}  {reason}",index+1));
                }
            } else {
                self.shots += 1;
                self.energy -= SHOT_MJ;
                let hit = self
                    .contacts
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| {
                        c.pos.length() < 780.0
                            && wrap(c.pos.y.atan2(c.pos.x) - bay.heading).abs() < 0.025
                    })
                    .min_by(|(_, a), (_, b)| {
                        a.pos.length_squared().total_cmp(&b.pos.length_squared())
                    })
                    .map(|(i, _)| i);
                if let Some(tape)=&mut self.tape {
                    let result=if let Some(i)=hit {
                        format!("HIT M{:02}",self.contacts[i].id)
                    } else if let Some((contact, angle)) = self.contacts.iter()
                        .map(|c| (c, wrap(c.pos.y.atan2(c.pos.x) - bay.heading).abs()))
                        .min_by(|a,b| a.1.total_cmp(&b.1))
                    {
                        format!("MISS  closest by angle M{:02}  Δ{angle:.3} rad  {:.0} m  aim", contact.id, contact.pos.length())
                    } else { "MISS  no contacts".into() };
                    let heading=ship_relative(bay.heading,self.ship_heading);
                    tape.event(self.now_us,if hit.is_some(){Kind::Hit}else{Kind::Fire},self.active_line,
                        format!("Bay {}  {result}  {heading:.3} rad",index+1));
                }
                let end = if let Some(i) = hit {
                    let c = self.contacts.remove(i);
                    self.kills += 1;
                    self.log(Channel::Combat, &format!("M{:02}   Destroyed by laser {}", c.id,index+1));
                    c.pos
                } else {
                    Vec2::new(bay.heading.cos(), bay.heading.sin()) * 780.0
                };
                if hit.is_none() {
                    self.log(Channel::Output, &format!("Laser {} fired   ·   Miss", index+1));
                }
                bay.beam = Some((end, self.tick, hit.is_some()));
            }
        }
        let primary = bays.remove(0);
        self.beam = primary.beam;
        self.extra_bays = bays;
    }
}
/// Clockwise from the bow, in [0, 2π). World geometry remains x-east/y-north.
fn ship_relative(world_angle: f32, ship_heading: f32) -> f32 {
    let angle = (ship_heading - world_angle).rem_euclid(std::f32::consts::TAU);
    // Floating-point remainder can round a tiny negative angle up to a full turn.
    if angle >= std::f32::consts::TAU {
        0.0
    } else {
        angle
    }
}
fn wrap(a: f32) -> f32 {
    (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bearings_and_aim_use_clockwise_ship_relative_angles() {
        use std::f32::consts::{FRAC_PI_2, PI, TAU};
        for heading in [0.0, FRAC_PI_2, -0.7, 2.8] {
            let mut sim = Combat::default();
            sim.ship_heading = heading;
            sim.runtime = None;
            sim.contacts.truncate(1);
            for bearing in [0.0, FRAC_PI_2, PI, 3.0 * FRAC_PI_2, TAU - 0.01] {
                let world = heading - bearing;
                sim.contacts[0].pos = Vec2::new(world.cos(), world.sin()) * 300.0;
                sim.turret = world;
                sim.observe();
                assert!(wrap(sim.snapshot.targets[0].relative_bearing - bearing).abs() < 1e-5);
                assert!(wrap(sim.snapshot.heading - bearing).abs() < 1e-5);
                assert!((0.0..TAU).contains(&sim.snapshot.heading));
                sim.queued.push(Command::Aim(bearing));
                sim.step();
                assert!(wrap(sim.controls.heading - world).abs() < 1e-5);
            }
            for bearing in [-0.2, TAU + 0.2] {
                sim.queued.push(Command::Aim(bearing));
                sim.step();
                assert!(wrap(sim.controls.heading - (heading - bearing)).abs() < 1e-5);
            }
        }
    }
    #[test]
    fn ship_loadouts_change_tracking_bays_and_power() {
        use crate::loadout::ShipClass;
        let mut scout = Combat::with_ship(Level::Interdiction, ShipClass::Needle);
        let mut heavy = Combat::with_ship(Level::Interdiction, ShipClass::Bastion);
        assert_eq!(scout.snapshot.weapons.len(), 1);
        assert_eq!(heavy.snapshot.weapons.len(), 3);
        assert!(!scout.snapshot.targets.is_empty());
        assert!(heavy.snapshot.targets.is_empty());
        for sim in [&mut scout, &mut heavy] {
            sim.runtime = None;
            sim.energy = 0.0;
            sim.step();
        }
        assert!(heavy.energy > scout.energy);
        heavy.energy = CAPACITY_MJ;
        heavy.queued.extend((0..3).map(Command::FireBay));
        heavy.step();
        assert_eq!(heavy.shots, 3);
        heavy.queued.push(Command::AimBay { bay: 2, angle: 0.7 });
        let primary = heavy.controls.heading;
        heavy.step();
        assert_eq!(heavy.controls.heading, primary);
        assert!(
            wrap(heavy.extra_bays[1].desired_heading - (heavy.ship_heading - 0.7)).abs() < 1e-5
        );
        for class in ShipClass::ALL {
            let sim = Combat::with_ship(Level::Interdiction, class);
            assert_eq!(sim.extra_bays.len() + 1, class.spec().bays);
        }
    }
    #[test]
    fn fire_returns_discharge_and_rejection_at_command_time() {
        for (language, source) in [
            (controller::Language::Python, r#"
laser = ship.weapons.bay_2
first = laser.fire()
second = laser.fire()
assert first and first.success and first.reason is None
assert not second and not second.success and second.reason == 'INSUFFICIENT_ENERGY'
assert 0 < first.timestamp < second.timestamp <= clock.time()
sleep(5)
"#),
            (controller::Language::Scheme, r#"
(define first-shot (weapon-fire! 1))
(define second-shot (weapon-fire! 1))
(unless (and (fire-success? first-shot) (not (fire-reason first-shot))
             (not (fire-success? second-shot)) (equal? (fire-reason second-shot) "INSUFFICIENT_ENERGY")
             (< (fire-timestamp first-shot) (fire-timestamp second-shot)))
  (error "bad fire result"))
(sleep 5)
"#),
        ] {
            let mut sim = Combat::with_ship(Level::Interdiction, crate::loadout::ShipClass::Bastion);
            sim.clock_hz = 2000;
            sim.energy = SHOT_MJ;
            sim.pending = Some(controller::compile_language(source, language).unwrap());
            for _ in 0..15 { sim.step(); }
            assert!(sim.cpu_us > 5_000_000, "{language:?}: {:?}", sim.runtime_error);
            assert_eq!((sim.shots, sim.kills), (1, 0));
        }
    }

    #[test]
    fn shared_capacitor_allows_bursts_and_never_retries_a_blocked_shot() {
        let mut sim = Combat::with_ship(Level::Interdiction, crate::loadout::ShipClass::Bastion);
        sim.runtime = None;
        for bay in [0, 0, 1, 2, 1, 0, 2] {
            sim.queued.push(Command::FireBay(bay));
            sim.integrate(0.);
        }
        assert_eq!(sim.energy, 0.);
        assert_eq!(sim.fire_result.take().unwrap().reason.as_deref(), Some("INSUFFICIENT_ENERGY"));
        for _ in 0..20 { sim.step(); }
        assert_eq!(sim.shots, 6);
        assert!((sim.energy - 16.5).abs() < 1e-9);
        sim.queued.push(Command::FireBay(2));
        sim.step();
        assert_eq!(sim.shots, 7);
        for _ in 0..50 { sim.step(); }
        assert_eq!(sim.energy, CAPACITY_MJ);
    }
    #[test]
    fn marker_ids_replace_across_types_and_clear() {
        let mut sim = Combat::default();
        sim.runtime = None;
        sim.queued.push(Command::PointMarker {
            id: "test".into(),
            heading: 0.0,
            dist: 100.0,
        });
        assert!(sim.markers.is_empty());
        sim.step();
        assert_eq!(sim.markers["test"].distance, Some(100.0));
        assert!(wrap(sim.markers["test"].world_heading - sim.ship_heading).abs() < 1e-5);
        sim.queued.push(Command::AngleMarker {
            id: "test".into(),
            heading: 1.0,
        });
        sim.step();
        assert_eq!(sim.markers.len(), 1);
        assert_eq!(sim.markers["test"].distance, None);
        sim.queued.push(Command::ClearMarker("unknown".into()));
        sim.step();
        assert_eq!(sim.markers.len(), 1);
        sim.queued.push(Command::ClearMarker("test".into()));
        sim.step();
        assert!(sim.markers.is_empty());
        sim.queued.push(Command::AngleMarker {
            id: "a".into(),
            heading: 0.0,
        });
        sim.queued.push(Command::AngleMarker {
            id: "b".into(),
            heading: 1.0,
        });
        sim.queued.push(Command::ClearAllMarkers);
        sim.step();
        assert!(sim.markers.is_empty());
    }
    #[test]
    fn pause_holds_ticks_and_pending_deployment_until_resume() {
        let mut sim = Combat::default();
        sim.step();
        let tick = sim.tick;
        let runs = sim.runs;
        let snapshot_tick = sim.snapshot.tick;
        sim.paused = true;
        sim.pending = Some(controller::compile("x = 42").unwrap());
        for _ in 0..20 {
            sim.step();
        }
        assert_eq!(sim.tick, tick);
        assert_eq!(sim.runs, runs);
        assert_eq!(sim.snapshot.tick, snapshot_tick);
        assert!(sim.pending.is_some());
        sim.paused = false;
        sim.step();
        assert_eq!(sim.tick, tick + 1);
        assert!(sim.pending.is_none());
        assert_eq!(sim.program.source, "x = 42");
    }
    #[test]
    fn commands_apply_inside_window_before_invocation_finishes() {
        for (language, source) in [
            (
                controller::Language::Python,
                "ship.weapons.pulse_laser.fire()\nwhile True:\n    pass",
            ),
            (
                controller::Language::Scheme,
                "(laser-fire!) (let loop () (loop))",
            ),
        ] {
            let mut sim = Combat::default();
            sim.pending = Some(controller::compile_language(source, language).unwrap());
            sim.clock_hz = 2000;
            sim.step();
            assert_eq!(sim.shots, 1);
            assert_eq!(sim.runs, 0);
            sim.step();
            assert_eq!(sim.shots, 1, "{language:?}: {:?}", sim.runtime_error);
            assert_eq!(sim.runs, 0);
        }
    }
    #[test]
    fn invalid_deployment_keeps_the_active_program() {
        let mut sim = Combat::default();
        let original = sim.program.source.clone();
        sim.pending = Some(controller::compile("if :").unwrap());
        sim.step();
        assert!(sim.runtime_error.is_some());
        assert_eq!(sim.program.source, original);
        assert!(sim.runtime.is_some());
    }
    #[test]
    fn world_advances_while_computing() {
        let mut s = Combat {
            clock_hz: 250,
            ..Default::default()
        };
        let p = s.snapshot.targets[0].distance;
        for _ in 0..10 {
            s.step();
        }
        assert_ne!(s.snapshot.targets[0].distance, p);
        assert_ne!(s.contacts[0].pos.length(), p);
    }
    #[test]
    fn refresh_and_sleep_preserve_old_observations() {
        let mut sim = Combat::default();
        sim.clock_hz = 2000;
        sim.pending = Some(
            controller::compile(
                r#"
d = get_latest_data()
old = d.ship.weapons.bays[0]
t = d.targets[0]
old.fire()
start = clock.time()
spent = clock.cycles()
sleep(0.103)
elapsed = clock.time() - start
cost = clock.cycles() - spent
fresh = old()
assert fresh.shot_cost == old.shot_cost == 5
assert fresh.timestamp > old.timestamp
assert t().distance < t.distance and t().id == t.id
assert d().time > d.time and d.ship().hull == d.ship.hull
assert d.targets()[0].id == t.id
assert d.ship.weapons().bays()[0].shot_cost == 5
assert d.ship.reactor().power == 8.5
assert d.ship.capacitor().energy < d.ship.capacitor.energy == d.ship.capacitor.capacity
assert elapsed >= 0.103 and cost < 100
sleep_until(1.125)
assert 1.125 <= clock.time() < 1.15
old.fire()
sleep(5)
"#,
            )
            .unwrap(),
        );
        for _ in 0..20 {
            sim.step();
        }
        assert_eq!(sim.shots, 1, "{:?}", sim.runtime_error);
        for _ in 0..5 {
            sim.step();
        }
        assert!(sim.runtime_error.is_none(), "{:?}", sim.runtime_error);
        assert_eq!(sim.shots, 2);
    }

    #[test]
    fn reads_follow_processor_time_and_commands_preserve_old_observations() {
        let mut sim = Combat::default();
        sim.clock_hz = 2000;
        sim.pending = Some(controller::compile(r#"
a = get_latest_data()
b = get_latest_data()
assert 0 < b.time - a.time < 0.025
assert b.targets[0].distance < a.targets[0].distance
laser = b.ship.weapons.bay_1
laser.fire()
assert b.ship.capacitor().energy < b.ship.capacitor.energy
laser.set_desired_heading(0)
new = laser()
assert 0 < new.heading < laser.heading
sleep(2)
"#).unwrap());
        for _ in 0..5 { sim.step(); }
        assert!(sim.runtime_error.is_none(), "{:?}", sim.runtime_error);
        assert!(sim.cpu_us > 2_000_000);
    }

    #[test]
    fn clock_speed_changes_issue_time_without_changing_cycle_cost() {
        let mut results = vec![];
        for hz in [500, 1000] {
            let mut sim = Combat::default();
            sim.clock_hz = hz;
            sim.pending =
                Some(controller::compile("ship.weapons.pulse_laser.fire()\nsleep(2)").unwrap());
            for _ in 0..2 {
                sim.step();
            }
            assert_eq!(sim.shots, 1);
            results.push((sim.cycles, (0.1 - (sim.energy - (CAPACITY_MJ - SHOT_MJ)) / sim.ship.spec().power_mw) * 1e6));
        }
        assert_eq!(results[0].0, results[1].0);
        assert!((results[0].1 - 2. * results[1].1).abs() < 1.);
    }

    #[test]
    fn lost_target_refresh_does_not_follow_list_position() {
        let mut sim = Combat::default();
        sim.clock_hz = 1000;
        sim.pending = Some(controller::compile("t = targets[0]\nsleep(0.1)\nassert t() is None\nassert targets()[0].id != t.id\nsleep(3)").unwrap());
        sim.step();
        sim.contacts.clear();
        sim.spawn_contact();
        for _ in 0..6 {
            sim.step();
        }
        assert!(sim.runtime_error.is_none(), "{:?}", sim.runtime_error);
        assert!(sim.cpu_us > 3_000_000);
    }
    #[test]
    fn scheme_can_refresh_during_sleeping_controller() {
        let mut sim = Combat::default();
        sim.clock_hz = 2000;
        sim.pending = Some(controller::compile_language(
            "(define old (get-latest-data)) (sleep 0.103) (if (> (data-time (get-latest-data)) (data-time old)) (laser-fire!) (error \"stale\")) (sleep-until 3)",
            controller::Language::Scheme).unwrap());
        for _ in 0..12 {
            sim.step();
        }
        assert_eq!(sim.shots, 1, "{:?}", sim.runtime_error);
    }
    #[test]
    fn replay_is_repeatable_and_encounter_ends() {
        for language in [controller::Language::Python, controller::Language::Scheme] {
            let mut a = Combat::default();
            let mut b = Combat::default();
            a.pending = Some(controller::compile_language(language.starter(), language).unwrap());
            b.pending = a.pending.clone();
            for _ in 0..2200 {
                a.step();
                b.step();
            }
            assert!(
                a.runtime_error.is_none(),
                "{language:?}: {:?}",
                a.runtime_error
            );
            assert!(
                b.runtime_error.is_none(),
                "{language:?}: {:?}",
                b.runtime_error
            );
            assert_eq!((a.hull, a.kills, a.shots), (b.hull, b.kills, b.shots));
            assert!(a.complete, "{language:?}");
            assert!(a.hull > 0., "{language:?}");
        }
    }
    #[test]
    fn activity_fades_with_simulation_time() {
        let a = LineActivity {
            last_tick: 10,
            executions: 1,
        };
        assert_eq!(a.brightness(10), 1.0);
        assert!((a.brightness(17) - 0.5).abs() < 0.0001);
        assert_eq!(a.brightness(50), 0.0);
    }
    #[test]
    fn jump_recovery_uses_unpaused_world_time() {
        let mut sim = Combat::default();
        sim.runtime = None;
        sim.contacts.clear();
        sim.next_id = 100;
        sim.paused = true;
        sim.step();
        assert_eq!(sim.now_us, 0);
        sim.paused = false;
        for n in 1..=4 {
            for _ in 0..COIL_US / 50_000 - 1 {
                sim.step();
            }
            assert!(!sim.complete);
            assert_eq!(jump_coils(sim.now_us), n - 1);
            sim.step();
            assert_eq!(jump_coils(sim.now_us), n);
            assert_eq!(sim.complete, n == 4);
        }
        assert_eq!(sim.outcome(), "JUMP COMPLETE");
    }

    #[test]
    fn third_impact_destroys_the_ship() {
        let mut sim = Combat::default();
        sim.runtime = None;
        for expected in [51.0, 2.0, 0.0] {
            if sim.contacts.is_empty() {
                sim.spawn_contact();
            }
            sim.contacts[0].pos = Vec2::ZERO;
            sim.step();
            assert_eq!(sim.hull, expected);
            assert_eq!(sim.snapshot.hull, expected);
            assert_eq!(sim.complete, expected == 0.0);
        }
    }

    #[test]
    fn every_missile_launches_at_least_750_metres_out() {
        for level in Level::ALL {
            for index in 0..level.plan().launches.len() as u32 {
                let distance = level.contact(index).pos.length();
                assert!(distance >= 750., "{level:?} missile {index} at {distance} m");
            }
        }
    }

    #[test]
    fn barrage_spawns_more_frequently() {
        let mut original = Combat::new(Level::Interdiction);
        let mut barrage = Combat::new(Level::Barrage);
        for _ in 0..59 {
            original.step();
            barrage.step();
        }
        assert_eq!(original.next_id, 2);
        assert_eq!(barrage.next_id, 3);
        original.step();
        assert_eq!(original.next_id, 3);
    }
    #[test]
    fn barrage_encounter_terminates() {
        let mut s = Combat::new(Level::Barrage);
        for _ in 0..2400 {
            s.step();
        }
        assert!(s.complete);
    }
    #[test]
    fn target_ids_survive_sorting_and_are_never_reused() {
        let mut s = Combat::default();
        s.spawn_contact();
        let first = s.contacts[0].id;
        let second = s.contacts[1].id;
        s.contacts[1].pos = Vec2::new(10.0, 0.0);
        s.observe();
        assert_eq!(s.snapshot.targets[0].id, second);
        assert_eq!(s.snapshot.targets[0].distance, 10.0);
        assert!(
            (s.snapshot.targets[0].relative_bearing - std::f32::consts::FRAC_PI_2).abs() < 1e-5
        );
        s.contacts.retain(|c| c.id != second);
        s.spawn_contact();
        s.observe();
        assert!(s.snapshot.targets.iter().any(|t| t.id == first));
        assert!(!s.snapshot.targets.iter().any(|t| t.id == second));
        assert!(s.contacts.last().unwrap().id > second);
    }
    #[test]
    fn empty_target_list_is_safe() {
        let mut s = Combat::default();
        s.contacts.clear();
        s.observe();
        s.clock_hz = 2000;
        s.step();
        assert_eq!(s.shots, 0);
        assert_eq!(s.controls.heading, 0.0);
    }
    fn check_tactic(level: Level, source: &str, wins: bool) {
        let mut sim = Combat::new(level);
        sim.pending = Some(controller::compile(source).unwrap());
        for _ in 0..2000 {
            sim.step();
            if sim.complete { break; }
        }
        eprintln!("{} {level:?} expected win={wins} hull={} kills={} shots={} t={}", std::thread::current().name().unwrap_or(""), sim.hull, sim.kills, sim.shots, sim.tick);
        assert!(sim.runtime_error.is_none(), "{:?}", sim.runtime_error);
        assert!(sim.complete);
        assert_eq!(sim.hull > 0., wins);
        let replay = sim.replay_at(sim.now_us);
        assert_eq!(
            (replay.hull, replay.energy, replay.turret, replay.kills, replay.shots),
            (sim.hull, sim.energy, sim.turret, sim.kills, sim.shots)
        );
    }

    const AIMED: &str = r#"
while True:
    data = get_latest_data()
    laser = data.ship.weapons.pulse_laser
    if data.targets:
        target = data.targets[0]
        laser.set_desired_heading(target.relative_bearing)
        if target.distance < 780 and abs(target.relative_bearing - laser.heading) < 0.02:
            laser.fire()
"#;

    #[test]
    fn progression_barrage_requires_fire_discipline() {
        check_tactic(Level::Barrage, controller::STARTER, false);
    }
    #[test]
    fn progression_barrage_rewards_aim() {
        check_tactic(Level::Barrage, AIMED, true);
    }
    #[test]
    fn progression_crossfire_punishes_range_order() {
        check_tactic(Level::Crossfire, AIMED, false);
    }
    fn shortest_turn() -> String {
        AIMED.replace("data.targets[0]",
            "min(data.targets, key=lambda t: abs((t.relative_bearing - laser.heading + 3.141593) % 6.283186 - 3.141593))")
    }
    #[test]
    fn progression_crossfire_rewards_short_turns() {
        check_tactic(Level::Crossfire, &shortest_turn(), true);
    }

    #[test]
    fn interdiction_needs_aim() {
        let fixed = controller::STARTER.replace("laser.set_desired_heading(target.relative_bearing)", "pass");
        check_tactic(Level::Interdiction, &fixed, false);
        check_tactic(Level::Interdiction, controller::STARTER, true);
    }

    #[test]
    fn priority_defeats_short_turns() {
        check_tactic(Level::Priority, &shortest_turn(), false);
    }

    #[test]
    fn priority_defeats_farthest_first() {
        check_tactic(Level::Priority, &AIMED.replace("targets[0]", "targets[-1]"), false);
    }

    #[test]
    fn crossfire_defeats_starter() {
        check_tactic(Level::Crossfire, controller::STARTER, false);
    }

    #[test]
    fn priority_defeats_starter() {
        check_tactic(Level::Priority, controller::STARTER, false);
    }

    #[test]
    fn dead_reckoning_defeats_starter() {
        check_tactic(Level::DeadReckoning, controller::STARTER, false);
    }

    #[test]
    fn barrage_defeats_unconditional_fire() {
        let spam = AIMED.replace("if target.distance < 780 and abs(target.relative_bearing - laser.heading) < 0.02:", "if True:");
        check_tactic(Level::Barrage, &spam, false);
    }
    #[test]
    fn priority_defeats_range_order() {
        check_tactic(Level::Priority, AIMED, false);
    }

    const DEADLINES: &str = r#"
previous = {}
while True:
    d = get_latest_data()
    laser = d.ship.weapons.pulse_laser
    best = None
    soonest = 1000
    for t in d.targets:
        old = previous.get(t.id)
        previous[t.id] = t
        if old:
            speed = (old.distance - t.distance) / (t.timestamp - old.timestamp)
            eta = (t.distance - 35) / speed
            if eta < soonest:
                best = t
                soonest = eta
    if best:
        laser.set_desired_heading(best.relative_bearing)
        if best.distance < 780 and abs(laser.heading - best.relative_bearing) < 0.02:
            laser.fire()
"#;
    #[test]
    fn priority_rewards_estimated_deadlines() {
        check_tactic(Level::Priority, DEADLINES, true);
    }

    #[test]
    fn waves_reward_estimated_deadlines() {
        check_tactic(Level::PriorityWaves, DEADLINES, true);
    }

    #[test]
    fn waves_defeat_range_order() {
        check_tactic(Level::PriorityWaves, AIMED, false);
    }

    #[test]
    fn waves_defeat_short_turns() {
        check_tactic(Level::PriorityWaves, &shortest_turn(), false);
    }

    #[test]
    fn waves_defeat_farthest_first() {
        check_tactic(Level::PriorityWaves, &AIMED.replace("targets[0]", "targets[-1]"), false);
    }

    #[test]
    fn waves_vary_fast_missile_order() {
        let level = Level::PriorityWaves;
        let mut positions = [false; 4];
        let mut previous = None;
        for wave in 0..9 {
            let mut fast_count = 0;
            for slot in 0..4 {
                let index = wave * 4 + slot;
                let tick = level.launch_tick(index).unwrap();
                assert!(previous.is_none_or(|last| tick > last));
                previous = Some(tick);
                assert_eq!(tick / 170, u64::from(wave));
                if level.contact(index).closing_speed > 200. {
                    positions[slot as usize] = true;
                    fast_count += 1;
                }
            }
            assert_eq!(fast_count, 1);
        }
        assert_eq!(positions, [true; 4]);
        assert_eq!(level.launch_tick(36), None);
    }

    #[test]
    fn dead_reckoning_defeats_static_aim() {
        check_tactic(Level::DeadReckoning, AIMED, false);
    }

    #[test]
    fn dead_reckoning_rewards_lead() {
        check_tactic(Level::DeadReckoning, r#"
import math
old = None
while True:
    d = get_latest_data()
    if not d.targets:
        sleep(0.1)
        continue
    t = d.targets[0]
    laser = d.ship.weapons.pulse_laser
    if old and old.id == t.id:
        turn = (t.relative_bearing - old.relative_bearing + math.pi) % math.tau - math.pi
        rate = turn / (t.timestamp - old.timestamp)
        deadline = d.time + 0.35
        laser.set_desired_heading(t.relative_bearing + rate * 0.35)
        sleep_until(deadline - 0.024)
        laser.fire()
    old = t
"#, true);
    }
}
