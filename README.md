# NONLOCAL

Write a ship controller in Python or Scheme. Watch it defend the ship against incoming missiles. Edit the code and deploy it during combat.

![Crossfire gameplay showing a Python edit, a turret changing targets, and the Kestrel wireframe](docs/demo.gif)

In **Crossfire**, the turret starts turning towards the nearest missile. On line 14, the player changes how the controller chooses a target.

```python
target = min(data.targets, key=turn_to)
```

The turret reverses direction to follow the target that requires the smallest turn. The controller waits for alignment before firing.

[View the Python controller](docs/crossfire.py) · [Watch the full-size demo](docs/demo.gif) · [Read the architecture guide](docs/architecture.md)

## Run

Install a recent stable Rust toolchain. Run this command from the repository root.

```sh
cargo run --locked
```

Select **Enter bridge**, then **Code**. Edit the controller and press **F5** to deploy it.
To try the demo level, run `cargo run --locked -- --crossfire` and use the Kestrel.

Python uses the embedded RustPython 0.6 interpreter. Scheme uses the embedded Steel interpreter. The game needs no external Python installation.

Run the checks without opening a window:

```sh
cargo test
cargo run -- --smoke
```

## Development reload

The development watcher still requires Python 3. Start it with:

```sh
python3 scripts/dev.py
```

The watcher rebuilds changes in `src`, `assets`, `vendor`, and Cargo files. A successful build restarts the development game.

Failed builds leave the current game running. Only one watcher runs per checkout. Close the game to stop the watcher.

The editor saves separate drafts in `target/dev/controller.py` and `target/dev/controller.scm`. It also saves the selected language.

The old `controller.cic` draft remains untouched. Restarts restore the selected draft. Select **Deploy** to run it.

Each restart resets combat and starts the Python example. Reload currently means rebuild and restart, rather than live code replacement.

## Choose a language

Use the file selector in the **Code** tab. Each language has its own starter, draft, syntax colours, and API completions.

Switching languages changes the editor. Select **Deploy** to replace the running controller. The toolbar identifies the running language.

Ruff checks Python syntax as you edit. Hover over a red gutter marker for details. Click **Syntax** to move the cursor to the error.

The runtime checks syntax during deployment. Invalid code leaves the previous controller running. Runtime errors stop the affected controller and appear below the editor.

Both languages support variables, conditionals, loops, and user functions. Programs repeat automatically with the latest observation snapshot after each completed invocation.

Python runs in RustPython. Scheme runs in Steel. Both interpreters run inside the game, on separate worker threads.

### Python

```python
while True:
    data = get_latest_data()
    laser = data.ship.weapons.pulse_laser

    if data.targets:
        target = data.targets[0]
        laser.set_desired_heading(target.relative_bearing)
        if target.distance < 780 and data.ship.capacitor.energy >= laser.shot_cost:
            result = laser.fire()
```

Each `laser.fire()` requests one shot at the current heading. Each discharge costs 5 MJ, including misses. A shot needs enough stored energy. Blocked requests expire immediately.

The method returns an immutable `FireResult`. Select `result` in the starter to inspect the last attempt.
Use `if result:` or `result.success` to check whether the weapon discharged. A miss still counts as a discharge.
`result.timestamp` gives the simulation time in seconds when the weapon attempted to fire.
`result.reason` is `None` on success. On failure, it is `"INSUFFICIENT_ENERGY"`.

Observations are read-only. `laser.heading` returns the actual observed angle. Call `set_desired_heading(angle)` to request a change.

The reactor adds `ship.reactor.power` MJ to the shared capacitor each second, up to `ship.capacitor.capacity`.
Read `ship.capacitor.energy` for stored energy in MJ. Call `ship.capacitor()` for a fresh reading after a shot.
A full capacitor supplies six shots. You can spend them on one bay or split them across bays.

Python provides common collection and numeric builtins, plus `math`. Use `import math` or `from math import sin, pi`. Other modules and ordinary file operations are not exposed.

Each Python invocation starts with fresh globals. A function can keep local state while the simulation advances.

### Scheme

```scheme
(unless (null? targets)
  (let ((target (car targets)))
    (laser-set-desired-heading! (target-bearing target))
    (when (< (target-distance target) 780.0)
      (laser-fire!))))
```

Use `(laser-fire!)` for one shot. Use `(laser-heading)` and `(weapon-shot-cost 0)` to read the observed weapon state.

