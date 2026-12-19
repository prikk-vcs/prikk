//! Where prikk looks for a signing seed (RFC 148 §3).
//!
//! **Two places per role, in order, and no third:**
//!
//! 1. `PRIKK_<ROLE>_SEED_FILE`, if set — a path, an override, the escape hatch;
//! 2. otherwise `<default key directory>/<role>.seed`.
//!
//! **There is no environment channel for a seed.** `PRIKK_AUTHOR_SEED` and `PRIKK_MAINTAINER_SEED`
//! were that channel until 0.40.0, which stopped reading them and *refused* rather than ignoring
//! them, so that nobody's automation could silently start signing with a different key than it
//! thought it was using. That window was deliberately one release wide and closed in 0.41.0: the
//! variables are now simply unread, like any other name prikk knows nothing about. What replaced the
//! refusal is `prikk key status`, which answers "which key will actually sign here" directly instead
//! of waiting for a signing attempt to object.
//!
//! The default directory is resolved by prikk itself, with no dependency, and has exactly one
//! candidate per platform — never a repository, never a parent directory, never a fallback chain
//! beyond the single `XDG`-then-`HOME` step the XDG spec itself defines.

use std::path::{Path, PathBuf};

use crate::commands::CliError;

/// The two signing roles. Each names its own environment variables and its own file, so no call
/// site spells a variable name and none can drift from another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Author,
    Maintainer,
}

impl Role {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Role::Author => "author",
            Role::Maintainer => "maintainer",
        }
    }

    /// The **legacy** default key id: the role word, used when `PRIKK_<ROLE>_KEY_ID` is unset and no
    /// key-id file sits beside the seed — a seed made before 0.45.0. Every such installation shares it.
    pub(crate) const fn legacy_key_id(self) -> &'static str {
        self.label()
    }

    pub(crate) const fn key_id_file_name(self) -> &'static str {
        match self {
            Role::Author => "author.key-id",
            Role::Maintainer => "maintainer.key-id",
        }
    }

    pub(crate) const fn key_id_var(self) -> &'static str {
        match self {
            Role::Author => "PRIKK_AUTHOR_KEY_ID",
            Role::Maintainer => "PRIKK_MAINTAINER_KEY_ID",
        }
    }

    pub(crate) const fn seed_file_var(self) -> &'static str {
        match self {
            Role::Author => "PRIKK_AUTHOR_SEED_FILE",
            Role::Maintainer => "PRIKK_MAINTAINER_SEED_FILE",
        }
    }

    pub(crate) const fn seed_file_name(self) -> &'static str {
        match self {
            Role::Author => "author.seed",
            Role::Maintainer => "maintainer.seed",
        }
    }
}

/// The one directory prikk keeps keys in, per platform.
///
/// Unix (Linux, macOS, BSD): `$XDG_CONFIG_HOME/prikk`, else `$HOME/.config/prikk`.
/// Windows: `%APPDATA%\prikk`.
///
/// **No second candidate and no search.** A key directory that is sometimes one place and sometimes
/// another is a key directory nobody can reason about: "which key signed this?" must have one
/// answer, and `PRIKK_<ROLE>_SEED_FILE` is the only way to change it.
#[cfg(unix)]
pub(crate) fn default_key_dir() -> std::result::Result<PathBuf, CliError> {
    if let Some(xdg) = non_empty_var("XDG_CONFIG_HOME") {
        return Ok(PathBuf::from(xdg).join("prikk"));
    }
    let home = non_empty_var("HOME").ok_or_else(|| {
        CliError::Failure(
            "cannot locate prikk's key directory: neither XDG_CONFIG_HOME nor HOME is set. Set \
             one of them, or point PRIKK_AUTHOR_SEED_FILE/PRIKK_MAINTAINER_SEED_FILE at your seed \
             files directly"
                .to_string(),
        )
    })?;
    Ok(PathBuf::from(home).join(".config").join("prikk"))
}

