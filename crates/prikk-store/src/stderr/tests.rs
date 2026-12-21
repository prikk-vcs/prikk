// SPDX-License-Identifier: Apache-2.0
//! The writer never panics, never reports, and **never lets one failed write silence a later one**.

use super::{deliver, write_stderr, write_stderr_line};
use std::io::{self, ErrorKind, Write};

/// A sink that fails the first `failures` writes (a non-blocking pipe that is full for a moment answers `WouldBlock`) and then accepts everything.
struct Flaky {
    failures: usize,
    kept: Vec<u8>,
}

impl Write for Flaky {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.failures > 0 {
            self.failures -= 1;
            return Err(io::Error::from(ErrorKind::WouldBlock));
        }
        self.kept.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_write_never_panics_whether_or_not_it_can_be_delivered() {
    // Whatever this process's standard error is (the test harness captures it), neither call panics or returns a failure.
    write_stderr("a line without a newline");
    write_stderr_line("a line");
}

#[test]
fn a_write_that_failed_does_not_silence_the_later_ones() {
    let mut sink = Flaky {
        failures: 1,
        kept: Vec::new(),
    };
    deliver(&mut sink, "the announcement, lost: the pipe was full\n");
    deliver(&mut sink, "error: the line that says why\n");
    assert_eq!(
        sink.kept, b"error: the line that says why\n",
        "the first line is lost, the second is delivered"
    );
}
