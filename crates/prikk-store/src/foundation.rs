//! RFC 131 §2 / RFC 130 §2.3's "foundation" candidate, adopted here: `layout`, `fsutil`,
//! `byte_cursor`, `file_codec`, `frame_resync`, `container`, `index`, `generation` share one role --
//! a wide, one-directional base every layer above reads from, none of them reaching back up.

pub(crate) mod byte_cursor;
pub(crate) mod container;
pub(crate) mod file_codec;
pub(crate) mod frame_resync;
pub(crate) mod frame_source;
pub(crate) mod fsutil;
pub(crate) mod generation;
pub(crate) mod import_journal_marker;
pub(crate) mod index;
pub(crate) mod kept_file;
pub(crate) mod layout;
pub(crate) mod tail_guard;
pub mod temp_files;
#[cfg(feature = "test-support")]
pub(crate) mod test_hooks;
