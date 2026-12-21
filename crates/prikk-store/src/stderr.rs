// SPDX-License-Identifier: Apache-2.0
//! **The one writer for standard error** (0.70.0 Series 4, Part 4a), as `prikk-cli`'s `stdout.rs` is for standard output.
//!
//! `eprintln!` panics when the write fails, and a write to standard error fails when the far end of a dropped `ssh`, a reader that quit (`2>&1 | head -c0`) or a full device
//! (`2>/dev/full`) is behind it. A panic is exit `101`, **after** the command had taken its locks or begun to write: `sync seal heads/main --claims c.txt 2>/dev/full` sealed none of five
//! claims, left `PRIKK-DOCTOR-INTERRUPTED-MATERIALIZATION`, and `commit` refused (measured on 0.68.0 and 0.69.0). (`2>&-` is not one of them: Rust opens `/dev/null` on a closed
//! descriptor 2 at start-up, so there is nothing to fail.)
//!
//! **A failed write to standard error stops that line, never the work.** Every line is tried, and the result of each is ignored: nothing here waits, retries, returns or panics, so the
//! command runs to its end, releases its locks and leaves with its own exit code, and a process whose standard output and standard error both fail still ends with its code and prints
//! nothing. **There is no "first failure ends all printing" flag, on purpose** (the review of 0.70.0 Part 4a): a failure can be temporary (a non-blocking pipe that is full for a moment
//! answers `WouldBlock`), and a flag would turn one lost line into a refusal that never says why. **Standard output keeps its flag** (`prikk-cli`'s `stdout.rs`): its output is one document, and
//! a hole in the middle of it is worse than an end. Standard error is separate lines, and each is worth delivering.
//!
//! **A new `eprintln!` is refused** by `#![deny(clippy::print_stderr)]` in every library and in the binary (the `clippy` gate), so the panic cannot come back by one more line.
//! This module and `prikk-cli`'s `stderr.rs` (the shadowing `eprintln!`) are the only places that write to standard error.

use std::io::Write;

/// Writes `text` to `sink` as one `write_all`, and ignores a failure: the line is lost, the work is not.
fn deliver(sink: &mut impl Write, text: &str) {
    let _ = sink.write_all(text.as_bytes());
}

/// Writes `text` to standard error as one write. A failure (a closed pipe, a full device) loses this text and nothing else: the next write is tried, and the work goes on.
pub fn write_stderr(text: &str) {
    deliver(&mut std::io::stderr().lock(), text);
}

/// [`write_stderr`] of `line` and a newline, in one write so two processes' lines do not interleave inside one.
pub fn write_stderr_line(line: &str) {
    let mut text = String::with_capacity(line.len() + 1);
    text.push_str(line);
    text.push('\n');
    write_stderr(&text);
}

#[cfg(test)]
#[path = "stderr/tests.rs"]
mod tests;