/// Windows: `%APPDATA%` is per-user by platform ACL, which is what this directory relies on for
/// confidentiality — there is no mode bit to set and none is set. Stated here and in
/// `docs/src/guide/first-run.md`, because relying on an inherited ACL silently is exactly the thing
/// `key generate --out` refuses to do for an arbitrary path.
#[cfg(windows)]
pub(crate) fn default_key_dir() -> std::result::Result<PathBuf, CliError> {
    let appdata = non_empty_var("APPDATA").ok_or_else(|| {
        CliError::Failure(
            "cannot locate prikk's key directory: APPDATA is not set. Set it, or point \
             PRIKK_AUTHOR_SEED_FILE/PRIKK_MAINTAINER_SEED_FILE at your seed files directly"
                .to_string(),
        )
    })?;
    Ok(PathBuf::from(appdata).join("prikk"))
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn default_key_dir() -> std::result::Result<PathBuf, CliError> {
    Err(CliError::Failure(
        "prikk has no default key directory on this platform -- set \
         PRIKK_AUTHOR_SEED_FILE/PRIKK_MAINTAINER_SEED_FILE to name your seed files directly"
            .to_string(),
    ))
}

fn non_empty_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Where this role's seed is read from: the override if set, otherwise the default directory's file.
///
/// **An override that is set always wins, even when the file is missing.** Falling back to the
/// default file would mean a typo in `PRIKK_AUTHOR_SEED_FILE` signs with a different key than the
/// operator named, silently — the same class of failure the retired environment channel was removed
/// to prevent.
pub(crate) fn seed_path(role: Role) -> std::result::Result<PathBuf, CliError> {
    if let Some(path) = non_empty_var(role.seed_file_var()) {
        return Ok(PathBuf::from(path));
    }
    Ok(default_key_dir()?.join(role.seed_file_name()))
}

/// Where a seed was looked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SeedSource {
    /// `PRIKK_<ROLE>_SEED_FILE` was set and names this path.
    Override,
    /// No override; the key directory's own file for this role.
    KeyDirectory,
}

impl SeedSource {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            SeedSource::Override => "seed-file-override",
            SeedSource::KeyDirectory => "key-directory",
        }
    }
}

/// Why a seed is not usable. RFC 150 §2's `reason` vocabulary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Unusable {
    /// The key directory's file is not there.
    Missing,
    /// `PRIKK_<ROLE>_SEED_FILE` was set and that file is not there. Distinct from `Missing` on
    /// purpose: the operator named a path, and the answer must be about *that* path.
    OverrideMissing,
    /// Unix mode rule: group or other can read it.
    ReadableByOthers { mode: u32 },
    /// Present and private, but not 64 hex characters.
    Undecodable { detail: String },
    /// The key-id file beside the seed does not hold the id derived from this seed: a replaced seed, a
    /// copied file, or hand-edited content. A custom id is `PRIKK_<ROLE>_KEY_ID`'s job, never the file's.
    KeyIdFileMismatch {
        path: PathBuf,
        file_id: String,
        derived_id: String,
    },
}

impl Unusable {
    /// The machine-readable reason, RFC 150 §2's own vocabulary.
    pub(crate) fn code(&self) -> String {
        match self {
            Unusable::Missing => "missing".to_string(),
            Unusable::OverrideMissing => "override-missing".to_string(),
            Unusable::ReadableByOthers { mode } => format!("readable-by-others (mode {mode:04o})"),
            Unusable::Undecodable { .. } => "undecodable".to_string(),
            Unusable::KeyIdFileMismatch { .. } => "key-id-file-mismatch".to_string(),
        }
    }
}

/// One role's key material, as a **question answered** rather than an operation attempted.
///
/// RFC 150 §1: `commit`/`seal` and `key status` must not drift, so there is one computation and two
/// readers. This is it. The signing path calls [`read_seed`], which is a thin turn of a not-usable
/// status into the refusal message it has always printed; `key status` renders the same status
/// without signing anything. A change to the rule changes both, or neither.
pub(crate) struct KeyStatus {
    pub(crate) role: Role,
    pub(crate) source: SeedSource,
    pub(crate) path: PathBuf,
    pub(crate) key_id: String,
    /// Where `key_id` came from.
    pub(crate) key_id_source: KeyIdSource,
    /// `Ok` with the seed when usable; `Err` with the reason when not.
    pub(crate) seed: std::result::Result<[u8; prikk_crypto::ED25519_KEY_LEN], Unusable>,
}

impl KeyStatus {
    pub(crate) fn usable(&self) -> bool {
        self.seed.is_ok()
    }

    pub(crate) fn public_key_hex(&self) -> Option<String> {
        self.seed.as_ref().ok().map(|seed| {
            prikk_hash::to_hex(&prikk_crypto::Ed25519KeyPair::from_seed(seed).public_key_bytes())
        })
    }
}

/// Where a key id came from (RFC 135 addendum, distinct default key ids, rule 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum KeyIdSource {
    /// `PRIKK_<ROLE>_KEY_ID`.
    Environment,
    /// The key-id file beside the seed, at this path.
    KeyFile(PathBuf),
    /// No variable and no file: the legacy role word.
    LegacyDefault,
}