Both `(laser-fire!)` and `(weapon-fire! bay)` return a list. Check `(fire-success? result)` because a failure list also evaluates as true.
Use `(fire-reason result)` for the failure string or `#f` on success. Use `(fire-timestamp result)` for simulation seconds.

Target accessors are `target-id`, `target-distance`, and `target-bearing`.

Scheme supplies list operations, higher-order functions, lexical bindings, and recursion. Top-level Scheme definitions remain in the deployed interpreter between invocations.

Bindings to observation values can change locally. They cannot change the combat world. Use command functions for world changes.

## Targets

The snapshot contains detected contacts, nearest first. Each contact has a stable ID, distance in metres, and bearing in radians.

Target bearings and laser headings use ship-relative radians. Zero is straight ahead, and positive angles turn clockwise. Observed angles are in [0, 2π). Aiming commands accept any finite angle and wrap full turns. The same convention applies to Python and Scheme. Internal world coordinates remain independent of this API.

IDs are assigned at first detection and are not reused during an encounter. Sorting can change a contact's list position between invocations.

Python uses `targets[0]`. Scheme uses `(car targets)`. Check for an empty list before selecting a contact.

## Timing

Choose 250, 500, 1000 or 2000 Hz. The default is 500 Hz. Each cycle takes 1 / frequency seconds of simulation time.
The processor spends one cycle per traced Python opcode or Steel VM dispatch. Native library work has no separate instruction model.
The simulator charges these additional costs.

| Operation | Cycles |
| --- | ---: |
| Read the latest observation | 2 |
| Request a heading | 24 |
| Request a shot or change a marker | 4 |

Each command takes effect when the processor finishes issuing it. A running script can issue several commands before returning.
The simulation applies commands in execution order.

Each invocation starts with immutable observations in `ship` and `targets`.
Call `get_latest_data()` to read the world at the instant the two-cycle read completes.
Each observation stays immutable. Its `time` and each entity’s `timestamp` are in seconds.
Call an observation to refresh it. For example, `laser()` follows the bay and `target()` follows the contact ID.
A lost contact returns `None`. The original observation never changes.

```python
while True:
    start = clock.time()
    data = get_latest_data()
    laser = data.ship.weapons.pulse_laser
    if data.targets:
        target = data.targets[0]
        laser.set_desired_heading(target.relative_bearing)
        latest = target()
        if latest is not None and latest.distance < 780:
            result = laser.fire()
    sleep_until(start + 0.25)
```

Use `clock.cycles()` for the cumulative cycle count. Use `sleep(seconds)` for a relative delay.
Sleep suspends execution without consuming cycles. A past deadline returns immediately. Pausing stops the simulation clock.
Completed scripts restart automatically. A persistent loop retains its local variables.

Scheme provides `(clock-time)`, `(clock-cycles)`, `(sleep seconds)`, `(sleep-until deadline)` and `(get-latest-data)`.
Use `data-time`, `data-targets`, `data-reactor-power`, `data-hull` and `data-energy` and `data-capacity` with a sample.
`(data-weapon sample bay)` returns heading and shot cost in that order. `(refresh-target t)` returns the latest contact or `#f`.

Bevy advances the simulation in 50 ms windows. Commands, processor work, sleep deadlines and observations use virtual microseconds within each window.

The turret turns at 1.38 radians per second. Command completion does not move it instantly.

Host execution uses in-process worker threads. The game waits for each granted slice to preserve deterministic simulation order.

A 250 ms host timeout detaches an unresponsive controller. The worker exits at its next budget checkpoint.

Native operations cannot be forcibly terminated inside the process. A stuck native operation can retain its worker.

These runtimes support local player scripts. They are not a security boundary for hostile downloaded code. Python restrictions are not a hardened sandbox.

Steel uses its restricted engine. Its vendored VM includes a small scheduling hook. See `vendor/STEEL_PATCH.md` for the patch details.

## Browser deployment

RustPython supports WebAssembly. This change removes the Python subprocess dependency. It does not make the complete game browser-ready.

The current scheduler uses native threads and blocking channels. A browser port needs a Web Worker transport and asynchronous simulation scheduling.

The Bevy renderer, Steel runtime, draft storage, and development logging also need browser build checks. Static hosting must serve the generated WebAssembly assets.

Check the interpreter crates separately from the game:

```sh
rustup target add wasm32-unknown-unknown
cargo check --locked -p rustpython-vm -p rustpython-stdlib --target wasm32-unknown-unknown
```

