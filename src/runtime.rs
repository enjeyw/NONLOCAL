//! Resumable language workers. VM work never runs on the render thread.
use crate::controller::{Command as GameCommand, Language, Program, Request, Slice};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

pub struct Runtime {
    input: mpsc::Sender<Request>,
    output: Mutex<mpsc::Receiver<Result<Slice, String>>>,
    interrupted: Arc<AtomicBool>,
}
impl Runtime {
    pub fn new(program: &Program) -> Result<Self, String> {
        let (input, requests) = mpsc::channel();
        let (output, rx) = mpsc::channel();
        let (ready, ready_rx) = mpsc::channel();
        let source = program.source.clone();
        let language = program.language;
        let interrupted = Arc::new(AtomicBool::new(false));
        let cancel = interrupted.clone();
        std::thread::Builder::new()
            .name(format!("cic-{}", language.name()))
            // RustPython's debug interpreter needs more than the default worker stack.
            .stack_size(16 * 1024 * 1024)
            .spawn(move || match language {
                Language::Python => python_worker(source, requests, output, ready, cancel),
                Language::Scheme => scheme_worker(source, requests, output, ready, cancel),
            })
            .map_err(|error| format!("Cannot start controller worker: {error}"))?;
        if let Err(error) = ready_rx
            .recv_timeout(Duration::from_secs(10))
            .map_err(|error| format!("{} startup failed: {error}", language.name()))
            .and_then(|x| x)
        {
            interrupted.store(true, Ordering::Relaxed);
            return Err(error);
        }
        Ok(Self {
            input,
            output: Mutex::new(rx),
            interrupted,
        })
    }
    pub fn step(&mut self, request: Request) -> Result<Slice, String> {
        self.input.send(request).map_err(|e| e.to_string())?;
        self.output
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_millis(250))
            .map_err(|_| "Controller exceeded host time limit (250 ms); stopped".to_string())?
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        self.interrupted.store(true, Ordering::Relaxed);
    }
}

fn python_worker(
    source: String,
    requests: mpsc::Receiver<Request>,
    output: mpsc::Sender<Result<Slice, String>>,
    ready: mpsc::Sender<Result<(), String>>,
    interrupted: Arc<AtomicBool>,
) {
    use rustpython_vm::{Interpreter, PyObjectRef, PyResult, VirtualMachine};
    let builder = Interpreter::builder(Default::default());
    // Register only math; no filesystem, socket, or subprocess modules.
    let math = rustpython_stdlib::stdlib_module_defs(&builder.ctx)
        .into_iter()
        .find(|module| module.name.as_str() == "math")
        .unwrap();
    let interpreter = builder.add_native_module(math).build();
    let requests = Arc::new(Mutex::new(requests));
    let fallback_ready = ready.clone();
    let fallback_output = output.clone();
    interpreter.enter(|vm| {
        let scope = vm.new_scope_with_builtins();
        let initial = Arc::new(Mutex::new(Some(serde_json::json!({"source": source}))));
        let receive = vm.new_function(
            "_cic_receive",
            move |vm: &VirtualMachine| -> PyResult<PyObjectRef> {
                if interrupted.load(Ordering::Relaxed) {
                    return Err(vm.new_exception_empty(vm.ctx.exceptions.system_exit.to_owned()));
                }
                let value = if let Some(initial) = initial.lock().unwrap().take() {
                    initial
                } else {
                    let request = requests.lock().unwrap().recv().map_err(|_| {
                        vm.new_exception_empty(vm.ctx.exceptions.system_exit.to_owned())
                    })?;
                    serde_json::to_value(request).unwrap()
                };
                rustpython_vm::py_serde::deserialize(vm, value)
                    .map_err(|e| vm.new_runtime_error(e.to_string()))
            },
        );
        let send = vm.new_function(
            "_cic_send",
            move |value: PyObjectRef, vm: &VirtualMachine| -> PyResult<()> {
                let value =
                    rustpython_vm::py_serde::serialize(vm, &value, serde_json::value::Serializer)
                        .map_err(|e| vm.new_runtime_error(e.to_string()))?;
                if value["ready"] == true {
                    let _ = ready.send(Ok(()));
                } else {
                    // Syntax errors arrive before the ready message.
                    if value.get("error").is_some() {
                        let _ = ready.send(Err(value["error"]
                            .as_str()
                            .unwrap_or("Python error")
                            .into()));
                    }
                    let packet: Slice = serde_json::from_value(value)
                        .map_err(|e| vm.new_runtime_error(e.to_string()))?;
                    output.send(Ok(packet)).map_err(|_| {
                        vm.new_exception_empty(vm.ctx.exceptions.system_exit.to_owned())
                    })?;
                }
                Ok(())
            },
        );
        scope
            .globals
            .set_item("_cic_receive", receive.into(), vm)
            .unwrap();
        scope
            .globals
            .set_item("_cic_send", send.into(), vm)
            .unwrap();
        if let Err(error) =
            vm.run_string(scope, include_str!("python_runtime.py"), "cic_runtime.py")
        {
            let mut message = String::new();
            let _ = vm.write_exception(&mut message, &error);
            let _ = fallback_ready.send(Err(message.clone()));
            let _ = fallback_output.send(Err(message));
        }
    });
}