impl KeyIdSource {
    /// `key-status-v1`'s `key_id_source` value.
    pub(crate) const fn as_str(&self) -> &'static str {
        match self {
            KeyIdSource::Environment => "environment",
            KeyIdSource::KeyFile(_) => "key-file",
            KeyIdSource::LegacyDefault => "default",
        }
    }
}

/// **The temporary files a `setup` or `key generate` that stopped left beside this seed and its key-id file** (0.61.0 Series 1 part 4): `<seed>.tmp.<pid>.<nanos>` and
/// `<key-id file>.tmp.<pid>.<nanos>`. **No prikk command deletes key material, and that stays:** `key status` lists them as the user's to remove. Sorted; empty when none.
pub(crate) fn key_temporaries(seed_path: &Path) -> Vec<PathBuf> {
    let Some(directory) = seed_path.parent() else {
        return Vec::new();
    };
    let mut prefixes = Vec::new();
    if let Some(name) = seed_path.file_name() {
        prefixes.push(format!("{}.tmp.", name.to_string_lossy()));
    }
    if let Some(name) = key_id_path(seed_path).file_name() {
        prefixes.push(format!("{}.tmp.", name.to_string_lossy()));
    }
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            prefixes.iter().any(|prefix| name.starts_with(prefix))
        })
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}

/// The default id of a new key: `ed25519-` and the first 16 lowercase hex characters of its public key.
/// Role-neutral: one seed has one id, whichever role uses it. A name, not a security property — binding
/// one id to one public key is what enforces identity.
pub(crate) fn derived_key_id(seed: &[u8; prikk_crypto::ED25519_KEY_LEN]) -> String {
    // 0.61.0 Series 1 part 2: the one function both doors share (`trust maintainer add` checks an id against it too).
    prikk_crypto::derived_key_id(&prikk_crypto::Ed25519KeyPair::from_seed(seed).public_key_bytes())
}

/// The key-id file that belongs to the seed at `seed_path`: `<role>.key-id` for the key directory's own
/// `<role>.seed`, otherwise `<seed path>.key-id`.
pub(crate) fn key_id_path(seed_path: &Path) -> PathBuf {
    if let (Ok(key_dir), Some(name)) = (default_key_dir(), seed_path.file_name()) {
        if seed_path.parent() == Some(key_dir.as_path()) {
            for role in [Role::Author, Role::Maintainer] {
                if name == role.seed_file_name() {
                    return key_dir.join(role.key_id_file_name());
                }
            }
        }
    }
    let mut name = seed_path.as_os_str().to_owned();
    name.push(".key-id");
    PathBuf::from(name)
}