This checks WebAssembly compilation. It does not run the game or verify browser scheduling.

The Python VM disables host-environment and standard-I/O features. Only the math extension module is registered from its native standard library.

RustPython 0.6 expects the Ruff 0.16.5 AST interface. Cargo pins those parser dependencies because later patch releases changed that interface.

Keep `Cargo.lock`. It also aligns the math library and interpreter bigint dependencies.

Python cycle counts can differ from CPython. Recheck processor settings when comparing saved controllers from the old runtime.

## Editor

The editor uses `egui_code_editor` and native egui text editing. It provides selection, clipboard actions, undo, search, syntax colours, and execution markers.

API suggestions appear in a fixed footer. Options appear on the left, with details on the right. They do not cover the code.

The selected row connects to a highlighted details pane. The right pane uses the full height of the options list. Type badges and colours distinguish numbers, booleans, objects, lists, and functions.
When suggestions are closed, the bottom panel shows information about the symbol at the cursor. It covers known game symbols and common math functions and constants. Simple math imports and aliases are supported. This uses local metadata, not a language server or full Python type analysis.

Typing an identifier opens matching suggestions. Cursor movement, paste, and undo do not open them.

Completion currently uses the game API catalogue. It is not a language server and does not infer arbitrary user-defined types.

| Shortcut | Action |
| --- | --- |
| Ctrl+Space | Request completions |
| Up / Down | Select an open completion |
| Tab / Enter | Accept an open completion |
| Escape | Close completion or search |
| Cmd/Ctrl+F | Open search |
| F5 or Cmd/Ctrl+Enter | Deploy |
| Cmd/Ctrl+Z | Undo |
| Cmd/Ctrl+Shift+Z | Redo |

Enter preserves indentation. Python adds four spaces after a colon. Tab inserts four spaces.

Execution dots show recent VM activity on each source line. Brightness halves every 0.35 seconds and disappears after two seconds.

Each VM step refreshes its source line. Hover over a dot for its count. Modified drafts hide markers until deployment.

## Tactical views and levels

The close view covers 800 metres and follows the ship heading. Its corner overview covers two kilometres and keeps north at the top.

The ship triangle shows hull heading. The short line shows turret aim.

There is no rotating radar sweep.

Select a level in the bottom toolbar. These encounters use the Needle at 500 Hz as the baseline.
Each campaign level has a fixed seed. Reset repeats the same launches.
Change the seed in the level file to sample a new encounter. Wave counts and intervals stay fixed.

- **01 / Interdiction** sends one missile every three seconds. Survive for 64 seconds while the jump drive recovers. One coil comes online every 16 seconds. The ship jumps automatically when all four coils are online. Pausing stops recovery. Deploying code preserves progress.
- **02 / Barrage** sends one faster missile every 1.5 seconds. Save energy by firing only when the turret points at the target.
- **03 / Crossfire** sends six missiles every nine seconds. The missiles alternate between two groups. Choose the smallest turn to avoid crossing the sector repeatedly.
- **05 / Priority** sends two missiles every 10 seconds. Compare distances for each contact ID over time to estimate which missile will arrive first.
- **05B / Priority Waves** sends nine waves at 8.5-second intervals. Each wave has three slow missiles and one fast missile. The level samples all starting ranges and the fast missile’s bearing and launch offset. The fast missile has a two-thirds chance of launching last. Seed 84 puts the fast missile last in six of the nine waves.
- **08 / Dead Reckoning** sends one missile every eight seconds. Missiles spiral in either direction. Estimate the bearing at the time the laser fires.

All missiles start at least 750 metres from the ship. They travel straight toward the ship except in Dead Reckoning. The radar vectors show 1.5 seconds of travel at the current velocity.
A missile hits the ship at 35 metres. Each hit removes 49 percentage points of hull integrity. Two hits leave 2% hull integrity. The third hit destroys the ship.
Survive until the last missile is gone to win.

Changing levels resets combat and deploys the selected draft. Reset preserves the level and processor speed.

## Level files

The campaign and custom encounters use the same TOML format. The game embeds the files at build time.
The development watcher rebuilds and restarts the game when you save a file.

