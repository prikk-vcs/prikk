# prikk-ffi

Prikk's only FFI surface. On Windows it holds a file's identity, change time and current path, process liveness,
a rename that does not replace, a process's start time and the machine's identity. On macOS it holds a process's
start time and the machine's identity. On Linux and every other platform it compiles to nothing. This crate is not meant
to be used as a dependency on its own; its Rust API may change without notice before `prikk` reaches 1.0. If you're
looking for the tool itself, that's the `prikk` CLI.