struct Meter {
    requests: mpsc::Receiver<Request>,
    output: mpsc::Sender<Result<Slice, String>>,
    budget: u32,
    now_us: u64,
    cycle_us: u64,
    cycles: u64,
    packet: Slice,
    line: usize,
    source: String,
    stopped: bool,
}
impl Meter {
    fn start(&mut self, r: &Request) {
        self.budget = r.budget;
        self.now_us = r.now_us;
        self.cycle_us = r.cycle_us;
        self.cycles = r.cycles;
    }
    fn exchange(&mut self) -> Option<Request> {
        if self
            .output
            .send(Ok(std::mem::take(&mut self.packet)))
            .is_ok()
            && let Ok(r) = self.requests.recv()
        {
            self.start(&r);
            return Some(r);
        }
        self.stopped = true;
        None
    }
    fn charge(&mut self, mut cost: u32) -> bool {
        while cost > 0 {
            if self.budget == 0 && self.exchange().is_none() {
                return false;
            }
            let used = cost.min(self.budget);
            cost -= used;
            self.budget -= used;
            self.packet.used += used;
            self.cycles += used as u64;
            self.now_us += used as u64 * self.cycle_us;
        }
        true
    }
    fn fire(&mut self, bay: usize) -> steel::SteelVal {
        use steel::SteelVal;
        if !self.charge(4) { return SteelVal::BoolV(false); }
        self.packet.commands.push(GameCommand::FireBay(bay));
        let Some(result) = self.exchange().and_then(|r| r.fire_result) else {
            return SteelVal::BoolV(false);
        };
        SteelVal::ListV(vec![
            SteelVal::BoolV(result.reason.is_none()),
            result.reason.map_or(SteelVal::BoolV(false), |r| SteelVal::StringV(r.into())),
            SteelVal::NumV(result.timestamp),
        ].into_iter().collect())
    }
    fn command(&mut self, command: GameCommand, cost: u32) {
        if self.charge(cost) {
            self.packet.commands.push(command);
            self.exchange();
        }
    }
}
fn scheme_worker(
    source: String,
    requests: mpsc::Receiver<Request>,
    output: mpsc::Sender<Result<Slice, String>>,
    ready: mpsc::Sender<Result<(), String>>,
    interrupted: Arc<AtomicBool>,
) {
    use steel::{
        SteelVal,
        steel_vm::{engine::Engine, register_fn::RegisterFn},
    };
    let mut engine = Engine::new_sandboxed();
    engine.with_interrupted(interrupted);
    let meter = Arc::new(Mutex::new(Meter {
        requests,
        output,
        budget: 0,
        now_us: 0,
        cycle_us: 0,
        cycles: 0,
        packet: Slice::default(),
        line: 1,
        source: source.clone(),
        stopped: false,
    }));
    let m = meter.clone();
    engine.register_fn("cic-aim!", move |angle: f64| -> steel::rvals::Result<()> {
        if !(angle as f32).is_finite() {
            return Err(steel::SteelErr::new(
                steel::rerrs::ErrorKind::Generic,
                "Heading must be a finite 32-bit number".into(),
            ));
        }
        m.lock()
            .unwrap()
            .command(GameCommand::Aim(angle as f32), 24);
        Ok(())
    });
    let m = meter.clone();
    engine.register_fn("laser-fire!", move || {
        m.lock().unwrap().fire(0)
    });
    let m = meter.clone();
    engine.register_fn(
        "cic-point-marker!",
        move |id: String, heading: f64, dist: f64| -> steel::rvals::Result<()> {
            if !(heading as f32).is_finite() || !(dist as f32).is_finite() || dist < 0.0 {
                return Err(steel::SteelErr::new(
                    steel::rerrs::ErrorKind::Generic,
                    "Marker heading and distance must be finite; distance must be non-negative"
                        .into(),
                ));
            }
            m.lock().unwrap().command(
                GameCommand::PointMarker {
                    id,
                    heading: heading as f32,
                    dist: dist as f32,
                },
                4,
            );
            Ok(())
        },
    );
    let m = meter.clone();
    engine.register_fn(
        "cic-angle-marker!",
        move |id: String, heading: f64| -> steel::rvals::Result<()> {
            if !(heading as f32).is_finite() {
                return Err(steel::SteelErr::new(
                    steel::rerrs::ErrorKind::Generic,
                    "Marker heading must be finite".into(),
                ));
            }
            m.lock().unwrap().command(
                GameCommand::AngleMarker {
                    id,
                    heading: heading as f32,
                },
                4,
            );
            Ok(())
        },
    );
    let m = meter.clone();
    engine.register_fn("clear-marker!", move |id: String| {
        m.lock().unwrap().command(GameCommand::ClearMarker(id), 4);
    });
    let m = meter.clone();
    engine.register_fn("clear-all-markers!", move || {
        m.lock().unwrap().command(GameCommand::ClearAllMarkers, 4);
    });
    let m = meter.clone();
    engine.register_fn(
        "cic-aim-bay!",
        move |bay: usize, angle: f64| -> steel::rvals::Result<()> {
            if !(angle as f32).is_finite() {
                return Err(steel::SteelErr::new(
                    steel::rerrs::ErrorKind::Generic,
                    "Heading must be finite".into(),
                ));
            }
            m.lock().unwrap().command(
                GameCommand::AimBay {
                    bay,
                    angle: angle as f32,
                },
                24,
            );
            Ok(())
        },
    );
    let m = meter.clone();
    engine.register_fn("cic-fire-bay!", move |bay: usize| {
        m.lock().unwrap().fire(bay)
    });
    let m = meter.clone();
    engine.register_fn("clock-time", move || m.lock().unwrap().now_us as f64 / 1e6);
    let m = meter.clone();
    engine.register_fn("clock-cycles", move || m.lock().unwrap().cycles as isize);
    let m = meter.clone();
    engine.register_fn(
        "cic-sleep!",
        move |seconds: f64, absolute: bool| -> steel::rvals::Result<()> {
            if !seconds.is_finite() || seconds > 1e12 || (!absolute && seconds < 0.) {
                return Err(steel::SteelErr::new(
                    steel::rerrs::ErrorKind::Generic,
                    "Invalid sleep time".into(),
                ));
            }
            let mut m = m.lock().unwrap();
            let wake = (seconds * 1e6).round() as u64 + if absolute { 0 } else { m.now_us };
            if wake > m.now_us {
                m.packet.wake_us = Some(wake);
                m.exchange();
            }
            Ok(())
        },
    );
    let m = meter.clone();
    engine.register_fn("get-latest-data", move || {
        let mut m = m.lock().unwrap();
        if !m.charge(2) {
            return SteelVal::BoolV(false);
        }
        let Some(Request { snapshot: s, .. }) = m.exchange() else {
            return SteelVal::BoolV(false);
        };
        m.packet.observation_us = Some(s.sample_us);
        let list = |v: Vec<SteelVal>| SteelVal::ListV(v.into_iter().collect());
        list(vec![
            SteelVal::NumV(s.sample_us as f64 / 1e6),
            list(
                s.targets
                    .iter()
                    .map(|t| {
                        list(vec![
                            SteelVal::IntV(t.id as isize),
                            SteelVal::NumV(t.distance as f64),
                            SteelVal::NumV(t.relative_bearing as f64),
                        ])
                    })
                    .collect(),
            ),
            list(
                s.weapons
                    .iter()
                    .map(|w| {
                        list(vec![
                            SteelVal::NumV(w.heading as f64),
                            SteelVal::NumV(w.shot_cost),
                        ])
                    })
                    .collect(),
            ),
            SteelVal::NumV(s.power),
            SteelVal::NumV(s.hull as f64),
            SteelVal::NumV(s.energy), SteelVal::NumV(s.capacity),
        ])
    });
    let prelude = r#"
(define (fire-success? result) (list-ref result 0))
(define (fire-reason result) (list-ref result 1))
(define (fire-timestamp result) (list-ref result 2))
(define (sleep seconds) (cic-sleep! (+ seconds 0.0) #f))
(define (sleep-until seconds) (cic-sleep! (+ seconds 0.0) #t))
(define (data-time d) (list-ref d 0))
(define (data-targets d) (list-ref d 1))
(define (data-weapon d bay) (list-ref (list-ref d 2) bay))
(define (data-reactor-power d) (list-ref d 3))
(define (data-hull d) (list-ref d 4))
(define (data-energy d) (list-ref d 5))
(define (data-capacity d) (list-ref d 6))
(define (refresh-target t)
  (let loop ((xs (data-targets (get-latest-data))))
    (cond [(null? xs) #f] [(= (car (car xs)) (car t)) (car xs)] [else (loop (cdr xs))])))
(define (lay-point-marker! id heading dist) (cic-point-marker! id (+ heading 0.0) (+ dist 0.0)))
(define (lay-angle-marker! id heading) (cic-angle-marker! id (+ heading 0.0)))
(define cic-weapons '())
(define (weapon-count) (length cic-weapons))
(define (weapon-heading bay) (list-ref (list-ref cic-weapons bay) 0))
(define (weapon-shot-cost bay) (list-ref (list-ref cic-weapons bay) 1))
(define (weapon-set-desired-heading! bay angle) (begin (list-ref cic-weapons bay) (cic-aim-bay! bay (+ angle 0.0))))
(define (weapon-fire! bay) (begin (list-ref cic-weapons bay) (cic-fire-bay! bay)))
(define targets '())
(define cic-heading 0.0)
(define (target-id t) (list-ref t 0))
(define (target-distance t) (list-ref t 1))
(define (target-bearing t) (list-ref t 2))
(define (laser-heading) cic-heading)
(define (laser-set-desired-heading! angle) (cic-aim! (+ angle 0.0)))
"#;
    if let Err(e) = engine.run(prelude) {
        let _ = ready.send(Err(e.to_string()));
        return;
    }
    let program = match engine.emit_raw_program_no_path(source) {
        Ok(p) => p,
        Err(e) => {
            let _ = ready.send(Err(e.to_string()));
            return;
        }
    };
    let executable = match engine.raw_program_to_executable(program) {
        Ok(p) => p,
        Err(e) => {
            let _ = ready.send(Err(e.to_string()));
            return;
        }
    };
    let user_source = executable.cic_source_id();
    let _ = ready.send(Ok(()));
    loop {
        let request = match meter.lock().unwrap().requests.recv() {
            Ok(r) => r,
            Err(_) => return,
        };
        let targets = request
            .snapshot
            .targets
            .iter()
            .map(|t| {
                SteelVal::ListV(
                    vec![
                        SteelVal::IntV(t.id as isize),
                        SteelVal::NumV(t.distance as f64),
                        SteelVal::NumV(t.relative_bearing as f64),
                    ]
                    .into_iter()
                    .collect(),
                )
            })
            .collect::<Vec<_>>();
        engine.update_value("targets", SteelVal::ListV(targets.into_iter().collect()));
        engine.update_value(
            "cic-heading",
            SteelVal::NumV(request.snapshot.heading as f64),
        );
        let weapons = if request.snapshot.weapons.is_empty() {
            vec![SteelVal::ListV(
                vec![
                    SteelVal::NumV(request.snapshot.heading as f64),
                    SteelVal::NumV(crate::sim::SHOT_MJ),
                ]
                .into_iter()
                .collect(),
            )]
            .into_iter()
            .collect()
        } else {
            request
                .snapshot
                .weapons
                .iter()
                .map(|bay| {
                    SteelVal::ListV(
                        vec![
                            SteelVal::NumV(bay.heading as f64),
                            SteelVal::NumV(bay.shot_cost),
                        ]
                        .into_iter()
                        .collect(),
                    )
                })
                .collect()
        };
        engine.update_value("cic-weapons", SteelVal::ListV(weapons));
        {
            let mut m = meter.lock().unwrap();
            m.start(&request);
            m.packet.observation_us = Some(request.snapshot.sample_us);
        }
        let m = meter.clone();
        steel::set_cic_checkpoint(Some(Box::new(move |offset, source_id| {
            let mut m = m.lock().unwrap();
            if source_id == user_source {
                m.line = m
                    .source
                    .as_bytes()
                    .iter()
                    .take(offset)
                    .filter(|b| **b == b'\n')
                    .count()
                    + 1;
            }
            if !m.charge(1) {
                return false;
            }
            let line = m.line;
            let offset = m.packet.used - 1;
            m.packet.lines.push((offset, line));
            true
        })));
        let result = engine.run_executable(&executable);
        steel::set_cic_checkpoint(None);
        let mut m = meter.lock().unwrap();
        if m.stopped {
            return;
        }
        if let Err(e) = result {
            m.packet.error = Some(format!("Line {}: {e}", m.line));
        } else {
            m.packet.done = true;
        }
        let packet = std::mem::take(&mut m.packet);
        if m.output.send(Ok(packet)).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        controller::compile_language,
        sim::{Snapshot, TargetObservation},
    };
    fn request(budget: u32) -> Request {
        Request {
            fire_result: Some(crate::controller::FireResult { timestamp: 0., reason: None }),
            budget,
            now_us: 0,
            cycle_us: 1000,
            cycles: 0,
            snapshot: Snapshot {
                sample_us: 0,
                hull: 100.,
                power: 8.5, energy: 30., capacity: 30.,
                weapons: vec![],
                targets: vec![TargetObservation {
                    id: 7,
                    distance: 300.0,
                    relative_bearing: 1.25,
                }],
                heading: 0.0,
                tick: 0,
            },
        }
    }
    #[test]
    fn both_languages_execute_starters_and_repeat() {
        for language in [Language::Python, Language::Scheme] {
            let mut runtime =
                Runtime::new(&compile_language(language.starter(), language).unwrap()).unwrap();
            for _ in 0..2 {
                let mut commands = vec![];
                let mut completed_pass = false;
                for _ in 0..200 {
                    let slice = runtime.step(request(16)).unwrap();
                    assert!(slice.error.is_none(), "{:?}: {:?}", language, slice.error);
                    commands.extend(slice.commands);
                    let pass = match language {
                        Language::Python => {
                            assert!(!slice.done, "Python starter should keep looping");
                            commands.iter().any(|c| matches!(c, GameCommand::FireBay(0)))
                        }
                        Language::Scheme => slice.done,
                    };
                    if pass {
                        completed_pass = true;
                        break;
                    }
                }
                assert!(completed_pass, "{language:?}");
                assert!(
                    commands
                        .iter()
                        .any(|c| matches!(c, GameCommand::Aim(a) if *a == 1.25)),
                    "{language:?}: {commands:?}"
                );
                assert!(
                    commands
                        .iter()
                        .any(|c| matches!(c, GameCommand::FireBay(0)))
                );
            }
        }
    }
    #[test]
    fn functions_loops_and_commands_before_return() {
        for (language, source) in [
            (
                Language::Python,
                "def aim(t):\n    return t.relative_bearing\nship.weapons.pulse_laser.set_desired_heading(aim(targets[0]))\nship.weapons.pulse_laser.fire()\nx = 0\nwhile True:\n    x += 1\n",
            ),
            (
                Language::Scheme,
                "(define (aim t) (target-bearing t))\n(laser-set-desired-heading! (aim (car targets)))\n(laser-fire!)\n(let loop ((x 0)) (loop (+ x 1)))",
            ),
        ] {
            let mut runtime = Runtime::new(&compile_language(source, language).unwrap()).unwrap();
            let mut fired = false;
            for _ in 0..100 {
                let slice = runtime.step(request(8)).unwrap();
                assert!(slice.error.is_none(), "{:?}", slice.error);
                assert!(!slice.done);
                fired |= slice
                    .commands
                    .iter()
                    .any(|c| matches!(c, GameCommand::FireBay(0)));
            }
            assert!(fired, "{language:?}");
        }
    }
    #[test]
    fn duplicate_reads_share_an_immutable_sample() {
        let code = r#"
a = get_latest_data()
assert a is get_latest_data()
assert a.targets[0]() is a.targets[0]
assert a.ship.weapons.bay_1() is a.ship.weapons.pulse_laser
blocked = 0
try:
    a.ship.capacitor.energy = 10
except Exception:
    blocked += 1
try:
    a.targets[0] = None
except Exception:
    blocked += 1
assert blocked == 2
"#;
        let mut runtime = Runtime::new(&compile_language(code, Language::Python).unwrap()).unwrap();
        for _ in 0..100 {
            let slice = runtime.step(request(16)).unwrap();
            assert!(slice.error.is_none(), "{:?}", slice.error);
            if slice.done {
                return;
            }
        }
        panic!("Observation controller did not finish");
    }

    #[test]
    fn snapshots_stay_frozen_then_refresh() {
        for (language, source) in [
            (
                Language::Python,
                "for i in range(20):\n    x = i + 1\nship.weapons.pulse_laser.set_desired_heading(targets[0].relative_bearing)",
            ),
            (
                Language::Scheme,
                "(let loop ((x 20)) (if (> x 0) (loop (- x 1)) (laser-set-desired-heading! (target-bearing (car targets)))))",
            ),
        ] {
            let mut runtime = Runtime::new(&compile_language(source, language).unwrap()).unwrap();
            for expected in [1.25, 2.5] {
                let mut first = request(8);
                first.snapshot.sample_us = (expected * 1000.) as u64;
                first.snapshot.targets[0].relative_bearing = expected;
                let mut slice = runtime.step(first).unwrap();
                assert!(!slice.done);
                let mut aimed = None;
                for _ in 0..300 {
                    let mut changed = request(8);
                    changed.snapshot.targets[0].relative_bearing = 9.0;
                    slice = runtime.step(changed).unwrap();
                    assert!(slice.error.is_none(), "{:?}", slice.error);
                    for command in slice.commands {
                        if let GameCommand::Aim(a) = command {
                            aimed = Some(a);
                        }
                    }
                    if slice.done {
                        break;
                    }
                }
                assert!(slice.done);
                assert_eq!(aimed, Some(expected), "{language:?}");
            }
        }
    }
    #[test]
    fn python_math_imports_work_and_other_imports_report_errors() {
        for source in [
            "import math\nship.weapons.pulse_laser.set_desired_heading(math.sin(math.pi / 2))",
            "import math as m\nship.weapons.pulse_laser.set_desired_heading(m.sin(m.pi / 2))",
            "from math import sin, pi\nship.weapons.pulse_laser.set_desired_heading(sin(pi / 2))",
        ] {
            let mut runtime =
                Runtime::new(&compile_language(source, Language::Python).unwrap()).unwrap();
            for _ in 0..2 {
                let mut aimed = false;
                let mut done = false;
                for _ in 0..100 {
                    let slice = runtime.step(request(8)).unwrap();
                    assert!(slice.error.is_none(), "{:?}", slice.error);
                    aimed |= slice
                        .commands
                        .iter()
                        .any(|c| matches!(c, GameCommand::Aim(a) if (*a - 1.0).abs() < 1e-6));
                    if slice.done {
                        done = true;
                        break;
                    }
                }
                assert!(done && aimed, "{source}");
            }
        }
        for source in [
            "import sys",
            "import os",
            "from math.missing import value",
            "from . import math",
        ] {
            let mut runtime =
                Runtime::new(&compile_language(source, Language::Python).unwrap()).unwrap();
            let mut error = None;
            for _ in 0..100 {
                let slice = runtime.step(request(8)).unwrap();
                if slice.error.is_some() {
                    error = slice.error;
                    break;
                }
                if slice.done {
                    break;
                }
            }
            assert!(
                error
                    .unwrap_or_default()
                    .contains("Only the math module is available"),
                "{source}"
            );
        }
    }
    #[test]
    fn python_values_arrive_mid_run_and_keep_scopes_separate() {
        let source = "x = 1\ndef work():\n    x = 42\n    return x\nresult = work()\nx = 9\nwhile True:\n    pass\n";
        let mut runtime =
            Runtime::new(&compile_language(source, Language::Python).unwrap()).unwrap();
        let mut values = std::collections::BTreeMap::new();
        for _ in 0..100 {
            let slice = runtime.step(request(8)).unwrap();
            assert!(slice.error.is_none(), "{:?}", slice.error);
            assert!(!slice.done);
            values.extend(slice.values.into_iter().map(|(_,key,value)| (key,value)));
        }
        assert!(
            values
                .values()
                .any(|v| v.name == "x" && v.scope == "<module>" && v.display == "9")
        );
        assert!(
            values
                .values()
                .any(|v| v.name == "x" && v.scope == "work" && v.display == "42")
        );
        assert!(
            values
                .values()
                .any(|v| v.name == "result" && v.display == "42")
        );
    }
    #[test]
    fn python_final_assignment_is_captured() {
        let mut runtime =
            Runtime::new(&compile_language("answer = 42", Language::Python).unwrap()).unwrap();
        let mut values = std::collections::BTreeMap::new();
        let mut done = false;
        for _ in 0..50 {
            let slice = runtime.step(request(8)).unwrap();
            assert!(slice.error.is_none(), "{:?}", slice.error);
            values.extend(slice.values.into_iter().map(|(_,key,value)| (key,value)));
            if slice.done {
                done = true;
                break;
            }
        }
        assert!(done);
        assert!(
            values
                .values()
                .any(|v| v.name == "answer" && v.display == "42" && v.kind == "int")
        );
    }
    #[test]
    fn both_languages_can_control_extra_weapon_bays() {
        for (language, source) in [
            (
                Language::Python,
                "weapon = ship.weapons.bays[2]\nweapon.set_desired_heading(0.7)\nship.weapons.bay_3.fire()",
            ),
            (
                Language::Scheme,
                "(weapon-set-desired-heading! 2 0.7) (weapon-fire! 2)",
            ),
        ] {
            let mut runtime = Runtime::new(&compile_language(source, language).unwrap()).unwrap();
            let mut commands = vec![];
            let mut done = false;
            for _ in 0..200 {
                let mut req = request(16);
                req.snapshot.weapons = vec![
                    crate::sim::WeaponObservation {
                        heading: 0.0,
                        shot_cost: crate::sim::SHOT_MJ
                    };
                    3
                ];
                let slice = runtime.step(req).unwrap();
                assert!(slice.error.is_none(), "{language:?}: {:?}", slice.error);
                commands.extend(slice.commands);
                if slice.done {
                    done = true;
                    break;
                }
            }
            assert!(done);
            assert!(
                matches!(commands[0], GameCommand::AimBay { bay: 2, angle } if (angle - 0.7).abs() < 1e-5)
            );
            assert!(matches!(commands[1], GameCommand::FireBay(2)));
        }
    }
    #[test]
    fn both_languages_emit_debug_marker_commands_in_order() {
        for (language, source) in [
            (
                Language::Python,
                "lay_point_marker('test', 0, 100)\nlay_angle_marker('test', 1)\nclear_marker('missing')\nclear_all_markers()",
            ),
            (
                Language::Scheme,
                "(lay-point-marker! \"test\" 0 100) (lay-angle-marker! \"test\" 1) (clear-marker! \"missing\") (clear-all-markers!)",
            ),
        ] {
            let mut runtime = Runtime::new(&compile_language(source, language).unwrap()).unwrap();
            let mut commands = vec![];
            let mut done = false;
            for _ in 0..200 {
                let slice = runtime.step(request(8)).unwrap();
                assert!(slice.error.is_none(), "{language:?}: {:?}", slice.error);
                commands.extend(slice.commands);
                if slice.done {
                    done = true;
                    break;
                }
            }
            assert!(done);
            assert_eq!(commands.len(), 4);
            assert!(
                matches!(&commands[0], GameCommand::PointMarker { id, heading, dist } if id == "test" && *heading == 0.0 && *dist == 100.0)
            );
            assert!(
                matches!(&commands[1], GameCommand::AngleMarker { id, heading } if id == "test" && *heading == 1.0)
            );
            assert!(matches!(&commands[2], GameCommand::ClearMarker(id) if id == "missing"));
            assert!(matches!(commands[3], GameCommand::ClearAllMarkers));
        }
    }
    #[test]
    fn invalid_programs_report_errors() {
        for (language, source) in [(Language::Python, "if :"), (Language::Scheme, "(if")] {
            assert!(Runtime::new(&compile_language(source, language).unwrap()).is_err());
        }
        for (language, source) in [
            (Language::Python, "ship.weapons.pulse_laser.heading = 2"),
            (Language::Scheme, "(weapon-heading 999)"),
        ] {
            let mut runtime = Runtime::new(&compile_language(source, language).unwrap()).unwrap();
            let mut error = None;
            for _ in 0..50 {
                let slice = runtime.step(request(64)).unwrap();
                if slice.error.is_some() {
                    error = slice.error;
                    break;
                }
            }
            assert!(error.is_some(), "{language:?}");
        }
    }
}
