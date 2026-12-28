# Steel scheduling extension

The `steel-core` directory contains Steel 0.8.3 from crates.io.

Upstream: https://github.com/mattwparas/steel

Local changes:

- `src/lib.rs` exposes a thread-local execution checkpoint callback.
- `src/steel_vm/vm.rs` invokes the callback before each VM dispatch.
- `src/compiler/program.rs` exposes the executable's root source identity for line markers.

The callback receives the source offset and source ID. It can wait for the next simulated budget without unwinding the Scheme stack.

Returning false interrupts execution. No callback means normal Steel execution. The game installs the callback only while player code runs.

The callback counts VM dispatches, including dispatches inside Scheme library functions. Native functions need separate cost accounting.

When updating Steel, preserve the callback at every dispatch and run the controller scheduling tests.

Steel is distributed under MIT or Apache-2.0 terms. The upstream license texts are included in this directory.
