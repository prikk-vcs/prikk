// SPDX-License-Identifier: Apache-2.0
//! **The one writer for standard error** (0.70.0 Series 4, Part 4a), as `prikk-cli`'s `stdout.rs` is for standard output.
//!
//! `eprintln!` panics when the write fails, and a write to standard error fails when the far end of a dropped `ssh`, a closed descriptor (`2>&-`), a reader that quit
//! (`2>&1 | head -c0`) or a full device (`2>/dev/full`) is behind it. A panic is exit `101`, **after** the command had taken its locks or begun to write: `sync seal heads/main
//! --claims c.txt 2>/dev/full` sealed none of five claims, left `PRIKK-DOCTOR-INTERRUPTED-MATERIALIZATION`, and `commit` refused (measured on 0.69.0).
//!
//! **A failed write to standard error stops that printing, never the work.** The first failure is remembered and every later write is dropped; the command runs to its end, releases
//! its locks and leaves with its own exit code. Nothing here can fail a command, and nothing here panics, so a process whose standard output and standard error both fail still
//! ends with its code and prints nothing.
//!
//! **A new `eprintln!` is refused** by `#![deny(clippy::print_stderr)]` in every library and in the binary (the `clippy` gate), so the panic cannot come back by one more line.
//! This module and `prikk-cli`'s `stderr.rs` (the shadowing `eprintln!`) are the only places that write to standard error.

use std::io::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};

/// Set by the first write that failed: every later write is dropped.
static FAILED: AtomicBool = AtomicBool::new(false);

/// Writes `text` to standard error as one write. A failure (a closed descriptor, a closed pipe, a full device) is remembered and never reported: the printing stops, the work does not.
pub fn write_stderr(text: &str) {
    if FAILED.load(Ordering::Relaxed) {
        return;
    }
    let mut stderr = std::io::stderr().lock();
    if stderr.write_all(text.as_bytes()).is_err() {
        FAILED.store(true, Ordering::Relaxed);
    }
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