| Level | File | Startup flag |
|---|---|---|
| 01 | [Interdiction](assets/levels/interdiction.toml) | Default |
| 02 | [Barrage](assets/levels/barrage.toml) | `--barrage` |
| 03 | [Crossfire](assets/levels/crossfire.toml) | `--crossfire` |
| 05 | [Priority](assets/levels/priority.toml) | `--priority` |
| 05B | [Priority Waves](assets/levels/priority_waves.toml) | `--priority-waves` |
| 08 | [Dead Reckoning](assets/levels/dead_reckoning.toml) | `--dead-reckoning` |
| Custom | [Mixed Salvo](assets/levels/custom.toml) | `--custom` |

Edit [custom.toml](assets/levels/custom.toml) to experiment without changing the campaign.
Select **Mixed Salvo** in the level menu, or use the name you set in the file.
Use `cargo run -- --custom` to start directly in that level.
If the settings are invalid, hover over the invalid entry in the menu for the error.

The optional `seed` is a nonnegative integer. It defaults to zero. The same settings and seed give the same launch schedule on reset.
Change the seed to try a different sample. The game samples all launches before play.

Wave intervals, rotations and numeric missile settings accept fixed values, ranges, distributions or repeating sequences.

```toml
closing_speed = 92
range = [810, 980]
bearing = { dist = "normal", mean = -70, stddev = 22, min = -105, max = -35 }
launch_offset = { dist = "choice", values = [-0.2, 0.1, 0.75], weights = [1, 2, 6] }
```

- `[810, 980]` is equivalent to `{ dist = "uniform", min = 810, max = 980 }`.
- A normal distribution samples again if a value falls outside the bounds. Use a positive standard deviation.
- A choice uses relative weights. The example selects 0.75 seconds with probability 6/9. Omit the weights for equal probabilities.
- `{ cycle = [1.85, -1.25] }` alternates values by wave. All missiles in a group use the same cycle position.

Set `angle_unit` to `"degrees"` (default) or `"radians"` at the top of the file.
The optional `speed_scale` multiplies both velocity components. It defaults to 1. The campaign uses 1.15.

The `[wave]` section sets the number of waves. Each wave samples the interval in seconds and the rotation for the next wave.
Each `[[wave.group]]` sets a name and a fixed missile count. Each missile samples its own settings.

| Setting | Unit | Meaning |
|---|---|---|
| `launch_offset` | seconds | Time relative to the wave start. The default is zero. |
| `bearing` | selected angle unit | Initial direction from the ship, counterclockwise from east, plus accumulated wave rotation. |
| `range` | metres | Initial distance from the ship. The minimum is 750 m. |
| `closing_speed` | m/s | Inward speed before scaling. Use a positive value. |
| `time_to_impact` | seconds | Flight time to the 35 m impact radius before speed scaling. |
| `tangential_speed` | m/s | Lateral speed. Positive values turn counterclockwise. The default is zero. |

Set exactly one of `closing_speed` and `time_to_impact` per group. For example, Priority sets flight times and varies the initial ranges.
Set `align_first_launch = true` in `[wave]` to align the earliest launch of each wave with its scheduled start.
Otherwise, offsets apply directly to the wave start.

If the earliest launch precedes time zero, the game shifts all launches together. Launch times round to the nearest 50 ms.
The game assigns IDs in launch order. A level can have up to 4,096 missiles.
The controller still reads ship-relative bearings in radians.

## Flight recorder

After a victory or a loss, select **Open flight recorder** on the radar.
The replay starts paused two seconds before the end.
Only the replay supports breakpoints.

- Drag the timeline to a time of interest. Use the arrows to step between lines, breakpoints, shots, or impacts.
- Click a line number to set or remove a breakpoint. Select **Play** to stop at the next breakpoint.
- Select **Variables** to see the last recorded Python values at the cursor. Scheme does not record local variables.
- Select **Command history** to see commands, shot results, and impacts. Click an entry to go to its time.
- Enable **Show last sensor read** to compare the amber sensor positions with the current radar positions.
  A variable can still refer to an older reading.
- Select **Back to editor** to return to your draft.

The recorder shows the code that ran at the selected time. Each deployment has its own breakpoints.
The recorder rebuilds combat from the initial conditions, command sequence, and simulation timing.
It does not run the controller again or save periodic copies of the world.

The recording stays in memory until you reset the encounter, change levels, or close the game.

## Interaction trace

Development mode records game input in `target/dev/interactions.log`. It does not record other applications.

The trace contains keys, text, pointer events, cursor positions, completion state, and draft changes. Reproduce a problem, then ask to inspect the trace.