/// **The one key id resolution** (rule 3), used by every signer, by `setup` and by `key status`:
/// `PRIKK_<ROLE>_KEY_ID` if set; otherwise the key-id file beside `seed_path`; otherwise the legacy role
/// word. Returns the id, its source, and — when the file exists and the seed decodes — a mismatch if the
/// file does not hold the id derived from that seed (rule 4).
pub(crate) fn resolve_key_id(
    role: Role,
    seed_path: &Path,
    seed: &std::result::Result<[u8; prikk_crypto::ED25519_KEY_LEN], Unusable>,
) -> std::result::Result<(String, KeyIdSource, Option<Unusable>), CliError> {
    match std::env::var(role.key_id_var()) {
        Ok(value) if value.trim().is_empty() => {
            return Err(CliError::Usage(format!(
                "{} must not be empty",
                role.key_id_var()
            )));
        }
        Ok(value) => return Ok((value, KeyIdSource::Environment, None)),
        Err(_) => {}
    }
    let file = key_id_path(seed_path);
    match std::fs::read_to_string(&file) {
        Ok(contents) => {
            let file_id = contents.strip_suffix('\n').unwrap_or(&contents).to_string();
            let mismatch = match seed {
                Ok(seed) => {
                    let derived_id = derived_key_id(seed);
                    (file_id != derived_id).then(|| Unusable::KeyIdFileMismatch {
                        path: file.clone(),
                        file_id: file_id.clone(),
                        derived_id,
                    })
                }
                Err(_) => None,
            };
            Ok((file_id, KeyIdSource::KeyFile(file), mismatch))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok((
            role.legacy_key_id().to_string(),
            KeyIdSource::LegacyDefault,
            None,
        )),
        Err(err) => Err(CliError::Failure(format!(
            "cannot read {}: {err}",
            file.display()
        ))),
    }
}

/// Refuse to create a seed at `seed_path` if it, or the key-id file that would belong to it, already
/// exists — naming both paths, and before either is written. A leftover key-id file beside a new seed
/// would otherwise be refused at the first signature.
///
/// **0.59.0 K6: it says which file it found.** A whole pair is an existing key (`refusing to overwrite`, as before). A torn seed or key-id file, and
/// a key-id file with no seed beside it, are what an interrupted `setup` or `key generate` left: the sentence says so, says nothing was signed with
/// it, and names the files to remove (`prikk` never deletes a key file).
pub(crate) fn require_new_key_paths(seed_path: &Path) -> std::result::Result<(), CliError> {
    let key_id_file = key_id_path(seed_path);
    if !(seed_path.exists() || key_id_file.exists()) {
        return Ok(());
    }
    if let Some(sentence) = interrupted_key_sentence(seed_path) {
        return Err(CliError::Failure(sentence));
    }
    Err(CliError::Failure(format!(
        "refusing to overwrite an existing file: a new seed needs both {} and {} to be absent",
        seed_path.display(),
        key_id_file.display()
    )))
}

/// Whether `text` is a strict prefix of what `prikk` writes into a key-id file (`ed25519-` and 16 lowercase hex characters, then a newline; the id
/// without its newline is whole enough, and reads as the id), including nothing at all: a file that a kill left part-written. A different id, a
/// hand-edited file, is not.
fn is_part_of_a_key_id(text: &str) -> bool {
    const PREFIX: &str = "ed25519-";
    let body = text.strip_suffix('\n').unwrap_or(text);
    if body.len() >= PREFIX.len() + 16 {
        return false;
    }
    match body.strip_prefix(PREFIX) {
        Some(hex) => hex
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
        None => PREFIX.starts_with(body),
    }
}

/// Whether `text` is a seed file a kill left part-written: hex characters, fewer than 64 (the whole seed is 64 and a newline).
pub(crate) fn is_part_of_a_seed(text: &str) -> bool {
    let body = text.trim_end_matches('\n');
    body.len() < 64 && body.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The files of the pair that exist, as the sentence's removal list (`a` and `b`, each in backticks).
fn pair_to_remove(seed_path: &Path) -> String {
    let paths: Vec<String> = [seed_path.to_path_buf(), key_id_path(seed_path)]
        .into_iter()
        .filter(|path| path.exists())
        .map(|path| format!("`{}`", path.display()))
        .collect();
    paths.join(" and ")
}

/// The sentence for a key file that is not whole, or a key-id with no seed, when the files beside `seed_path` show one; `None` for a whole pair or anything
/// else. **One sentence for every reader of a seed** (`commit`, `seal`, `setup`, `key generate`, `key public`, `key status`).
///
/// **It says what was checked, not who did it (0.59.0 K7).** No mechanism tells a seed a kill left short from a seed that signed and was damaged later (K6
/// makes the first impossible from now on, so on a machine running this version the second is the likelier), so the sentence has **both branches**: if this
/// key never signed anything (a new install), remove the pair's files and run the command again; if it did, the file is damaged, restore it from your
/// backup, and removing the files would lose that key's name (the key id, which the key-id file holds, says which backup). `prikk` deletes nothing.
pub(crate) fn interrupted_key_sentence(seed_path: &Path) -> Option<String> {
    let key_id_file = key_id_path(seed_path);
    let seed_len = std::fs::metadata(seed_path).ok().map(|meta| meta.len());
    let seed_text = std::fs::read_to_string(seed_path).ok();
    let id_len = std::fs::metadata(&key_id_file).ok().map(|meta| meta.len());
    let id_text = std::fs::read_to_string(&key_id_file).ok();
    // The key id, when its file is whole: the name of the key the backup holds.
    let known_id = id_text
        .as_deref()
        .filter(|text| !text.trim().is_empty() && !is_part_of_a_key_id(text))
        .map(|text| text.trim().to_owned());
    let two_branches = |damaged: &str| {
        let name = known_id.as_ref().map_or_else(String::new, |id| {
            format!(" (key id {id}, in `{}`)", key_id_file.display())
        });
        format!(
            "if this key never signed anything (a new install), remove {} (prikk never deletes a key file), then run the command again; \
             if it did sign, {damaged}: restore it from your backup{name}, and removing these files loses that key's name",
            pair_to_remove(seed_path)
        )
    };
    let leaves = "as an interrupted setup or key generate leaves it";
    if let (Some(len), Some(text)) = (seed_len, &seed_text) {
        if is_part_of_a_seed(text) {
            return Some(format!(
                "{} holds {len} bytes, not a whole seed (64 hex characters and a newline), {leaves}; {}",
                seed_path.display(),
                two_branches("the seed is damaged")
            ));
        }
    }
    if let (Some(len), Some(text)) = (id_len, &id_text) {
        if is_part_of_a_key_id(text) {
            return Some(format!(
                "{} holds {len} bytes, not a whole key id, {leaves}; {}",
                key_id_file.display(),
                two_branches("the key id file is damaged")
            ));
        }
    }
    if seed_len.is_none() && id_len.is_some() {
        return Some(format!(
            "{} is here and {} is not: no key exists here, {leaves} (the key id is written first); {}",
            key_id_file.display(),
            seed_path.display(),
            two_branches("the seed was lost")
        ));
    }
    None
}

/// What a seed that is not hex, or not 64 characters, says beyond what is wrong with it (0.59.0 K7): `prikk` cannot repair it and never deletes it, so the
/// way out is the backup. `key_id_file` is named when it is there: it holds the key's name.
pub(crate) fn unreadable_seed_sentence(detail: &str, seed_path: &Path) -> String {
    let key_id_file = key_id_path(seed_path);
    let name = if key_id_file.exists() {
        format!(" (its key id is in `{}`)", key_id_file.display())
    } else {
        String::new()
    };
    format!(
        "{detail}; this is not a seed prikk can read: if the file was damaged, restore it from your backup{name}; prikk never deletes a key file"
    )
}

/// Create a new key on disk: the key-id file **first**, then the seed (distinct default key ids, addendum
/// 2, F2). `prepare` runs every refusal the seed write can make before anything is written; both paths
/// must be absent. A crash between the two writes then leaves a key-id file with no seed — loud: signing
/// refuses with "no seed at …", and a retry refuses naming both paths. The other order would leave a seed
/// with no file, which silently signs under the colliding legacy id. Returns the key-id file's path.
pub(crate) fn write_new_key(
    seed: &[u8; prikk_crypto::ED25519_KEY_LEN],
    seed_path: &Path,
    prepare: impl FnOnce() -> std::result::Result<(), CliError>,
    write_seed: impl FnOnce() -> std::result::Result<(), CliError>,
) -> std::result::Result<PathBuf, CliError> {
    prepare()?;
    require_new_key_paths(seed_path)?;
    let key_id_file = write_key_id_file(seed_path, &derived_key_id(seed))?;
    #[cfg(test)]
    if FAIL_SEED_WRITE.with(|fail| fail.replace(false)) {
        return Err(CliError::Failure(
            "test seam: the seed write failed".to_string(),
        ));
    }
    write_seed()?;
    Ok(key_id_file)
}

#[cfg(test)]
thread_local! {
    static FAIL_SEED_WRITE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test seam, unreachable from production: make the next [`write_new_key`] on this thread fail at the seed
/// write, after the key-id file is written — the state a crash between the two writes leaves.
#[cfg(test)]
pub(crate) fn fail_next_seed_write_for_test() {
    FAIL_SEED_WRITE.with(|fail| fail.set(true));
}

/// Write the key-id file for a seed just created: the id and one trailing newline, `0600` on Unix (the key directory's ACL on Windows), **never
/// replacing** and never torn ([`publish_new_file`]).
pub(crate) fn write_key_id_file(
    seed_path: &Path,
    key_id: &str,
) -> std::result::Result<PathBuf, CliError> {
    let path = key_id_path(seed_path);
    publish_new_file(&path, format!("{key_id}\n").as_bytes())?;
    Ok(path)
}

/// **Create `path` whole or not at all, and never replace a file that is there** (0.59.0 K6).
///
/// A key file used to be created, then written (`create_new`, then `write_all`), so a kill between the two left an empty or part-written seed or key-id
/// in the user's key directory: every later `commit`, `seal` or `setup`, in any repository, refused it. Now the bytes go to a temporary beside `path`
/// (created `0600` on Unix, exclusively, so a same-named temporary is refused rather than reused), are synced, and are **published by a no-replace
/// rename** (`prikk_store::rename_new_directory_no_replace`: `renameat2(RENAME_NOREPLACE)` on Linux, `renamex_np(RENAME_EXCL)` on macOS,
/// `MoveFileExW` without `MOVEFILE_REPLACE_EXISTING` on Windows). A file already at `path` is refused and left as it was, whatever races; the temporary is
/// removed on every failure the process survives; a kill leaves the file absent, at most with a `<name>.tmp.<pid>.<nanos>` beside it. The parent is
/// synced on Unix (a directory has no sync on Windows, where the rename itself is written through). A file system without no-replace rename (the call
/// refuses with `EINVAL`) fails loudly here: there is no replacing fallback.
pub(crate) fn publish_new_file(path: &Path, contents: &[u8]) -> std::result::Result<(), CliError> {
    use std::io::Write;

    let name = path
        .file_name()
        .ok_or_else(|| CliError::Failure(format!("{} has no file name", path.display())))?;
    let mut temp_name = name.to_os_string();
    temp_name.push(format!(
        ".tmp.{}.{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos())
    ));
    let temp = path.with_file_name(temp_name);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temp)
        .map_err(|err| CliError::Failure(format!("failed to create {}: {err}", path.display())))?;
    let written = file.write_all(contents).and_then(|()| file.sync_all());
    drop(file);
    if let Err(err) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(CliError::Failure(format!(
            "failed to write {}: {err}",
            path.display()
        )));
    }
    if let Err(err) = prikk_store::rename_new_directory_no_replace(&temp, path) {
        let _ = std::fs::remove_file(&temp);
        return Err(CliError::Failure(
            if err.kind() == std::io::ErrorKind::AlreadyExists {
                format!("refusing to overwrite an existing file: {}", path.display())
            } else {
                format!("failed to create {}: {err}", path.display())
            },
        ));
    }
    sync_parent_directory(path)
}

#[cfg(unix)]
fn sync_parent_directory(path: &Path) -> std::result::Result<(), CliError> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::File::open(parent)
        .and_then(|directory| directory.sync_all())
        .map_err(|err| CliError::Failure(format!("failed to sync {}: {err}", parent.display())))
}

