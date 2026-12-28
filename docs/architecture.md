# How a controller runs

The [bridge](../src/bridge.rs) displays the radar, the code editor, and the ship model. The [simulation](../src/sim.rs) owns the combat state.

## Deployment

1. The [editor](../src/editor.rs) keeps the draft separate from the running program.
2. When the player selects **Deploy**, the [controller](../src/controller.rs) checks the draft. An invalid draft leaves the current program running.
3. The simulation starts the new program when it next advances. A paused encounter waits until the player resumes it.

## Combat

The simulation advances in fixed 50 ms intervals. The processor clock determines the number of cycles available to the controller.
A controller can continue across many intervals. Rendering a frame does not grant extra cycles.

The [runtime](../src/runtime.rs) runs RustPython or Steel on a worker thread. It exchanges requests and results with the simulation.
The [Python interface](../src/python_runtime.py) gives the controller immutable observations.

In the [Crossfire example](crossfire.py), each loop reads the latest targets and laser heading.
The heading command changes the requested direction. The turret takes time to turn.
The controller checks the observed heading before it fires. A successful discharge can still miss.

## Review

The [recorder](../src/sim/recorder.rs) records the encounter. The [replay controls](../src/replay.rs) let the player inspect earlier events and controller values.
The [radar](../src/tactical.rs) and [ship viewer](../src/ship_viewer/bridge.rs) share the bridge layout during replay.
