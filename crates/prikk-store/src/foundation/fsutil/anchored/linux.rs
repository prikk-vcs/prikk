//! The Linux implementation of the durability contract (DC-76). Every method here is the exact
//! code that lived directly in `anchored.rs`'s free functions before this increment — moved, not
//! rewritten — so this file changes *where* the guarantee is stated, never *how* it is provided.
//! `Linux` is the sole implementor; no `target_os` gate is relaxed by this file's existence.

use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;

use prikk_error::Result;

use super::directory::{
    MutationRoot, open_existing_directory_required, prepare_directory_required,
};
use super::regular::{
    append_all_vectored, open_append_regular, open_existing_regular, open_new_regular,
    required_file_name, required_parent,
};
use super::{failpoints, io_error, prikk_to_io};
use crate::foundation::fsutil::contract::DurabilityContract;
use crate::foundation::fsutil::temporary_path;

use rustix::fs::{self, OFlags};

/// The Linux durability contract implementation. Zero-sized: every method is stateless, dispatched
/// statically (no `dyn`), exactly as free functions were before this increment.
pub(in crate::foundation::fsutil) struct LinuxDurability;

impl DurabilityContract for LinuxDurability {
    fn atomic_replace(&self, root: &MutationRoot, relative: &Path, bytes: &[u8]) -> Result<()> {
        let parent = required_parent(relative)?;
        let destination = required_file_name(relative)?;
        let directory = prepare_directory_required(root, parent)?;
        let temp_path = temporary_path(relative, root.writer_token())?;
        let temp_name = required_file_name(&temp_path)?;
        let fd = open_new_regular(&directory.fd, temp_name).map_err(io_error)?;
        let mut file = File::from(fd);
        file.write_all(bytes)?;
        failpoints::mutable_file_sync()?;
        super::sync_file(&file)?;
        drop(file);
        failpoints::mutable_rename()?;
        fs::renameat(&directory.fd, temp_name, &directory.fd, destination).map_err(io_error)?;
        failpoints::mutable_parent_sync()?;
        directory.sync()
    }

    fn durable_append_reporting_offset(
        &self,
        root: &MutationRoot,
        relative: &Path,
        bytes: &[u8],
    ) -> Result<u64> {
        let directory = open_existing_directory_required(root, required_parent(relative)?)?;
        // 0.55.0 step 3 Part 2 (sync stage i): no directory sync here. `open_append_regular` opens
        // without `OFlags::CREATE` (`regular.rs:80`-`82`, RFC 102 Stage 5 design-v1.md §14.3/§14.5:
        // "requires an existing file rather than falling back to creation") and refuses a missing
        // one rather than creating it, so this call never adds a directory entry -- there is no
        // creation event here to make durable. Content durability (the file sync below) is the
        // whole of this contract (RFC 102 §3: "appending to or updating a file that already has a
        // name requires only content durability").
        let fd = open_append_regular(&directory.fd, root, relative)?;
        let mut file = File::from(fd);
        // The length before the append, from the descriptor the record is appended to (see the trait method's doc).
        let offset = file.metadata()?.len();
        failpoints::append_write()?;
        file.write_all(bytes)?;
        failpoints::required_file_sync()?;
        super::sync_file(&file)?;
        Ok(offset)
    }

    fn append_without_sync(
        &self,
        root: &MutationRoot,
        relative: &Path,
        bytes: &[u8],
    ) -> Result<()> {
        let directory = open_existing_directory_required(root, required_parent(relative)?)?;
        let fd = open_append_regular(&directory.fd, root, relative)?;
        failpoints::append_write()?;
        File::from(fd).write_all(bytes)?;
        Ok(())
    }

    fn durable_append_pair_reporting_offset(
        &self,
        root: &MutationRoot,
        relative: &Path,
        head: &[u8],
        body: &[u8],
    ) -> Result<u64> {
        let directory = open_existing_directory_required(root, required_parent(relative)?)?;
        // `durable_append_reporting_offset`'s open, length and sync, unchanged; only the write is one `writev` of the two pieces.
        let fd = open_append_regular(&directory.fd, root, relative)?;
        let file = File::from(fd);
        let offset = file.metadata()?.len();
        failpoints::append_write()?;
        append_all_vectored(&file, head, body)?;
        failpoints::required_file_sync()?;
        super::sync_file(&file)?;
        Ok(offset)
    }

    fn append_pair_reporting_offset_without_sync(
        &self,
        root: &MutationRoot,
        relative: &Path,
        head: &[u8],
        body: &[u8],
    ) -> Result<u64> {
        let directory = open_existing_directory_required(root, required_parent(relative)?)?;
        // `durable_append_pair_reporting_offset` without its wait: the same open, length and one `writev`.
        let fd = open_append_regular(&directory.fd, root, relative)?;
        let file = File::from(fd);
        let offset = file.metadata()?.len();
        failpoints::append_write()?;
        append_all_vectored(&file, head, body)?;
        Ok(offset)
    }

    fn sync_appended_file(&self, root: &MutationRoot, relative: &Path) -> Result<()> {
        let directory = open_existing_directory_required(root, required_parent(relative)?)?;
        // The wait of every append made to this file since its last one: any descriptor of the file waits for all of its written bytes. No directory wait: the file already has its name.
        let fd = open_append_regular(&directory.fd, root, relative)?;
        let file = File::from(fd);
        failpoints::required_file_sync()?;
        super::sync_file(&file)?;
        Ok(())
    }