#[cfg(not(unix))]
fn sync_parent_directory(_path: &Path) -> std::result::Result<(), CliError> {
    Ok(())
}

/// Answer "what key material does this role have, and can it sign?" — reading, never refusing.
///
/// Every check the signing path applies lives here: the override-versus-default resolution, the Unix
/// mode rule, the decode. The only thing it does *not* do is turn a negative answer into an error,
/// because the whole point of RFC 150 is a command that can answer in exactly the states where
/// signing cannot.
pub(crate) fn status(role: Role) -> std::result::Result<KeyStatus, CliError> {
    let override_path = non_empty_var(role.seed_file_var());
    let (source, path) = match override_path {
        Some(path) => (SeedSource::Override, PathBuf::from(path)),
        None => (
            SeedSource::KeyDirectory,
            default_key_dir()?.join(role.seed_file_name()),
        ),
    };
    status_at(role, source, path)
}

/// The key id `role` is configured to sign with, and the refusal signing would give if its seed file is **absent** -- found without
/// opening the seed (0.58.0 B′b): a read-only command that must know *which* key an import would publish under (`bundle preview
/// --adopt`) reads the key-id file (or the variable), and `stat`s the seed's path; it never reads the secret. Only the importer, which
/// signs, can prove the id is the seed's.
pub(crate) fn configured_key_id_without_the_seed(
    role: Role,
) -> std::result::Result<(String, Option<CliError>), CliError> {
    let (source, path) = match non_empty_var(role.seed_file_var()) {
        Some(path) => (SeedSource::Override, PathBuf::from(path)),
        None => (
            SeedSource::KeyDirectory,
            default_key_dir()?.join(role.seed_file_name()),
        ),
    };
    let (key_id, key_id_source, _) = resolve_key_id(role, &path, &Err(Unusable::Missing))?;
    let missing = (!path.exists()).then_some(match source {
        SeedSource::Override => Unusable::OverrideMissing,
        SeedSource::KeyDirectory => Unusable::Missing,
    });
    let refusal = missing.map(|reason| {
        let status = KeyStatus {
            role,
            source,
            path: path.clone(),
            key_id: key_id.clone(),
            key_id_source,
            seed: Err(reason.clone()),
        };
        refusal_for(&status, &reason)
    });
    Ok((key_id, refusal))
}

