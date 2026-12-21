// SPDX-License-Identifier: Apache-2.0
//! The writer never panics and never reports: a write that cannot be delivered is dropped.

use super::{FAILED, write_stderr, write_stderr_line};
use std::sync::atomic::Ordering;

#[test]
fn a_write_never_panics_whether_or_not_it_can_be_delivered() {
    // Whatever this process's standard error is (the test harness captures it), neither call panics or returns a failure.
    write_stderr("a line without a newline");
    write_stderr_line("a line");
    // After a failure every later write is dropped and still does not panic.
    FAILED.store(true, Ordering::Relaxed);
    write_stderr_line("dropped");
    FAILED.store(false, Ordering::Relaxed);
}