    fn durable_overwrite(
        &self,
        root: &MutationRoot,
        relative: &Path,
        offset: u64,
        bytes: &[u8],
    ) -> Result<()> {
        let directory = open_existing_directory_required(root, required_parent(relative)?)?;
        let fd = open_existing_regular(&directory.fd, root, relative, OFlags::WRONLY)?;
        let mut file = File::from(fd);
        failpoints::in_place_write()?;
        file.seek(SeekFrom::Start(offset))?;
        file.write_all(bytes)?;
        failpoints::required_file_sync()?;
        super::sync_file(&file)?;
        Ok(())
    }

    fn durable_truncate(&self, root: &MutationRoot, relative: &Path, len: u64) -> Result<()> {
        let directory = open_existing_directory_required(root, required_parent(relative)?)?;
        let fd = open_existing_regular(&directory.fd, root, relative, OFlags::WRONLY)?;
        let file = File::from(fd);
        failpoints::truncate()?;
        file.set_len(len)?;
        failpoints::required_file_sync()?;
        super::sync_file(&file)?;
        failpoints::required_directory_sync()?;
        directory.sync()
    }

    fn durable_truncate_to_empty(&self, root: &MutationRoot, relative: &Path) -> Result<()> {
        let directory = open_existing_directory_required(root, required_parent(relative)?)?;
        let fd = open_existing_regular(&directory.fd, root, relative, OFlags::WRONLY)?;
        let file = File::from(fd);
        failpoints::truncate()?;
        file.set_len(0)?;
        failpoints::required_file_sync()?;
        super::sync_file(&file)?;
        failpoints::required_directory_sync()?;
        directory.sync()
    }

    fn create_exclusive(
        &self,
        root: &MutationRoot,
        relative: &Path,
        bytes: &[u8],
    ) -> std::io::Result<()> {
        let parent = required_parent(relative).map_err(prikk_to_io)?;
        let directory = prepare_directory_required(root, parent).map_err(prikk_to_io)?;
        let fd = open_new_regular(
            &directory.fd,
            required_file_name(relative).map_err(prikk_to_io)?,
        )
        .map_err(std::io::Error::from)?;
        let mut file = File::from(fd);
        file.write_all(bytes)?;
        failpoints::required_file_sync().map_err(prikk_to_io)?;
        super::sync_file(&file)?;
        failpoints::required_directory_sync().map_err(prikk_to_io)?;
        directory.sync().map_err(prikk_to_io)
    }

    fn create_exclusive_without_directory_sync(
        &self,
        root: &MutationRoot,
        relative: &Path,
        bytes: &[u8],
    ) -> std::io::Result<()> {
        let parent = required_parent(relative).map_err(prikk_to_io)?;
        let directory = prepare_directory_required(root, parent).map_err(prikk_to_io)?;
        let fd = open_new_regular(
            &directory.fd,
            required_file_name(relative).map_err(prikk_to_io)?,
        )
        .map_err(std::io::Error::from)?;
        let mut file = File::from(fd);
        file.write_all(bytes)?;
        // The one sync a lock keeps: its body. `create_exclusive`'s directory sync is not made (P5b3a, option C).
        failpoints::required_file_sync().map_err(prikk_to_io)?;
        super::sync_file(&file)
    }

    fn set_permission_bits(&self, root: &MutationRoot, relative: &Path, mode: u32) -> Result<()> {
        let directory = open_existing_directory_required(root, required_parent(relative)?)?;
        let fd = open_existing_regular(&directory.fd, root, relative, OFlags::RDONLY)?;
        // Permission bits only (0o7777): a recorded mode carries the S_IFREG file-type bits
        // (e.g. `0o100_755`), which `fchmod` does not accept.
        fs::fchmod(&fd, fs::Mode::from_raw_mode(mode & 0o7777)).map_err(io_error)
    }

    fn remove_if_present(&self, root: &MutationRoot, relative: &Path) -> Result<bool> {
        let directory = open_existing_directory_required(root, required_parent(relative)?)?;
        failpoints::unlink()?;
        let removed = match fs::unlinkat(
            &directory.fd,
            required_file_name(relative)?,
            fs::AtFlags::empty(),
        ) {
            Ok(()) => true,
            Err(rustix::io::Errno::NOENT) => false,
            Err(error) => return Err(io_error(error)),
        };
        failpoints::cleanup_directory_sync()?;
        directory.sync()?;
        Ok(removed)
    }

    fn remove_if_present_without_sync(&self, root: &MutationRoot, relative: &Path) -> Result<bool> {
        let directory = open_existing_directory_required(root, required_parent(relative)?)?;
        failpoints::unlink()?;
        match fs::unlinkat(
            &directory.fd,
            required_file_name(relative)?,
            fs::AtFlags::empty(),
        ) {
            Ok(()) => Ok(true),
            Err(rustix::io::Errno::NOENT) => Ok(false),
            Err(error) => Err(io_error(error)),
        }
    }

    fn remove_empty_directory_if_present(
        &self,
        root: &MutationRoot,
        relative: &Path,
    ) -> Result<bool> {
        let directory = open_existing_directory_required(root, required_parent(relative)?)?;
        failpoints::unlink()?;
        let removed = match fs::unlinkat(
            &directory.fd,
            required_file_name(relative)?,
            fs::AtFlags::REMOVEDIR,
        ) {
            Ok(()) => true,
            Err(rustix::io::Errno::NOENT) => false,
            Err(error) => return Err(io_error(error)),
        };
        failpoints::cleanup_directory_sync()?;
        directory.sync()?;
        Ok(removed)
    }

    fn ensure_directory(&self, root: &MutationRoot, relative: &Path) -> Result<()> {
        prepare_directory_required(root, relative)?;
        Ok(())
    }

    fn durable_directory_entry(&self, root: &MutationRoot, relative: &Path) -> Result<()> {
        let directory = open_existing_directory_required(root, required_parent(relative)?)?;
        failpoints::required_directory_sync()?;
        directory.sync()
    }
}