/// What a plan needs to say about the maintainer key without opening its seed (0.60.0 J-3d: `ref complete --plan-only`): the key id the real run would sign as, the
/// seed's path, and whether a file is there. **The seed is never opened.**
pub(crate) fn configured_maintainer_key_for_a_plan()
-> std::result::Result<(String, PathBuf, bool), CliError> {
    let role = Role::Maintainer;
    let path = seed_path(role)?;
    let (key_id, _, _) = resolve_key_id(role, &path, &Err(Unusable::Missing))?;
    let found = path.exists();
    Ok((key_id, path, found))
}

/// [`status`] for a seed path already resolved.
fn status_at(
    role: Role,
    source: SeedSource,
    path: PathBuf,
) -> std::result::Result<KeyStatus, CliError> {
    let seed = read_seed_at(&path, source);
    let (key_id, key_id_source, mismatch) = resolve_key_id(role, &path, &seed)?;
    let seed = match mismatch {
        Some(mismatch) => Err(mismatch),
        None => seed,
    };
    Ok(KeyStatus {
        role,
        source,
        path,
        key_id,
        key_id_source,
        seed,
    })
}

fn read_seed_at(
    path: &Path,
    source: SeedSource,
) -> std::result::Result<[u8; prikk_crypto::ED25519_KEY_LEN], Unusable> {
    if !path.exists() {
        return Err(match source {
            SeedSource::Override => Unusable::OverrideMissing,
            SeedSource::KeyDirectory => Unusable::Missing,
        });
    }
    if let Some(mode) = group_or_other_readable_mode(path) {
        return Err(Unusable::ReadableByOthers { mode });
    }
    let contents = std::fs::read_to_string(path).map_err(|err| Unusable::Undecodable {
        detail: format!("cannot read {}: {err}", path.display()),
    })?;
    // 0.59.0 K6: a seed a kill left part-written is said to be that, with the files to remove, not "must be 64 hex characters, got N".
    if is_part_of_a_seed(&contents) {
        if let Some(detail) = interrupted_key_sentence(path) {
            return Err(Unusable::Undecodable { detail });
        }
    }
    crate::decode_seed_hex(contents.trim(), &path.display().to_string()).map_err(|detail| {
        Unusable::Undecodable {
            detail: unreadable_seed_sentence(&detail, path),
        }
    })
}

