//! Replay uses the original integration boundaries, including controller reads.
//! Repeating those subdivisions matters for floating-point positions and aim.
use super::*;
use crate::controller::{Slice, VariableValue};
use std::collections::BTreeSet;

enum Action {
    Advance,
    Commands(Vec<Command>),
    Boundary { hz: u32, cycles: u64 },
}
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Command,
    Fire,
    Hit,
    Impact,
    System,
}

pub struct Event {
    pub time: u64,
    pub kind: Kind,
    pub detail: String,
    pub line: usize,
}

pub struct Revision {
    pub start: u64,
    pub program: Program,
    pub values: BTreeMap<String, Vec<(u64, VariableValue)>>,
    pub reads: Vec<(u64, u64)>,
    pub lines: Vec<(u64, usize)>,
}

#[derive(Default)]
pub struct Tape {
    actions: Vec<(u64, Action)>,
    pub events: Vec<Event>,
    pub(super) feed: Vec<LogEntry>,
    pub revisions: Vec<Revision>,
    next_line: bool,
}

impl Tape {
    pub(super) fn deploy(&mut self, time: u64, program: &Program) {
        self.revisions.push(Revision {
            start: time,
            program: program.clone(),
            values: BTreeMap::new(),
            reads: vec![],
            lines: vec![],
        });
        self.next_line = true;
        self.event(
            time,
            Kind::System,
            0,
            format!("{} deployed", program.language.name()),
        );
    }

    pub(super) fn trace(&mut self, start: u64, period: u64, slice: &Slice) {
        let rev = self.revisions.last_mut().unwrap();
        if let Some(sample) = slice.observation_us {
            rev.reads.push((start, sample));
        }
        for &(offset, line) in &slice.lines {
            if self.next_line || rev.lines.last().is_none_or(|&(_, prev)| prev != line) {
                rev.lines.push((start + u64::from(offset) * period, line));
                self.next_line = false;
            }
        }
        for (offset, key, value) in &slice.values {
            rev.values
                .entry(key.clone())
                .or_default()
                .push((start + u64::from(*offset) * period, value.clone()));
        }
        self.next_line |= slice.done;
    }

    pub(super) fn event(&mut self, time: u64, kind: Kind, line: usize, detail: String) {
        // A controller error may precede delivery of an earlier impact in the same window.
        let index = if self.events.last().is_some_and(|event| event.time > time) {
            self.events.partition_point(|event| event.time <= time)
        } else {
            self.events.len()
        };
        self.events.insert(
            index,
            Event {
                time,
                kind,
                line,
                detail,
            },
        );
    }

    pub(super) fn advance(&mut self, end: u64) {
        self.actions.push((end, Action::Advance));
    }
    pub(super) fn boundary(&mut self, time: u64, hz: u32, cycles: u64) {
        self.actions.push((time, Action::Boundary { hz, cycles }));
    }
    pub(super) fn commands(&mut self, time: u64, line: usize, commands: &[Command]) {
        self.actions
            .push((time, Action::Commands(commands.to_vec())));
        for command in commands {
            let text = match command {
                Command::Aim(angle) => format!("Bay 1  aim {angle:.3} rad"),
                Command::AimBay { bay, angle } => format!("Bay {}  aim {angle:.3} rad", bay + 1),
                Command::FireBay(_) => continue, // Logged with outcome in integrate.
                other => format!("{other:?}"),
            };
            self.event(time, Kind::Command, line, text);
        }
    }

    pub fn revision(&self, time: u64) -> usize {
        self.revisions
            .partition_point(|r| r.start <= time)
            .saturating_sub(1)
    }
    pub fn visit(
        &self,
        time: u64,
        forward: bool,
        breaks: Option<&BTreeSet<(usize, usize)>>,
    ) -> Option<u64> {
        let mut found = None;
        for (index, rev) in self.revisions.iter().enumerate() {
            let include = |line| breaks.is_none_or(|points| points.contains(&(index, line)));
            if forward {
                let i = rev.lines.partition_point(|&(t, _)| t <= time);
                if let Some(&(t, _)) = rev.lines[i..].iter().find(|&&(_, l)| include(l)) {
                    return Some(t);
                }
            } else {
                let i = rev.lines.partition_point(|&(t, _)| t < time);
                if let Some(&(t, _)) = rev.lines[..i].iter().rev().find(|&&(_, l)| include(l)) {
                    found = Some(t)
                }
            }
        }
        found
    }
}

