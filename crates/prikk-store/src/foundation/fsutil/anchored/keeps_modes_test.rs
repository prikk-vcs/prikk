//! Test-only: answer "does this filesystem keep a mode" as a test says, on this thread, so both answers run the code a real mount runs.

use std::cell::Cell;

std::thread_local! {
    static ANSWER: Cell<Option<bool>> = const { Cell::new(None) };
}

pub(crate) fn injected() -> Option<bool> {
    ANSWER.with(Cell::get)
}

/// Run `body` with every root answering `keeps`, then restore.
#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) fn with_modes_kept<T>(keeps: bool, body: impl FnOnce() -> T) -> T {
    let before = ANSWER.with(|cell| cell.replace(Some(keeps)));
    let result = body();
    ANSWER.with(|cell| cell.set(before));
    result
}
