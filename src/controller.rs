//! Player languages and the shared command protocol.
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    Python,
    Scheme,
}
impl Language {
    pub fn name(self) -> &'static str {
        match self {
            Self::Python => "Python",
            Self::Scheme => "Scheme",
        }
    }
    pub fn extension(self) -> &'static str {
        match self {
            Self::Python => "py",
            Self::Scheme => "scm",
        }
    }
    pub fn starter(self) -> &'static str {
        match self {
            Self::Python => STARTER,
            Self::Scheme => SCHEME_STARTER,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Program {
    pub source: String,
    pub language: Language,
}
pub fn compile(source: &str) -> Result<Program, String> {
    compile_language(source, Language::Python)
}
pub fn compile_language(source: &str, language: Language) -> Result<Program, String> {
    if source.trim().is_empty() {
        return Err("Enter a controller before deploying.".into());
    }
    if source.len() > 64 * 1024 {
        return Err("Controller exceeds 64 KiB.".into());
    }
    Ok(Program {
        source: source.into(),
        language,
    })
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum Command {
    Aim(f32),
    AimBay { bay: usize, angle: f32 },
    FireBay(usize),
    PointMarker { id: String, heading: f32, dist: f32 },
    AngleMarker { id: String, heading: f32 },
    ClearMarker(String),
    ClearAllMarkers,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VariableValue {
    pub name: String,
    pub scope: String,
    pub kind: String,
    pub display: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Slice {
    #[serde(default)]
    pub used: u32,
    #[serde(default)]
    pub wake_us: Option<u64>,
    #[serde(default)]
    pub values: Vec<(u32, String, VariableValue)>,
    #[serde(default)]
    pub observation_us: Option<u64>,
    #[serde(default)]
    pub commands: Vec<Command>,
    #[serde(default)]
    pub lines: Vec<(u32, usize)>,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub error: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct FireResult {
    pub timestamp: f64,
    pub reason: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Request {
    pub fire_result: Option<FireResult>,
    pub now_us: u64,
    pub cycle_us: u64,
    pub cycles: u64,
    pub budget: u32,
    pub snapshot: crate::sim::Snapshot,
}
pub const STARTER: &str = include_str!("starter.py");
pub const SCHEME_STARTER: &str = r#"; Repeats with the latest observation.
(unless (null? targets)
  (let ((target (car targets)))
    (laser-set-desired-heading! (target-bearing target))
    (when (< (target-distance target) 780.0)
      (laser-fire!))))
"#;
pub const DEBUG_API: &[(&str, &str)] = &[
    (
        "get_latest_data",
        "get_latest_data() • Current immutable sample, 2 cycles. Call data(), target() or laser() to refresh. Lost contacts return None.",
    ),
    (
        "clock",
        "clock.time() • Simulation seconds. clock.cycles() • Total processor cycles spent.",
    ),
    (
        "sleep",
        "sleep(seconds) • Suspend for simulated seconds without spending cycles.",
    ),
    (
        "sleep_until",
        "sleep_until(seconds) • Resume at an absolute simulation time. Past deadlines return immediately.",
    ),
    (
        "lay_point_marker",
        "lay_point_marker(id: str, heading, dist) • Place a debug point. Ship-relative radians: 0 ahead, clockwise; distance in metres. Replaces the same ID. 4 cycles.",
    ),
    (
        "lay_angle_marker",
        "lay_angle_marker(id: str, heading) • Place a dashed debug ray. Ship-relative radians: 0 ahead, clockwise. Replaces the same ID. 4 cycles.",
    ),
    (
        "clear_marker",
        "clear_marker(id: str) • Remove a debug marker. Unknown IDs do nothing. 4 cycles.",
    ),
    (
        "clear_all_markers",
        "clear_all_markers() • Remove all debug markers. 4 cycles.",
    ),
];
pub const API: &[(&str, &str)] = &[
    (
        "ship.weapons.bays",
        "Installed lasers in a tuple; zero-based index. Each bay has heading, shot_cost, and command methods.",
    ),
    (
        "ship.weapons.bay_1 / bay_2 / bay_3",
        "Named aliases for installed bays only. pulse_laser aliases bay_1.",
    ),
    (
        "targets",
        "Frozen list, nearest first; each target has id, distance, relative_bearing",
    ),
    (
        "ship.weapons.pulse_laser.heading",
        "Read-only ship-relative radians • 0 ahead, positive clockwise • [0, 2π)",
    ),
    (
        "ship.weapons.pulse_laser.shot_cost",
        "Energy required per shot in MJ.",
    ),
    (
        "ship.weapons.pulse_laser.set_desired_heading(angle)",
        "Ship-relative radians: 0 ahead, positive clockwise. 24 cycles; turret turns over time",
    ),
    (
        "ship.weapons.pulse_laser.fire()",
        "4 cycles. Returns FireResult(success, reason, timestamp). Success means discharged, including a miss.",
    ),
    (
        "ship.reactor.power / ship.capacitor.energy / ship.capacitor.capacity",
        "Output in MW, stored energy and maximum energy in MJ. All bays share the capacitor.",
    ),
];
pub const SCHEME_API: &[(&str, &str)] = &[
    (
        "(clock-time) / (clock-cycles)",
        "Simulation seconds and cumulative processor cycles.",
    ),
    (
        "(sleep seconds) / (sleep-until deadline)",
        "Suspend in simulation time. Deadlines are absolute seconds.",
    ),
    (
        "(get-latest-data)",
        "Immutable sample. Use data-time, data-targets, data-weapon, data-reactor-power, data-hull, data-energy and data-capacity.",
    ),
    (
        "(refresh-target t)",
        "Look up a contact by ID. Returns #f after loss.",
    ),
    (
        "(weapon-count) / (weapon-heading bay) / (weapon-shot-cost bay)",
        "Installed bay count and observations; zero-based bay indices.",
    ),
    (
        "(weapon-set-desired-heading! bay angle)",
        "Independent bay heading request; clockwise from the bow. 24 cycles.",
    ),
    (
        "(weapon-fire! bay)",
        "Independent bay firing controls. 4 cycles per command.",
    ),
    (
        "(lay-point-marker! id heading dist)",
        "String ID; ship-relative clockwise radians and metres. Replaces same ID. 4 cycles.",
    ),
    (
        "(lay-angle-marker! id heading)",
        "String ID; dashed ray in ship-relative clockwise radians. Replaces same ID. 4 cycles.",
    ),
    (
        "(clear-marker! id)",
        "Remove a marker; unknown IDs do nothing. 4 cycles.",
    ),
    (
        "(clear-all-markers!)",
        "Remove all debug markers. 4 cycles.",
    ),
    (
        "targets",
        "Frozen list, nearest first; (car targets) selects the first",
    ),
    ("(target-id target)", "Stable detected contact ID"),
    ("(target-distance target)", "Distance in metres"),
    (
        "(target-bearing target)",
        "Ship-relative radians • 0 ahead, positive clockwise",
    ),
    (
        "(laser-heading)",
        "Read-only ship-relative radians • 0 ahead, positive clockwise",
    ),
    (
        "(laser-set-desired-heading! angle)",
        "Ship-relative radians: 0 ahead, positive clockwise. 24 cycles",
    ),
    ("(laser-fire!)", "One shot, 4 cycles. Use fire-success?, fire-reason and fire-timestamp on the result."),
    ("(fire-reason result)", "#f on discharge, otherwise INSUFFICIENT_ENERGY."),
];