At five megabytes, the log rotates to `interactions.previous.log`. Both files remain local and outside Git.

## Code layout

- `src/controller.rs`: languages, starters, command protocol, and API help.
- `src/runtime.rs`: worker lifecycle, Scheme integration, and cycle scheduling.
- `src/python_runtime.py`: embedded Python bootstrap, observations, commands, and opcode tracing.
- `src/scenario.rs` loads level files and generates launch schedules.
- `src/sim.rs`: combat, snapshots, and command application.
- `src/sim/recorder.rs` records the encounter and reconstructs the world at a selected time.
- `src/replay.rs` provides the replay controls, source view, and inspector.
- `src/editor.rs`: language selector, drafts, completions, and deployment.
- `src/code_input.rs`: native text widget and execution gutter.
- `src/tactical.rs`: radar views.
- `scripts/dev.py`: rebuild watcher.

The prototype supports one active ship with up to three weapons. It has no upgrade economy, fleet, campaign, or language server integration yet.

The Python editor shows the last observed runtime value for the variable at the cursor. Values include a type, scope, and observation time. Values come from deployed code; the panel marks changed drafts. Deployment and encounter reset clear the recorded values. Function locals remain visible after return. Previews limit collection depth and length and do not call custom display methods. Tracking covers up to 64 names per frame and 256 bindings per invocation. Scheme runtime values are not yet tracked.

Debug markers appear on both radar views. Purple crosses show points; dashed purple rays show angles.

```python
lay_point_marker("intercept", target.relative_bearing, target.distance)
lay_angle_marker("aim", laser.heading)
clear_marker("aim")
clear_all_markers()
```

Headings use clockwise ship-relative radians; distances use metres. A marker captures the world direction when its command takes effect. Reusing an ID replaces its marker, even across marker types. Clearing an unknown ID does nothing. Markers persist across controller runs and deployments until cleared or the encounter resets. Each command costs four cycles and takes effect when those cycles finish. Point distances must be finite and non-negative; headings must be finite. Off-scale points appear at the range boundary with a `>` label in the close view.

Scheme equivalents are `lay-point-marker!`, `lay-angle-marker!`, `clear-marker!`, and `clear-all-markers!`. IDs are strings in both languages.

## Ship loadouts

The game starts with the Kestrel selected. Open Loadout to compare three ships. The simulation holds while this screen is open. Launch starts a new encounter with the selected hull and deploys the current draft. Back to bridge returns without changing the ship. Reset and level changes keep the selected hull.

| Ship | Laser bays | Optical range | Reactor output |
|---|---:|---:|---:|
| Needle | 1 | 1,400 m | 8.5 MW |
| Kestrel | 1 | 1,000 m | 11.5 MW |
| Bastion | 3 | 650 m | 16.5 MW |

The Kestrel starts with a ventral turret. The dorsal mount is empty.

Each bay aims independently. All bays share one 30 MJ capacitor. Each ship starts with a full charge. All lasers have a 780 m range. The controller sees only targets inside the optical range. The north-up overview still shows distant contacts.

Python exposes installed weapons through `ship.weapons.bays`, a tuple with zero-based indices. Named aliases are `bay_1`, `bay_2`, and `bay_3` when installed. `pulse_laser` remains an alias for `bay_1`.

```python
for weapon in ship.weapons.bays:
    if targets:
        weapon.set_desired_heading(targets[0].relative_bearing)
        if targets[0].distance < 780:
            weapon.fire()
```

Scheme uses `(weapon-count)`, `(weapon-heading bay)`, `(weapon-shot-cost bay)`, `(weapon-set-desired-heading! bay angle)`, and `(weapon-fire! bay)`. Bay indices start at zero. The original laser commands still control bay zero.


## Kestrel model

The game reads [the ship geometry](assets/kestrel.json) directly. Run `python3 cad/kestrel.py` to rebuild it from the [model source](cad/kestrel.py).

## Licence

The [MIT licence](LICENSE) covers the original game code in `src/`, `scripts/`, and `docs/crossfire.py`.
The ship design, CAD files, game assets, artwork, story, branding, and demo are excluded. All rights to those materials are reserved.
The vendored Steel interpreter retains its [MIT](vendor/LICENSE-MIT) and [Apache 2.0](vendor/LICENSE-APACHE) licence options.
See [the Steel patch notes](vendor/STEEL_PATCH.md) for the local changes.