/// The mode, when group or other can read this file. Unix only: there is a mode to check.
///
/// On Windows the key directory relies on `%APPDATA%`'s per-user ACL (see [`default_key_dir`]) and an
/// arbitrary `--*-seed-out` path is refused outright by `key.rs`, so there is no
/// silent-inherited-permissions case left to check for.
#[cfg(unix)]
fn group_or_other_readable_mode(path: &Path) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;

    let mode = std::fs::metadata(path).ok()?.permissions().mode() & 0o777;
    (mode & 0o077 != 0).then_some(mode)
}

#[cfg(not(unix))]
fn group_or_other_readable_mode(_path: &Path) -> Option<u32> {
    None
}

/// Read this role's seed for **signing**: turn [`status`]'s answer into the refusal the signing path
/// has always printed.
///
/// RFC 150 §1: this is the thin half. Every rule it enforces is computed in [`status`], so
/// `key status` cannot say "usable" where `commit` refuses, or the reverse —
/// `commit_and_key_status_agree_on_every_state` perturbs the shared query to prove it.
pub(crate) fn read_seed(
    role: Role,
) -> std::result::Result<[u8; prikk_crypto::ED25519_KEY_LEN], CliError> {
    let status = status(role)?;
    match &status.seed {
        Ok(seed) => Ok(*seed),
        Err(reason) => Err(refusal_for(&status, reason)),
    }
}

