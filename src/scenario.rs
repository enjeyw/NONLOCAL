//! Sample the complete encounter before play. Controller timing cannot affect draws.
use rand::{Rng, SeedableRng, distr::weighted::WeightedIndex};
use rand_chacha::ChaCha8Rng;
use rand_distr::{Distribution, Normal};
use serde::Deserialize;
use std::sync::LazyLock;

macro_rules! level {
    ($id:ident, $file:literal) => {
        pub static $id: LazyLock<Result<Plan, String>> = LazyLock::new(|| {
            build(include_str!(concat!("../assets/levels/", $file)))
                .map_err(|error| format!("{}: {error}", $file))
        });
    };
}
level!(INTERDICTION, "interdiction.toml");
level!(BARRAGE, "barrage.toml");
level!(CROSSFIRE, "crossfire.toml");
level!(PRIORITY, "priority.toml");
level!(PRIORITY_WAVES, "priority_waves.toml");
level!(DEAD_RECKONING, "dead_reckoning.toml");
level!(CUSTOM, "custom.toml");

#[derive(Debug, PartialEq)]
pub struct Plan {
    pub name: String,
    pub cadence: String,
    pub launches: Vec<Launch>,
}
#[derive(Debug, PartialEq)]
pub struct Launch {
    pub tick: u64,
    pub bearing: f32,
    pub range: f32,
    pub closing_speed: f32,
    pub tangential_speed: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scenario {
    name: String,
    #[serde(default)]
    seed: u64,
    #[serde(default)]
    angle_unit: AngleUnit,
    speed_scale: Option<f32>,
    wave: Wave,
}
#[derive(Deserialize, Default)]
#[serde(rename_all = "lowercase")]
enum AngleUnit {
    #[default]
    Degrees,
    Radians,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wave {
    count: u32,
    interval: Value,
    #[serde(default)]
    rotation: Value,
    #[serde(default)]
    align_first_launch: bool,
    group: Vec<Group>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    name: String,
    count: u32,
    #[serde(default)]
    launch_offset: Value,
    bearing: Value,
    range: Value,
    closing_speed: Option<Value>,
    time_to_impact: Option<Value>,
    #[serde(default)]
    tangential_speed: Value,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Value {
    Fixed(f64),
    Range([f64; 2]),
    Cycle { cycle: Vec<f64> },
    Random(Dist),
}
impl Default for Value {
    fn default() -> Self {
        Self::Fixed(0.)
    }
}

#[derive(Deserialize)]
#[serde(tag = "dist", rename_all = "snake_case", deny_unknown_fields)]
enum Dist {
    Uniform {
        min: f64,
        max: f64,
    },
    Normal {
        mean: f64,
        stddev: f64,
        min: f64,
        max: f64,
    },
    Choice {
        values: Vec<f64>,
        weights: Option<Vec<f64>>,
    },
}

impl Value {
    fn draw(
        &self,
        wave: usize,
        rng: &mut ChaCha8Rng,
        field: &str,
        low: f64,
        high: f64,
    ) -> Result<f64, String> {
        let valid = |v: f64| (low..=high).contains(&v);
        let invalid = || format!("Invalid {field}: check distribution and bounds [{low}, {high}]");
        match self {
            Self::Fixed(x) if valid(*x) => Ok(*x),
            Self::Cycle { cycle } if !cycle.is_empty() && cycle.iter().copied().all(valid) => {
                Ok(cycle[wave % cycle.len()])
            }
            Self::Range([min, max]) | Self::Random(Dist::Uniform { min, max })
                if valid(*min) && valid(*max) && min <= max =>
            {
                Ok(rng.random_range(*min..=*max))
            }
            Self::Random(Dist::Normal {
                mean,
                stddev,
                min,
                max,
            }) if valid(*min)
                && valid(*max)
                && min < max
                && stddev.is_finite()
                && *stddev > 0.
                && mean.is_finite() =>
            {
                let normal = Normal::new(*mean, *stddev).map_err(|_| invalid())?;
                // Rejection avoids a spike at either edge of the interval.
                (0..1024)
                    .map(|_| normal.sample(rng))
                    .find(|x| (min..=max).contains(&x))
                    .ok_or_else(|| {
                        format!("{field}: normal distribution has too little mass within bounds")
                    })
            }
            Self::Random(Dist::Choice { values, weights })
                if !values.is_empty() && values.iter().copied().all(valid) =>
            {
                let i = match weights {
                    None => rng.random_range(0..values.len()),
                    Some(w) if w.len() == values.len() && w.iter().sum::<f64>().is_finite() => {
                        WeightedIndex::new(w).map_err(|_| invalid())?.sample(rng)
                    }
                    _ => return Err(invalid()),
                };
                Ok(values[i])
            }
            _ => Err(invalid()),
        }
    }
}

fn build(source: &str) -> Result<Plan, String> {
    let Scenario {
        name,
        seed,
        wave,
        angle_unit,
        speed_scale,
    } = toml::from_str(source).map_err(|e| format!("{e}"))?;
    let count: u64 = wave.group.iter().map(|g| u64::from(g.count)).sum();
    if name.trim().is_empty()
        || wave.count == 0
        || count == 0
        || wave.group.iter().any(|g| g.count == 0)
        || count.saturating_mul(u64::from(wave.count)) > 4096
    {
        return Err("Use a level name, positive counts and at most 4096 contacts".into());
    }
    let scale = speed_scale.unwrap_or(1.);
    if !scale.is_finite() || scale <= 0. {
        return Err("speed_scale must be positive and finite".into());
    }
    let limit = match angle_unit {
        AngleUnit::Degrees => 360.,
        AngleUnit::Radians => std::f64::consts::TAU,
    };
    let cadence = match wave.interval {
        Value::Fixed(seconds) => format!("{count} every {seconds:.1} s"),
        _ => format!("{} scheduled", count * u64::from(wave.count)),
    };
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut pending = Vec::new();
    let (mut time, mut angle) = (0_f64, 0_f64);
    for n in 0..wave.count as usize {
        let first = pending.len();
        let mut earliest = f64::INFINITY;
        for group in &wave.group {
            for _ in 0..group.count {
                let mut draw = |v: &Value, key: &str, low, high| {
                    v.draw(n, &mut rng, key, low, high)
                        .map_err(|e| format!("{}: {e}", group.name))
                };
                let offset = draw(&group.launch_offset, "launch_offset", -3600., 3600.)?;
                earliest = earliest.min(offset);
                let base = draw(&group.bearing, "bearing", -limit, limit)?;
                let bearing = match angle_unit {
                    AngleUnit::Degrees => (angle + base)
                        .to_radians()
                        .rem_euclid(std::f64::consts::TAU)
                        as f32,
                    AngleUnit::Radians => (angle + f64::from(base as f32)) as f32,
                };
                let range = draw(&group.range, "range", 750., 100000.)? as f32;
                let closing_speed = match (&group.closing_speed, &group.time_to_impact) {
                    (Some(v), None) => draw(v, "closing_speed", 0.1, 10000.)? as f32,
                    (None, Some(v)) => {
                        (range - crate::sim::IMPACT_RADIUS)
                            / draw(v, "time_to_impact", 0.05, 3600.)? as f32
                    }
                    _ => {
                        return Err(format!(
                            "{}: set exactly one of closing_speed and time_to_impact",
                            group.name
                        ));
                    }
                } * scale;
                let tangential_speed =
                    draw(&group.tangential_speed, "tangential_speed", -10000., 10000.)? as f32
                        * scale;
                if !(0.1..=10000.).contains(&closing_speed) || tangential_speed.abs() > 10000. {
                    return Err(format!("{}: scaled speed out of range", group.name));
                }
                pending.push((
                    time + offset,
                    Launch {
                        tick: 0,
                        bearing,
                        range,
                        closing_speed,
                        tangential_speed,
                    },
                ));
            }
        }
        if wave.align_first_launch {
            for (at, _) in &mut pending[first..] {
                *at -= earliest;
            }
        }
        time += wave.interval.draw(n, &mut rng, "interval", 0.05, 3600.)?;
        let turn = wave.rotation.draw(n, &mut rng, "rotation", -limit, limit)?;
        angle += match angle_unit {
            AngleUnit::Degrees => turn,
            AngleUnit::Radians => f64::from(turn as f32),
        };
    }
    pending.sort_by(|a, b| a.0.total_cmp(&b.0));
    let start = pending[0].0.min(0.);
    let launches = pending
        .into_iter()
        .map(|(at, mut launch)| {
            launch.tick = ((at - start) * 20.).round() as u64;
            launch
        })
        .collect();
    Ok(Plan {
        name,
        cadence,
        launches,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const EXAMPLE: &str = r#"
name = "Fixture"
seed = 42
[wave]
count = 9
interval = { dist = "uniform", min = 8, max = 9 }
rotation = -100
[[wave.group]]
name = "Group"
count = 4
launch_offset = { dist = "choice", values = [-0.2, 0.1, 0.75], weights = [1, 2, 6] }
bearing = { dist = "normal", mean = -70, stddev = 22, min = -105, max = -35 }
range = [810, 980]
closing_speed = 92
"#;

    #[test]
    fn custom_replay_and_launch_order() {
        let a = build(EXAMPLE).unwrap();
        assert_eq!(a, build(EXAMPLE).unwrap());
        assert_ne!(
            a,
            build(&EXAMPLE.replace("seed = 42", "seed = 43")).unwrap()
        );
        assert_eq!(a.launches.len(), 36);
        assert!(a.launches.windows(2).all(|w| w[0].tick <= w[1].tick));
        let level = crate::sim::Level::Custom(Box::leak(Box::new(a)));
        let mut sim = crate::sim::Combat::new(level);
        sim.pending = Some(crate::controller::compile("sleep(20)").unwrap());
        for _ in 0..200 {
            sim.step();
        }
        assert!(sim.contacts.iter().any(|c| c.id > 4));
    }

    #[test]
    fn validates_distributions() {
        for bad in [
            EXAMPLE.replace("[810, 980]", "[700, 980]"),
            EXAMPLE.replace("[810, 980]", "[990, 980]"),
            EXAMPLE.replace("[1, 2, 6]", "[0, 0, 0]"),
            EXAMPLE.replace("[1, 2, 6]", "[2]"),
            EXAMPLE.replace("stddev = 22", "stddev = 0"),
            EXAMPLE.replace("closing_speed = 92", "closing_speed = -1"),
        ] {
            assert!(build(&bad).is_err());
        }
    }

    #[test]
    fn cyclic_groups_preserve_launch_order_and_deadlines() {
        let source = r#"
name = "Cycle"
angle_unit = "radians"
speed_scale = 2
[wave]
count = 3
interval = 5
rotation = 0.5
align_first_launch = true
[[wave.group]]
name = "Slow"
count = 1
bearing = 0
range = 835
closing_speed = 50
[[wave.group]]
name = "Fast"
count = 1
launch_offset = { cycle = [0.25, -0.2] }
bearing = 1
range = 835
time_to_impact = 4
"#;
        let schedule = build(source).unwrap().launches;
        assert_eq!(
            schedule.iter().map(|l| l.tick).collect::<Vec<_>>(),
            [0, 5, 100, 104, 200, 205]
        );
        assert_eq!(schedule[2].bearing, 1.5);
        assert_eq!(schedule[2].closing_speed, 400.);
        assert_eq!(schedule[3].closing_speed, 100.);
        assert!(build(&source.replace("[0.25, -0.2]", "[]")).is_err());
        assert!(build(&source.replace("time_to_impact = 4", "")).is_err());
        assert!(
            build(&source.replace(
                "time_to_impact = 4",
                "time_to_impact = 4\nclosing_speed = 2"
            ))
            .is_err()
        );
    }
}
