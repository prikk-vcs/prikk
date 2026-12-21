// SPDX-License-Identifier: Apache-2.0
//! 0.70.0 Series 4, Part 4a: **a closed or failing standard error stops the printing, never the work.**
//!
//! `std::eprintln!` panics when the write fails (exit `101`, after the command had taken its locks or begun to write). The macros here shadow it for a file that imports them
//! (`use crate::stderr::eprintln;`, as `stdout.rs`'s `println!` is imported), and write through [`prikk_store::write_stderr_line`], the one writer: a failed write loses that
//! line and nothing else (the next is tried), and the command goes on to its own exit code. A new `std::eprintln!` is refused by `#![deny(clippy::print_stderr)]` in this crate's root.

macro_rules! eprintln {
    () => {
        ::prikk_store::write_stderr_line("")
    };
    ($($arg:tt)*) => {
        ::prikk_store::write_stderr_line(&::std::format!($($arg)*))
    };
}

pub(crate) use eprintln;