impl Combat {
    pub fn replay_at(&self, time: u64) -> Combat {
        self.replay_with_history(time, |_| {})
    }
    pub fn replay_with_history(&self, time: u64, mut sample: impl FnMut(&Combat)) -> Combat {
        let time = time.min(self.now_us);
        let tape = self
            .tape
            .as_ref()
            .expect("Only live encounters can be replayed");
        let mut world = Combat::initial(self.level, self.ship);
        if time > 0 && time <= 6_000_000 {
            sample(&world);
        }
        for (at, action) in &tape.actions {
            if *at > time {
                break;
            }
            match action {
                Action::Advance => world.advance_to(*at),
                Action::Commands(commands) => {
                    world.queued.clone_from(commands);
                    world.integrate(0.);
                }
                Action::Boundary { hz, cycles } => {
                    world.clock_hz = *hz;
                    world.cycles = *cycles;
                    world.tick += 1;
                    world.launch_due();
                    if *at < time && time - *at <= 6_000_000 {
                        sample(&world);
                    }
                }
            }
        }
        // Interpolation to a scrub position never feeds back into the next seek.
        world.advance_to(time);
        world.observe();
        let rev = &tape.revisions[tape.revision(time)];
        world.program = rev.program.clone();
        let line = rev.lines.partition_point(|&(at, _)| at <= time);
        if line > 0 {
            world.active_line = rev.lines[line - 1].1;
        }
        for (key, changes) in &rev.values {
            let count = changes.partition_point(|(at, _)| *at <= time);
            if count > 0 {
                let (at, value) = &changes[count - 1];
                world
                    .variable_values
                    .insert(key.clone(), (value.clone(), *at));
            }
        }
        let count = tape.feed.partition_point(|entry| entry.time_us <= time);
        world.logs = tape.feed[..count].iter().rev().take(80).cloned().collect();
        world
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn compare(live: &Combat) {
        let view = live.replay_at(live.now_us);
        assert!(view.runtime.is_none() && view.tape.is_none());
        assert_eq!(view.tick, live.tick);
        assert_eq!(view.energy, live.energy);
        assert_eq!(view.turret, live.turret);
        assert_eq!(view.controls.heading, live.controls.heading);
        assert_eq!(view.beam, live.beam);
        assert_eq!(view.hull, live.hull);
        assert_eq!((view.kills, view.shots), (live.kills, live.shots));
        assert_eq!(view.contacts.len(), live.contacts.len());
        for (a, b) in view.contacts.iter().zip(&live.contacts) {
            assert_eq!((a.id, a.pos, a.vel), (b.id, b.pos, b.vel));
        }
        for (a, b) in view.extra_bays.iter().zip(&live.extra_bays) {
            assert_eq!(
                (a.heading, a.desired_heading, a.beam),
                (b.heading, b.desired_heading, b.beam)
            );
        }
        assert_eq!(view.markers.len(), live.markers.len());
        for (key, m) in &live.markers {
            assert_eq!(view.markers[key].world_heading, m.world_heading);
            assert_eq!(view.markers[key].distance, m.distance);
        }
    }
    #[test]
    fn replay_preserves_spiral_motion_commands_and_impacts() {
        let mut sim = Combat::with_ship(Level::DeadReckoning, crate::loadout::ShipClass::Bastion);
        sim.pending = Some(
            controller::compile(
                r#"
laser = ship.weapons.bay_2
laser.set_desired_heading(0.4)
lay_point_marker("test",1.0,100)
for i in range(10):
    laser.fire()
sleep(50)
"#,
            )
            .unwrap(),
        );
        for i in 0..700 {
            if i == 4 {
                sim.clock_hz = 1000;
            }
            sim.step();
            if i % 23 == 0 {
                compare(&sim);
            }
            if sim.complete {
                break;
            }
        }
        assert!(sim.complete && sim.hull == 0.);
        compare(&sim);
        let tape = sim.tape.as_ref().unwrap();
        assert!(
            tape.events
                .iter()
                .any(|e| e.detail.contains("INSUFFICIENT_ENERGY"))
        );
        assert!(tape.events.iter().any(|e| e.kind == Kind::Impact));
        let shot = tape.events.iter().find(|e| e.kind == Kind::Fire).unwrap();
        assert_eq!(sim.replay_at(shot.time - 1).shots, 0);
        assert_eq!(sim.replay_at(shot.time).shots, 1);
        compare(&sim);
    }

    #[test]
    fn replay_revisions_values_and_scheme() {
        let mut sim = Combat::default();
        sim.pending = Some(controller::compile("x = 1\nx = 2\nsleep(3)").unwrap());
        for _ in 0..4 {
            sim.step();
        }
        let switch = sim.now_us;
        sim.pending = Some(
            controller::compile_language("(laser-fire!) (sleep 3)", controller::Language::Scheme)
                .unwrap(),
        );
        for _ in 0..20 {
            sim.step();
        }
        compare(&sim);
        let tape = sim.tape.as_ref().unwrap();
        assert_ne!(tape.revision(switch - 1), tape.revision(switch));
        let old = &tape.revisions[tape.revision(switch - 1)];
        let new = &tape.revisions[tape.revision(switch)];
        let changes = old.values.values().find(|v| v[0].1.name == "x").unwrap();
        assert_eq!(changes[0].1.display, "1");
        assert_eq!(changes[1].1.display, "2");
        assert!(changes[0].0 < changes[1].0);
        assert_eq!(new.program.language, controller::Language::Scheme);
        assert!(new.values.is_empty() && !new.lines.is_empty() && !new.reads.is_empty());
        assert_eq!(sim.shots, 1);
        assert_eq!(sim.replay_at(switch - 1).shots, 0);
    }
}
