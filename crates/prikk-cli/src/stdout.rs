//! RFC 121 §2.1: a closed stdout is not an error.
//!
//! `std::println!`/`std::print!` panic when the write returns `EPIPE` (`ErrorKind::BrokenPipe`),
//! which is Rust's default `SIGPIPE` disposition (`SIG_IGN`) turning what would otherwise silently
//! kill the process into an `io::Error` instead. This is the ordinary shape of `| head`, quitting
//! `less` early, or `| grep -q .` -- the consumer asked for less output than there was and got it,
//! which is success (`0`), not a panic and a backtrace hint.
//!
//! **A closed stdout never stops a write** (0.69.0 Series 5, D1; RFC 121 §2.1 *and never stops a write*): the printing stops, the command does not. It used to `exit(0)` in place, which
//! ran no destructor and finished nothing, so a writer that printed while it held a lock or had begun a write left the lock and half the work, and said it had succeeded.
//!
//! Every `print!`/`println!` call site in this crate should route through the macros here instead
//! of the standard library's own, via `use crate::stdout::{print, println};` at the top of the
//! file: importing an item named `println`/`print` into scope shadows the language prelude's macros
//! of the same name for that file, so no call site itself needs to change -- only the import at the
//! top, which is what keeps this a small diff over ~400 call sites rather than a mechanical rewrite
//! of every one of them.

use std::io::{self, ErrorKind, Write as _};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

macro_rules! println {
    () => {
        $crate::stdout::write_line(::std::string::String::new())
    };
    ($($arg:tt)*) => {
        $crate::stdout::write_line(::std::format!($($arg)*))
    };
}

macro_rules! print {
    () => {
        $crate::stdout::write_str(::std::string::String::new())
    };
    ($($arg:tt)*) => {
        $crate::stdout::write_str(::std::format!($($arg)*))
    };
}

pub(crate) use print;
pub(crate) use println;

/// What a failed stdout write means: silence (the reader is gone and does not care), or a real
/// failure that must not be swallowed alongside it. Kept separate from acting on the outcome so the
/// classification itself -- the part that decides whether this fix is narrow -- is unit-testable
/// without touching a real file descriptor or `std::process::exit`.
enum WriteOutcome {
    Ok,
    ClosedPipe,
    Failed(io::Error),
}

fn classify(result: io::Result<()>) -> WriteOutcome {
    match result {
        Ok(()) => WriteOutcome::Ok,
        Err(err) if err.kind() == ErrorKind::BrokenPipe => WriteOutcome::ClosedPipe,
        Err(err) => WriteOutcome::Failed(err),
    }
}

/// Writes one line to stdout. See the module doc for the `BrokenPipe` behaviour.
pub(crate) fn write_line(line: String) {
    write_and_handle(|stdout| writeln!(stdout, "{line}"));
}

/// As [`write_line`], without the trailing newline.
pub(crate) fn write_str(text: String) {
    write_and_handle(|stdout| write!(stdout, "{text}"));
}

/// Writes raw bytes to stdout, flushed (RFC 157 §4's `prikk cat`, the one command whose output is a
/// file's own bytes rather than a rendered line). The same `BrokenPipe` behaviour as [`write_line`]:
/// a reader that stopped reading is not this process's failure.
pub(crate) fn write_bytes(bytes: &[u8]) {
    write_and_handle(|stdout| stdout.write_all(bytes).and_then(|()| stdout.flush()));
}

thread_local! {
    static ANYTHING_WRITTEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether this process has written anything to stdout (0.60.0 J-1a). Every printer goes through [`write_and_handle`], so this is the one place
/// that knows: `refusal.rs`'s seam prints a `refusal-v1` document only when it is still `false`, so a report that was printed is never followed
/// by a second document.
pub(crate) fn anything_written() -> bool {
    ANYTHING_WRITTEN.with(std::cell::Cell::get)
}

/// Set once a write found the reader gone (`EPIPE`): every later write is dropped, and the command goes on to its end.
static READER_GONE: AtomicBool = AtomicBool::new(false);

/// The first write failure that was not a closed pipe (`ENOSPC` and the like), kept for the end of the command.
static PRINTING_FAILED: OnceLock<String> = OnceLock::new();

/// **A closed or failing stdout stops the printing, never the work** (0.69.0 Series 5, D1). The first write that finds the reader gone, or that fails, is remembered and every later write is
/// dropped; the command is not stopped. It runs to its end, **releases its locks, finishes what it had begun**, and the process leaves with the command's own exit code
/// ([`exit_code_after_printing`]). This used to be `std::process::exit(0)` in place: a destructor never ran, so `sync seal heads/main --claims c.txt | head -1` left `active.lock` behind,
/// two of five claims sealed and none of their files written, and reported success (measured on 0.67.0 and 0.68.0).
fn write_and_handle(write: impl FnOnce(&mut io::StdoutLock<'_>) -> io::Result<()>) {
    ANYTHING_WRITTEN.with(|cell| cell.set(true));
    if READER_GONE.load(Ordering::Relaxed) || PRINTING_FAILED.get().is_some() {
        return;
    }
    let stdout = io::stdout();
    let mut lock = stdout.lock();
    match classify(write(&mut lock)) {
        WriteOutcome::Ok => {}
        // A closed reader is not this process's failure: the output it did not read is dropped, and the command is what it would have been.
        WriteOutcome::ClosedPipe => READER_GONE.store(true, Ordering::Relaxed),
        // Anything else (e.g. `ENOSPC` on a redirected stdout) is a genuine failure and is not swallowed alongside a closed pipe: it is kept, and
        // [`exit_code_after_printing`] reports it when the command has finished.
        WriteOutcome::Failed(err) => {
            let _ = PRINTING_FAILED.set(err.to_string());
        }
    }
}

/// The exit code the process leaves with, given the command's own (0.69.0 Series 5, D1). A closed reader changes nothing: the code is the command's. A write that **failed** says so on
/// stderr, once, with what ran to its end, and turns a success into exit `1` (RFC 121 §6a: 0, 1 and 2 are the whole vocabulary); a command that failed keeps its own code. The
/// message goes through the one stderr writer ([`prikk_store::write_stderr_line`], 0.70.0 Series 4a), which drops what it cannot deliver: when stdout and stderr fail together (both redirected to a full device, AUD-09) the
/// outcome is the exit code and nothing is printed, and the exit code stays inside 0/1/2.
pub(crate) fn exit_code_after_printing(code: u8) -> u8 {
    match PRINTING_FAILED.get() {
        Some(err) => {
            // After a command that itself succeeded the sentence says what was done; after one that refused or failed it says no more than that the command ended (it read as success otherwise).
            let ended = if code == 0 {
                "the command itself ran to its end, and what it does to the repository was done"
            } else {
                "the command itself ran to its end"
            };
            prikk_store::write_stderr_line(&format!(
                "error: failed printing to stdout: {err}; {ended}"
            ));
            if code == 0 { 1 } else { code }
        }
        None => code,
    }
}

#[cfg(test)]
#[path = "stdout/tests.rs"]
mod tests;