/// The message the signing path prints for a not-usable status. Unchanged wording from RFC 148.
fn refusal_for(status: &KeyStatus, reason: &Unusable) -> CliError {
    let shown = status.path.display().to_string();
    match reason {
        // 0.59.0 K6: a key-id file with no seed beside it is an interrupted key creation, and the way out is to remove it (`key generate --out` over
        // it would refuse): say that, not "create one".
        Unusable::Missing | Unusable::OverrideMissing
            if interrupted_key_sentence(&status.path).is_some() =>
        {
            CliError::Failure(format!(
                "{} signing is required: {}",
                status.role.label(),
                interrupted_key_sentence(&status.path).unwrap_or_default()
            ))
        }
        Unusable::Missing | Unusable::OverrideMissing => CliError::Failure(format!(
            "{} signing is required: no seed at {shown}. Create one with {}, run `prikk setup` in a new project directory, or set {} to an existing seed \
             file{}",
            status.role.label(),
            prikk_store::new_key_command_at(
                &shown,
                &key_id_path(&status.path).display().to_string()
            ),
            status.role.seed_file_var(),
            author_only_clause(status)
        )),
        Unusable::ReadableByOthers { mode } => CliError::Failure(format!(
            "{shown} is readable by group or other (mode {mode:04o}); run `chmod 600 {shown}`"
        )),
        Unusable::Undecodable { detail } => CliError::Failure(detail.clone()),
        Unusable::KeyIdFileMismatch { .. } if interrupted_key_sentence(&status.path).is_some() => {
            CliError::Failure(format!(
                "{} signing refused: {}",
                status.role.label(),
                interrupted_key_sentence(&status.path).unwrap_or_default()
            ))
        }
        Unusable::KeyIdFileMismatch {
            path,
            file_id,
            derived_id,
        } => CliError::Failure(format!(
            "{} signing refused: {} holds key id {file_id}, but the seed at {shown} derives \
             {derived_id} -- the file does not belong to this seed. Restore the seed it belongs to, \
             or restore the key id file from your backup; removing the file would make this key sign as `{legacy}`, which is not the id it \
             signed under; a custom key id is set with {}, never by editing the file",
            status.role.label(),
            path.display(),
            status.role.key_id_var(),
            legacy = status.role.label().to_lowercase()
        )),
    }
}

/// **The clause for a machine that holds an author key and no maintainer key** (0.60.0 J-3d; RFC 172 §2 item 3): the first step to a maintainer key for this
/// repository, then the trust line `key generate` prints, then the variable. **True in every state it is shown in:** an author-only machine and a maintainer who
/// deleted both maintainer files read the same, so it names no "receiving maintainer". Shown only for a maintainer seed missing from the key directory (a missing
/// override is a path someone named, and the machine may hold a maintainer key elsewhere) and only when the author key is usable.
fn author_only_clause(status: &KeyStatus) -> String {
    if status.role != Role::Maintainer || status.source != SeedSource::KeyDirectory {
        return String::new();
    }
    let author_usable = self::status(Role::Author).is_ok_and(|author| author.usable());
    if !author_usable {
        return String::new();
    }
    format!(
        "; this machine holds an author key and no maintainer key: to make one for this repository, {}, then the `prikk trust maintainer add` line \
         it prints, then set PRIKK_MAINTAINER_SEED_FILE to <path>",
        prikk_store::new_key_to_path(prikk_store::NewKeyRole::Maintainer)
    )
}

/// This role's key id and seed for **signing**, from one [`status`] answer — so the id a signature
/// carries is the id `key status` reports.
pub(crate) fn signing_key(
    role: Role,
) -> std::result::Result<(String, [u8; prikk_crypto::ED25519_KEY_LEN]), CliError> {
    let status = status(role)?;
    match &status.seed {
        // 0.67.0 Series 3 C8: a key id that is not one is refused naming where it came from, not as an "invalid signature".
        Ok(seed) => match prikk_object::Signature::key_id_problem(&status.key_id) {
            Some(problem) => {
                let from = match &status.key_id_source {
                    KeyIdSource::Environment => role.key_id_var().to_string(),
                    KeyIdSource::KeyFile(path) => path.display().to_string(),
                    KeyIdSource::LegacyDefault => "the default key id".to_string(),
                };
                Err(CliError::Failure(format!(
                    "{from} holds `{}`, which is not a key id: a key id {problem}",
                    status.key_id
                )))
            }
            None => Ok((status.key_id.clone(), *seed)),
        },

        Err(reason) => Err(refusal_for(&status, reason)),
    }
}

/// Create the default key directory, private to this user, and return it.
///
/// `0700` on Unix. On Windows the directory inherits `%APPDATA%`'s per-user ACL, which is the whole
/// of its confidentiality story and is documented as such.
pub(crate) fn ensure_key_dir() -> std::result::Result<PathBuf, CliError> {
    let dir = default_key_dir()?;
    std::fs::create_dir_all(&dir)
        .map_err(|err| CliError::Failure(format!("failed to create {}: {err}", dir.display())))?;
    set_key_dir_mode(&dir)?;
    Ok(dir)
}

#[cfg(unix)]
fn set_key_dir_mode(dir: &Path) -> std::result::Result<(), CliError> {
    use std::os::unix::fs::PermissionsExt;

    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(|err| {
        CliError::Failure(format!(
            "failed to set mode 0700 on {}: {err}",
            dir.display()
        ))
    })
}

#[cfg(not(unix))]
fn set_key_dir_mode(_dir: &Path) -> std::result::Result<(), CliError> {
    Ok(())
}

#[cfg(test)]
mod tests;
