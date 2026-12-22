//! Shared CLI end-to-end test harness (DC-67; moved here 0.55.0 G2 Part A).
//!
//! DC-61, DC-65, and DC-66's test files each rolled their own `commit`/`seal`/key setup — copy-pasted
//! three times before this consolidation. Every test in `dc67_ordinary_use_conformance.rs` uses this
//! module instead of a fourth (and fifth, sixth, ...) copy. Existing files are left as they are; this
//! is not a retrofit, only the point past which no one should copy-paste it again.
//!
//! **0.55.0 G2 Part A moved this out of `crates/prikk-cli/tests/support/` and into its own crate,
//! `prikk-test-support`, a dev-dependency of `prikk` only.** Before this round, `mod support;` meant
//! this file (then 906 lines combined with `json.rs`) was textually included into, and recompiled as
//! part of, every one of `prikk`'s own ~141 separate integration-test binaries. As a real crate it
//! compiles once; every test binary links the already-built `rlib` instead.
//! `crates/prikk-cli/tests/support/mod.rs` still exists, now as a two-line re-export of this crate,
//! so every existing `mod support;` (and `merge_evidence_support/mod.rs`'s own
//! `#[path = "../support/mod.rs"]`) keeps resolving unchanged — no test file's call sites moved.

#![allow(dead_code)]
// The helpers below are fixture plumbing: a failure to create a scratch directory is a broken
// machine, not a condition a test should carry a `Result` for.
#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

/// RFC 147 §2e: the one JSON value parser for CLI end-to-end tests, so a test that reads
/// `--format json` does not carry a third hand-written copy of one.
pub mod json;

/// 0.59.0 K3: the real-kill sweep's ptrace driver (Linux x86_64 only; the module is empty elsewhere).
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub mod ptrace_sweep;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

/// Where the `prikk` binary is for this test process, resolved once (0.55.0 G2 Part A2, changed by 0.57.0 prep P3b).
///
/// **Why not `env!("CARGO_BIN_EXE_prikk")` here:** that macro only resolves at compile time, for the rustc invocation building an
/// integration test or benchmark belonging to the *same package* as the `[[bin]]` target it names. `prikk` (`crates/prikk-cli`)
/// has no `[lib]` target, so nothing -- including this crate -- can form a Cargo dependency edge to it, and this crate's own
/// compilation is a separate rustc invocation from `prikk`'s own test compilation. (`tests/harness_self_test/support_binary_identity.rs`
/// resolves it in the test crate and proves the two agree.)
///
/// **Why not Part A's nested `cargo build --tests -p prikk`** (`.git-exclude/reviewed/0.55.0-g2-A-review-v1.md`): it ran a real
/// `cargo` subprocess inside every one of ~141 test-binary processes and *inferred* the profile, target, features and lock rather
/// than reusing the binary `cargo test` itself already built.
///
/// **What this does instead, in order (measured on 2026-11-13, `probe-env.txt`):**
/// 1. **`CARGO_BIN_EXE_prikk` in the test process's environment.** Cargo 1.100.0 sets it when it runs an integration test
///    (`<profile>/prikk`); Cargo 1.85.0 does not. It is Cargo's own answer, so it is used whenever it is there.
/// 2. **Otherwise the layout older Cargo uses:** a test executable at `<profile>/deps/<name>-<hash>` has the binary at
///    `<profile>/prikk` (this executable's parent's parent). Cargo 1.100.0 moved test executables to
///    `<profile>/build/prikk/<hash>/out/<name>-<hash>`, so for that Cargo this guess names a directory -- which is why (1) comes first
///    and why the result is checked.
///
/// **The result is checked** ([`resolve_prikk_binary`]): a path that is not a regular file panics with a sentence naming the
/// path, where it came from, and what was found there, instead of a `NotFound` at the first `init`.
fn locate_prikk_binary() -> PathBuf {
    let exe = std::env::current_exe()
        .unwrap_or_else(|err| panic!("current_exe() (to locate the prikk binary): {err}"));
    let from_cargo = std::env::var_os("CARGO_BIN_EXE_prikk").map(PathBuf::from);
    resolve_prikk_binary(from_cargo, &exe).unwrap_or_else(|message| panic!("{message}"))
}

/// The rule behind `locate_prikk_binary` (private), on values, so a test can feed it each situation: `from_cargo` is the value of
/// `CARGO_BIN_EXE_prikk` in the test process's environment, if any; `test_exe` is this test executable's path.
///
/// # Errors
///
/// A sentence naming the candidate path, where it came from, and what is there, when the candidate is not a regular file.
pub fn resolve_prikk_binary(
    from_cargo: Option<PathBuf>,
    test_exe: &Path,
) -> Result<PathBuf, String> {
    let (candidate, source) = match from_cargo {
        Some(path) => (
            path,
            "CARGO_BIN_EXE_prikk, which Cargo sets when it runs this test".to_string(),
        ),
        None => {
            let deps_dir = test_exe.parent().ok_or_else(|| {
                format!("{test_exe:?} (this test executable) has no parent directory")
            })?;
            let profile_dir = deps_dir.parent().ok_or_else(|| {
                format!("{deps_dir:?} (expected a Cargo `deps` directory) has no parent directory")
            })?;
            (
                profile_dir.join(format!("prikk{}", std::env::consts::EXE_SUFFIX)),
                "the `<profile>/deps/<test>` layout older Cargo uses (CARGO_BIN_EXE_prikk is not set)"
                    .to_string(),
            )
        }
    };
    if candidate.is_file() {
        return Ok(candidate);
    }
    let found = if candidate.is_dir() {
        "that path is a directory"
    } else if candidate.exists() {
        "that path exists but is not a regular file"
    } else {
        "nothing exists there"
    };
    Err(format!(
        "expected the prikk executable at {} (from {source}), but {found}; this test executable is {}. \
         Run the tests through `cargo test -p prikk`, or set CARGO_BIN_EXE_prikk to the built binary",
        candidate.display(),
        test_exe.display()
    ))
}

/// The `prikk` binary for this process's own profile, derived once per test-binary process
/// (`OnceLock`) rather than once per call.
pub fn prikk_bin_path() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(locate_prikk_binary)
}

/// A `Command` for the `prikk` binary, in `repo`'s directory, with key isolation already applied.
pub fn prikk(repo: &Path) -> Command {
    let mut cmd = Command::new(prikk_bin_path());
    cmd.current_dir(repo);
    isolate_key_environment_for(&mut cmd, Some(repo));
    // 0.59.0 P5b3b: a writer waits up to 5 s for a lock whose holder is running. A test that holds a lock to see a refusal expects the refusal at
    // once, as it was written to; the harness says so, and a test of the wait sets `PRIKK_LOCK_WAIT_SECONDS` itself, after this call.
    cmd.env("PRIKK_LOCK_WAIT_SECONDS", "0");
    cmd
}

/// 0.49.0 step 5, D12: the one shared check every instrument under `crates/prikk-cli/tests/` that
/// measures time, memory, or bytes read now goes through, instead of each reading the binary path
/// on its own with no check at all.
pub fn release_binary_path() -> &'static Path {
    if cfg!(debug_assertions) {
        panic!(
            "this measurement needs a release binary: run with `cargo test --release ...` (or \
             `--profile release`), not a plain `cargo test`, which would measure a debug build"
        );
    }
    prikk_bin_path()
}

/// Point every test invocation at an empty, per-process key directory, and strip any `PRIKK_*` the
/// developer's own shell is carrying.
///
/// **RFC 148 made this necessary and its absence was not theoretical.** Once prikk looks in
/// `$XDG_CONFIG_HOME/prikk` for a seed, a test that asserts "signing fails when no key is
/// configured" passes or fails depending on whether the person running it happens to have keys — and
/// a test that runs `prikk setup` writes into the real `~/.config/prikk`. Both happened here on the
/// first full run after the change: `prikk setup` created keys in my own home directory, and every
/// no-key-configured assertion then failed because the CLI correctly found them.
///
/// So the harness makes the ambient state explicit: **every variable `default_key_dir` consults on
/// any platform** — `XDG_CONFIG_HOME`, `HOME` and `APPDATA` — points at a scratch directory, and the
/// retired seed variables are removed rather than left to be refused. A test that *wants* key
/// material sets `PRIKK_*_SEED_FILE` itself, after this call, and overrides it.
///
/// "Every variable on any platform" is the rule, and it is not a stylistic one: the first version set
/// the two Unix variables and shipped, and Windows CI went red because `APPDATA` was still the
/// runner's own.
pub fn isolate_key_environment(cmd: &mut Command) {
    isolate_key_environment_for(cmd, None);
}

/// The same isolation, keyed to one repository.
///
/// **Per repository, not per process.** A single config home shared by a whole test binary looked
/// right and was not: `prikk setup` refuses to overwrite an existing seed, so the second `setup` in
/// one binary failed on the first one's keys. Keying the directory to the repository under test
/// gives each test its own, while repeated calls within one test — `setup`, then `commit`, then
/// `seal` — still share it, which is exactly the lifetime the real thing has.
pub fn isolate_key_environment_for(cmd: &mut Command, repo: Option<&Path>) {
    let home = isolated_config_home(repo);
    cmd.env("XDG_CONFIG_HOME", &home)
        .env("HOME", &home)
        // **`APPDATA` too, unconditionally.** `key_material::default_key_dir` reads `XDG_CONFIG_HOME`
        // / `HOME` on Unix and `APPDATA` on Windows, and the first version of this seam set only the
        // first two -- so on Windows every test's `setup` wrote into the *runner's own*
        // `%APPDATA%\prikk`, in parallel, and the second one collided with the first's seeds. `main`
        // went red on the "Windows mutation test suite" while every host gate and both cross-target
        // compiles were green, because compiling Windows code is not running it.
        //
        // Set on every platform rather than behind a `cfg`: it is inert where it is unread, and a
        // seam that neutralises a different set of variables per platform is a seam with a second
        // way to be incomplete. `isolated_key_dir` resolves to `<home>/prikk` either way.
        .env("APPDATA", &home)
        .env_remove("PRIKK_AUTHOR_SEED")
        .env_remove("PRIKK_MAINTAINER_SEED")
        .env_remove("PRIKK_AUTHOR_SEED_FILE")
        .env_remove("PRIKK_MAINTAINER_SEED_FILE")
        .env_remove("PRIKK_AUTHOR_KEY_ID")
        .env_remove("PRIKK_MAINTAINER_KEY_ID");
}

/// The key directory a test's isolated config home resolves to — `<config home>/prikk`, the same
/// path `key_material::default_key_dir` computes from `XDG_CONFIG_HOME`.
pub fn isolated_key_dir(repo: &Path) -> PathBuf {
    isolated_config_home(Some(repo)).join("prikk")
}

/// One empty config home per repository (or one per process for a command with no repository).
/// Empty on purpose: the default state a test should see is "no keys anywhere", and anything else
/// is set explicitly by the test that needs it.
///
/// **Deliberately left for the OS to reap, not scoped to one call.** This cache is keyed by `repo`
/// and shared for the rest of the *process*'s life (every `cargo test` worker thread the harness
/// assigns further tests to after this one, if it reuses the thread), not scoped to one call or even
/// reliably to one test -- there is no single point in this function where "the caller is done with
/// this directory" is knowable, since the value handed back is read again by every later call with
/// the same key, inside or outside the test that created it. A value dropped at the end of this
/// function's own call would delete the directory the very first time it is created, before the
/// cache (or the real caller) ever uses it. Reaping these at thread-exit via a `thread_local` was
/// considered and rejected: `cargo test`'s harness catches a panicking test's unwind itself (to keep
/// running the rest of the suite), so by the time a thread-local's own `Drop` runs at thread exit,
/// the unwind that panic caused has long since finished and `std::thread::panicking()` would already
/// read `false` -- exactly the "keep on panic" signal a per-test reap would need, silently lost. A
/// correct per-test reap here needs the test itself to hold the owning value for its own duration,
/// which `isolate_key_environment_for`'s call shape does not give it. **0.54.0 Part G1b:** the folder
/// leak this and [`seed_file`] cause is handled one level up instead -- `scripts/gates.py` now makes
/// a fresh `TMPDIR` per gate run and removes it after a passing run (kept, with its path printed, on
/// a failure). A `cargo test` invoked directly, outside `gates.py`, still relies on the OS's own
/// reaping of `TMPDIR`, same as always (`rfcs/EXECUTION-ORDER.md` §6 rule 9).
fn isolated_config_home(repo: Option<&Path>) -> PathBuf {
    use std::collections::HashMap;
    use std::sync::Mutex;

    static HOMES: OnceLock<Mutex<HashMap<PathBuf, PathBuf>>> = OnceLock::new();
    let key = repo.map_or_else(|| PathBuf::from("<no repository>"), Path::to_path_buf);
    let homes = HOMES.get_or_init(|| Mutex::new(HashMap::new()));
    let mut homes = homes.lock().expect("config-home cache");
    if let Some(home) = homes.get(&key) {
        return home.clone();
    }
    let mut dir = std::env::temp_dir();
    dir.push(format!("prikk-test-config-home-{}", unique_suffix()));
    std::fs::create_dir_all(&dir).expect("create isolated config home");
    homes.insert(key, dir.clone());
    dir
}

/// Assert that `output` (`what` names the command, for the panic message) exited successfully.
pub fn ok(output: &Output, what: &str) {
    assert!(
        output.status.success(),
        "{what} failed (status {:?})\nstdout: {}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

/// DC-84: a temp-directory-naming suffix that is genuinely collision-free across threads of one test
/// binary, not just across separate processes. Every prikk-cli integration test file that built its
/// own `unique_repo`/`unique_root`/`unique_dir` from `process::id()` plus a nanosecond timestamp
/// shared the same latent defect DC-83 found and measured: `process::id()` is constant for every
/// thread of one process, so it cannot distinguish two racing threads of the *same* binary, and a
/// bare-barrier stress test showed real nanosecond collisions under thread contention (214 in
/// 128,000 samples — a rate, not a hypothetical). The `fetch_add` sequence number below is the only
/// part that actually guarantees uniqueness, regardless of clock resolution or thread scheduling —
/// confirmed by the same stress test at zero collisions once added (see the crate's
/// `helper_uniqueness` test module). Process id and the timestamp are kept: the id still separates
/// this binary's temp directories from an unrelated process using the same scheme, and the timestamp
/// keeps directory names human-orderable.
pub fn unique_suffix() -> String {
    static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let sequence = SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{}-{nanos}-{sequence}", std::process::id())
}

/// A fresh scratch directory under `TMPDIR`, one per call, named after `tag` plus
/// [`unique_suffix`]. Returns a plain [`PathBuf`]; nothing here tracks when a test is done with it.
/// **0.54.0 Part G1b:** the folder leak this (and the ~1,270 similarly-shaped creators across both
/// test crates) causes is handled one level up, not per call site -- `scripts/gates.py` makes a
/// fresh `TMPDIR` per gate run and removes it after a passing run (kept, with its path printed, on a
/// failure). A plain `cargo test` invoked directly, outside `gates.py`, still relies on the OS's own
/// reaping of `TMPDIR` (`rfcs/EXECUTION-ORDER.md` §6 rule 9).
pub fn unique_repo(tag: &str) -> PathBuf {
    let mut dir = std::env::temp_dir();
    dir.push(format!("prikk-cli-dc67-{tag}-{}", unique_suffix()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// **Runs, as named, every command a sentence gives for making a new repository** (0.70.0 Part 5 fix): each backticked `prikk init ...` and `prikk setup ...`.
///
/// A sentence that says *in a new, empty directory you have created, `prikk init`* is run as it says: the directory is created first, and `prikk init` runs in it with
/// no path. Any other form is run **with its `<new-dir>` placeholder replaced by a path that does not exist yet**: `prikk setup <new-dir>` creates it and succeeds,
/// `prikk init <new-dir>` is refused (`init` does not create the directory) and this panics, naming the sentence. That is the reader's own experience: every earlier
/// walk and test made the directory first, and so never met the refusal. Returns the commands it ran; a sentence naming none panics too.
pub fn run_new_repository_commands_as_named(said: &str, tag: &str) -> Vec<String> {
    let mut ran = Vec::new();
    for (index, span) in said.split('`').enumerate() {
        if index % 2 == 0 || !(span.starts_with("prikk init") || span.starts_with("prikk setup")) {
            continue;
        }
        let parent = unique_repo(&format!("{tag}-{index}"));
        let words: Vec<&str> = span.split_whitespace().skip(1).collect();
        let output = if words == ["init"] {
            // The sentence says the directory exists: make it, and run `prikk init` in it.
            let created = parent.join("created");
            std::fs::create_dir_all(&created).unwrap();
            prikk(&created).arg("init").output().unwrap()
        } else {
            let path = parent.join("not-there-yet");
            let argv: Vec<String> = words
                .iter()
                .map(|word| {
                    if *word == "<new-dir>" {
                        path.to_string_lossy().into_owned()
                    } else {
                        (*word).to_string()
                    }
                })
                .collect();
            prikk(&parent).args(&argv).output().unwrap()
        };
        assert!(
            output.status.success(),
            "`{span}`, run as the sentence names it, failed: {}{}\nthe sentence: {said}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        ran.push(span.to_string());
        let _ = std::fs::remove_dir_all(&parent);
    }
    assert!(
        !ran.is_empty(),
        "the sentence names no command that makes a new repository: {said}"
    );
    ran
}

/// The fixed, test-only author key id every DC-67-style test commits under.
pub const AUTHOR_KEY_ID: &str = "dc67-test-author";
/// The fixed, test-only author seed, hex-encoded, for [`AUTHOR_KEY_ID`].
pub const AUTHOR_SEED_HEX: &str =
    "3300445566778899001122334455667788990011223344556677889900112233";
/// The fixed, test-only maintainer key id every DC-67-style test seals under.
pub const MAINTAINER_KEY_ID: &str = "dc67-test-maintainer";
/// The fixed, test-only maintainer seed, raw bytes, for [`MAINTAINER_KEY_ID`].
pub const MAINTAINER_SEED: [u8; 32] = [
    0x71, 0x71, 0x82, 0x82, 0x93, 0x93, 0xa4, 0xa4, 0xb5, 0xb5, 0xc6, 0xc6, 0xd7, 0xd7, 0xe8, 0xe8,
    0xf9, 0xf9, 0x0a, 0x0a, 0x1b, 0x1b, 0x2c, 0x2c, 0x3d, 0x3d, 0x4e, 0x4e, 0x5f, 0x5f, 0x60, 0x60,
];

/// Lower-case hex encoding of `bytes`.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The fixed maintainer's public key, hex-encoded, for `trust maintainer add --public-key`.
pub fn maintainer_public_key_hex() -> String {
    use prikk_store::MaintainerSigner;
    let signer =
        prikk_store::Ed25519MaintainerSigner::from_seed(MAINTAINER_KEY_ID, &MAINTAINER_SEED)
            .expect("fixed maintainer seed derives a valid signer");
    hex(&signer.public_key_bytes())
}

/// RFC 148: a seed reaches prikk through a **file**, never the environment. This writes `seed_hex`
/// to a mode-`0600` file and returns its path, for `PRIKK_<ROLE>_SEED_FILE`.
///
/// **One helper, not 118 edits.** Every test that signs used to set `PRIKK_*_SEED` with a hex
/// string; each of those became `.env("PRIKK_*_SEED_FILE", support::seed_file(<same hex>))`, so the
/// fixture keys are unchanged and only the channel moved. Writing the file here rather than in each
/// test is what keeps the mode rule in one place too — a test that wrote `0644` by hand would now be
/// refused by the reader, and every such test would have had to learn why.
///
/// Memoised per hex value: a binary that signs a hundred times writes one file per distinct key, not
/// one per call. **Left without a cleanup guard, for the same reason `isolated_config_home`'s own
/// doc comment gives in full: this cache is shared for the rest of the process's life, keyed by
/// `seed_hex`, and no call site here is "the last one that needs it."** The files live in the
/// process's temp directory and are left for the OS to reap.
pub fn seed_file(seed_hex: &str) -> PathBuf {
    use std::collections::HashMap;
    use std::sync::Mutex;

    static FILES: OnceLock<Mutex<HashMap<String, PathBuf>>> = OnceLock::new();
    let files = FILES.get_or_init(|| Mutex::new(HashMap::new()));
    let mut files = files.lock().expect("seed-file cache");
    if let Some(path) = files.get(seed_hex) {
        return path.clone();
    }

    let mut dir = std::env::temp_dir();
    dir.push(format!("prikk-test-seeds-{}", unique_suffix()));
    std::fs::create_dir_all(&dir).expect("create seed directory");
    let path = dir.join("seed");
    write_private_file(&path, seed_hex);
    files.insert(seed_hex.to_string(), path.clone());
    path
}

#[cfg(unix)]
fn write_private_file(path: &Path, contents: &str) {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .expect("create seed file");
    file.write_all(contents.as_bytes())
        .expect("write seed file");
}

#[cfg(not(unix))]
fn write_private_file(path: &Path, contents: &str) {
    std::fs::write(path, contents).expect("write seed file");
}

/// A key made by **the new-key route** (0.68.0 Series 1f): where its seed is, and the id and public key the command printed.
#[derive(Debug, Clone)]
pub struct NewKey {
    /// The seed file.
    pub seed: PathBuf,
    /// The key id (`ed25519-` and 16 hex characters).
    pub id: String,
    /// The public key, 64 hex characters.
    pub public: String,
}

fn printed(said: &str, label: &str) -> String {
    said.lines()
        .find_map(|line| line.strip_prefix(label))
        .unwrap_or_else(|| panic!("no `{label}` in {said}"))
        .split_whitespace()
        .next()
        .unwrap_or_else(|| panic!("nothing after `{label}` in {said}"))
        .to_string()
}

/// **Make a new key as a message tells a person to, on this platform.** `run` runs `prikk <args>` (in whatever installation the test is in). Unix: `key generate --out
/// <seed> [--role <role>]`. Windows: `key generate` (the one route there: `--out` refuses), then the seed and the key id read from what it printed and written by hand,
/// as `key generate`'s own next steps say, at `seed` and `key_id_file`. **Every walk of a message that names the route goes through this**, so none is `#[cfg(unix)]`.
pub fn new_key_by_route(
    run: &dyn Fn(&[&str]) -> Output,
    seed: &Path,
    key_id_file: &Path,
    role: Option<&str>,
) -> NewKey {
    if cfg!(windows) {
        new_key_by_hand(run, seed, key_id_file)
    } else {
        new_key_by_out(run, seed, role)
    }
}

/// The Unix route: `key generate --out <seed> [--role <role>]`; the command writes the seed and its key-id file.
pub fn new_key_by_out(run: &dyn Fn(&[&str]) -> Output, seed: &Path, role: Option<&str>) -> NewKey {
    let seed_text = seed.to_str().expect("a UTF-8 seed path");
    let mut args = vec!["key", "generate", "--out", seed_text];
    if let Some(role) = role {
        args.extend(["--role", role]);
    }
    let made = run(&args);
    ok(&made, "key generate --out");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&made.stdout),
        String::from_utf8_lossy(&made.stderr)
    );
    NewKey {
        id: printed(&said, "key id: "),
        public: printed(&said, "public key: "),
        seed: seed.to_path_buf(),
    }
}

/// The Windows route, run on any platform: `key generate` (no `--out`) prints the seed, the key id and the public key; the seed (64 hex characters and a newline) and the
/// key id (and a newline) are written by hand, as its next steps say, at `seed` and `key_id_file` (the directory made if it is not there).
pub fn new_key_by_hand(run: &dyn Fn(&[&str]) -> Output, seed: &Path, key_id_file: &Path) -> NewKey {
    let made = run(&["key", "generate"]);
    ok(&made, "key generate");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&made.stdout),
        String::from_utf8_lossy(&made.stderr)
    );
    // On Windows `key generate` does not recommend `--out` (it refuses there); on Unix it does, and the by-hand route is typed all the same.
    assert!(
        !cfg!(windows) || !said.contains("--out"),
        "on Windows `key generate` does not recommend `--out`: {said}"
    );
    let key = NewKey {
        id: printed(&said, "key id: "),
        public: printed(&said, "public key: "),
        seed: seed.to_path_buf(),
    };
    for file in [seed, key_id_file] {
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).expect("create the key file's directory");
        }
    }
    write_private_file(seed, &format!("{}\n", printed(&said, "seed: ")));
    write_private_file(key_id_file, &format!("{}\n", key.id));
    key
}

/// Run `prikk init` in `repo`, asserting it succeeds.
pub fn init(repo: &Path) {
    ok(&prikk(repo).arg("init").output().unwrap(), "init");
}

/// `prikk init` in `repo`, then the marker set to format `number` (6, 7, 8 or 9) **before anything is adopted**: the repository an older prikk made. Setting the marker
/// *after* `trust maintainer add` is not that repository since 0.61.0: in format 9 an adoption is a chain record, which a format-6, 7 or 8 reader never reads, so
/// the blocks it signed would verify as signed by an unadopted key. A test of an older format builds it older from the start.
pub fn init_at_format(repo: &Path, number: u8) {
    // Started from `init --repository-format 9`, which is what 0.62.0's `init` made byte for byte (and, since 0.70.0, the archive import's empty journal): since format 10 a plain `init` also writes the anchor, which an older
    // repository does not have, and a one-byte overwrite of the marker no longer reaches 6, 7, 8 or 9 from 10.
    ok(
        &prikk(repo)
            .args(["init", "--repository-format", "9"])
            .output()
            .unwrap(),
        "init --repository-format 9",
    );
    std::fs::write(repo.join(".prikk").join("FORMAT"), [b'0' + number, b'\n'])
        .expect("write the format marker");
}

/// Commit on `ref_name` (repository-relative, e.g. `"heads/main"`).
pub fn commit(repo: &Path, ref_name: &str, message: &str) -> Output {
    prikk(repo)
        .env("PRIKK_AUTHOR_KEY_ID", AUTHOR_KEY_ID)
        .env("PRIKK_AUTHOR_SEED_FILE", seed_file(AUTHOR_SEED_HEX))
        .args(["commit", "--ref", ref_name, "-m", message])
        .output()
        .unwrap()
}

/// Trust the fixed maintainer key (idempotent-enough for repeated calls within one test — only
/// `seal` itself must succeed).
pub fn trust_maintainer(repo: &Path) {
    let _ = prikk(repo)
        .args([
            "trust",
            "maintainer",
            "add",
            "--key-id",
            MAINTAINER_KEY_ID,
            "--public-key",
            &maintainer_public_key_hex(),
        ])
        .output()
        .unwrap();
}

/// Seal `ref_name`, trusting the fixed maintainer key first.
pub fn seal(repo: &Path, ref_name: &str) -> Output {
    trust_maintainer(repo);
    prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            seed_file(&hex(&MAINTAINER_SEED)),
        )
        .args(["seal", "--allow-no-audit", "--ref", ref_name])
        .output()
        .unwrap()
}

/// One generation: write `path` with `content`, commit, seal — the mutate/commit/seal cycle §3
/// defines a "generation" as. Asserts both steps succeed.
pub fn generation(repo: &Path, ref_name: &str, path: &str, content: &[u8], message: &str) {
    std::fs::write(repo.join(path), content).unwrap();
    ok(
        &commit(repo, ref_name, message),
        &format!("commit: {message}"),
    );
    ok(&seal(repo, ref_name), &format!("seal: {message}"));
}

/// Create branch `name` from `from`, trusting the fixed maintainer key first.
pub fn branch_create(repo: &Path, name: &str, from: &str) -> Output {
    trust_maintainer(repo);
    prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            seed_file(&hex(&MAINTAINER_SEED)),
        )
        .args(["branch", "create", name, "--from", from])
        .output()
        .unwrap()
}

/// Close branch `name`, trusting the fixed maintainer key first.
pub fn branch_close(repo: &Path, name: &str) -> Output {
    trust_maintainer(repo);
    prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            seed_file(&hex(&MAINTAINER_SEED)),
        )
        .args(["branch", "close", name])
        .output()
        .unwrap()
}

/// Create tag `name` at `target`, trusting the fixed maintainer key first.
pub fn tag_create(repo: &Path, name: &str, target: &str) -> Output {
    trust_maintainer(repo);
    prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            seed_file(&hex(&MAINTAINER_SEED)),
        )
        .args(["tag", "create", name, "--target", target])
        .output()
        .unwrap()
}

/// Run `prikk verify` in `repo`.
pub fn verify(repo: &Path) -> Output {
    prikk(repo).arg("verify").output().unwrap()
}

/// Every file under `.prikk`, except lock files, which a refused command creates and removes
/// itself in the course of refusing -- shared by every "a refusal writes nothing" control (DC-44's
/// own 0.44.0-sense definition: byte-for-byte, not just "the object count is unchanged").
pub fn store_bytes(repo: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut files = std::collections::BTreeMap::new();
    let mut stack = vec![repo.join(".prikk")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.contains("lock"))
            {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else {
                files.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    files
}

/// [`store_bytes`] without the derived caches (`.prikk/cache/`), told by the path's **components** and not by its text: a Windows path has backslashes, and a filter on `"/cache/"`
/// counted the cache as a write there (0.70.0 Series 4d-fix §3). Nothing else is left out, the archive import's journal included: it is the same empty file before and after.
pub fn store_bytes_but_the_caches(repo: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let base = repo.join(".prikk");
    store_bytes(repo)
        .into_iter()
        .filter(|(path, _)| {
            path.strip_prefix(&base).map_or(true, |relative| {
                relative
                    .components()
                    .next()
                    .is_none_or(|first| first.as_os_str() != "cache")
            })
        })
        .collect()
}

/// Append an attributable torn tail to the shared ref-log container, by duplicating (truncated) the
/// header of whichever real record currently sits last in the file.
///
/// RFC 102 Stage 4: under the old per-ref-file model, appending *any* trailing garbage to a ref's own
/// log file simulated "this ref's own torn write" -- the file's identity alone did the attribution.
/// The shared container instead attributes a torn tail to a ref via the frame header's own
/// `ref_name_key` field (`refs/container.rs`'s `trailing_tail_ref_name_key`), which requires at least
/// a full header's worth of intact bytes (magic(8) + version(2) + ref_name_key(32) + body_len(8) +
/// checksum(32) = 82) to even attempt reading. Bare garbage shorter than that is simply unattributable
/// to any ref -- not a torn write for the ref under test, a torn write for nobody. This duplicates the
/// last real frame's own header (plus a few body bytes, to stay a torn *record* rather than a torn
/// *header*) so the appended bytes carry a genuine, correctly-attributed `ref_name_key` -- whichever
/// ref actually owns the container's current last record, which every caller here has arranged to be
/// the ref under test by publishing to it most recently.
pub fn append_torn_ref_log_tail(container_path: &Path) {
    const MAGIC: &[u8; 8] = b"PREFCON1";
    const HEADER_LEN: usize = 8 + 2 + 32 + 8 + 32;
    let bytes = std::fs::read(container_path).unwrap();
    let start = bytes
        .windows(MAGIC.len())
        .rposition(|window| window == MAGIC)
        .expect("ref log container has at least one real record to duplicate");
    let end = (start + HEADER_LEN + 8).min(bytes.len());
    assert!(
        end < bytes.len(),
        "duplicated span must land inside the real record's body, not consume it entirely, \
         or the result would be a complete record rather than a torn one"
    );
    let torn = bytes[start..end].to_vec();
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(container_path)
        .unwrap();
    use std::io::Write as _;
    file.write_all(&torn).unwrap();
}

/// RFC 142 show-degradation handoff v2, control 1's fixture: corrupt a real repository's blob
/// container so that a specific, already-referenced blob decodes to *different, still internally
/// valid* content -- reaching `object_store.rs`'s own id-recomputation check (`read_object_at_entry`,
/// the content-hash verification a content-addressed store's read path performs) rather than the
/// container's own earlier frame-checksum check one layer up. A bare bit-flip inside a frame's body
/// would fail that earlier checksum instead (a different, less specific error) and never reach the
/// check this fixture exists to exercise.
///
/// Requires the blob container to hold at least two frames of identical total length (magic(8) +
/// version(2) + body_len(8) + checksum(32) header, then body -- `container.rs`'s own frame shape).
/// Swapping two equal-length, individually well-formed frames in place leaves every other frame's
/// offset unchanged and each swapped frame internally self-consistent (its own checksum still
/// matches its own bytes, since the swap moves intact frames rather than editing them) -- but now
/// the object id the repository's index claims for one offset decodes to *the other* frame's
/// content, exactly the disagreement `object_store.rs:130-135` exists to catch. Callers arrange two
/// equal-length, distinct-content blobs (e.g. two files of the same byte length) before sealing.
pub fn swap_two_equal_length_blob_frames(repo: &Path) {
    const MAGIC: &[u8; 8] = b"PCONBLB1";
    const HEADER_LEN: usize = 8 + 2 + 8 + 32;
    let container_path = repo.join(".prikk/containers/blob/a.container");
    let mut bytes = std::fs::read(&container_path).unwrap();

    let mut frames = Vec::new();
    let mut offset = 0usize;
    while offset + HEADER_LEN <= bytes.len() {
        assert_eq!(
            &bytes[offset..offset + 8],
            MAGIC,
            "unexpected frame magic at byte offset {offset} in {container_path:?}"
        );
        let body_len =
            u64::from_be_bytes(bytes[offset + 10..offset + 18].try_into().unwrap()) as usize;
        let frame_len = HEADER_LEN + body_len;
        frames.push((offset, frame_len));
        offset += frame_len;
    }
    assert_eq!(
        offset,
        bytes.len(),
        "blob container has a trailing partial frame -- fixture must seal cleanly first"
    );

    let mut offsets_by_len: std::collections::HashMap<usize, Vec<usize>> =
        std::collections::HashMap::new();
    for &(frame_offset, frame_len) in &frames {
        offsets_by_len
            .entry(frame_len)
            .or_default()
            .push(frame_offset);
    }
    let (frame_a, frame_b) = offsets_by_len
        .into_values()
        .find_map(|offsets| match offsets.as_slice() {
            [a, b, ..] => Some((*a, *b)),
            _ => None,
        })
        .expect(
            "two blob frames of identical total length to swap -- caller must write two blobs of \
             equal byte length before sealing",
        );
    let frame_len = frames.iter().find(|&&(o, _)| o == frame_a).unwrap().1;

    let a_bytes = bytes[frame_a..frame_a + frame_len].to_vec();
    let b_bytes = bytes[frame_b..frame_b + frame_len].to_vec();
    bytes[frame_a..frame_a + frame_len].copy_from_slice(&b_bytes);
    bytes[frame_b..frame_b + frame_len].copy_from_slice(&a_bytes);

    std::fs::write(&container_path, &bytes).unwrap();
}

/// Recursively copy every file and subdirectory of `src` into `dst`.
pub fn copy_dir_recursive(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let file_type = entry.file_type().unwrap();
        let dst_path = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&entry.path(), &dst_path);
        } else {
            std::fs::copy(entry.path(), &dst_path).unwrap();
        }
    }
}

/// DC-67 criterion 2, the load-bearing technique: copy `repo`'s `.prikk` into a fresh directory,
/// `checkout --patch-materialize` it there, and return the rebuilt worktree's root. `verify` passing
/// proves history is *structurally* valid; reading files back from the returned root and asserting
/// their bytes is what proves it is *semantically* correct.
///
/// `checkout --patch-materialize` takes the **repository** path (the directory containing `.prikk`),
/// not an output directory — passing the wrong one is silently plausible and was gotten wrong twice
/// during DC-66 verification.
pub fn rebuild_from_sealed_history(repo: &Path, tag: &str) -> PathBuf {
    let materialize_root = unique_repo(&format!("{tag}-materialize"));
    std::fs::create_dir_all(materialize_root.join(".prikk")).unwrap();
    copy_dir_recursive(&repo.join(".prikk"), &materialize_root.join(".prikk"));
    let out = prikk(&materialize_root)
        .arg("checkout")
        .arg("--patch-materialize")
        .output()
        .unwrap();
    ok(&out, "checkout --patch-materialize");
    materialize_root
}

/// A path's identity for comparison, never its spelling (RFC 132 refusal sweep, Addendum 4). The product
/// prints the form it resolved: on macOS a temp directory's `/var/…` is printed as `/private/var/…`; on
/// Windows the unresolved `C:\Users\RUNNER~1\…` is printed, while `canonicalize` gives `\\?\C:\Users\…`.
/// So both sides go through `canonicalize`. A path that does not exist is its parent's identity joined with
/// its last component.
pub fn path_identity(path: &Path) -> PathBuf {
    if let Ok(resolved) = std::fs::canonicalize(path) {
        return resolved;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => {
            path_identity(parent).join(name)
        }
        _ => path.to_path_buf(),
    }
}

/// Assert that a path the product printed names the same file-system entry as `expected`.
pub fn assert_same_path(printed: &str, expected: &Path) {
    assert_eq!(
        path_identity(Path::new(printed)),
        path_identity(expected),
        "printed path {printed:?} is not {expected:?}"
    );
}

/// Split `text` at the one line containing `prefix`: the rest of that line is a printed path. Returns the
/// text with that path replaced by `<PATH>`, for a byte-for-byte comparison of everything else, and the
/// path itself, for [`assert_same_path`]. Never compare an absolute path as text.
pub fn split_line_path(text: &str, prefix: &str) -> (String, String) {
    let mut path = None;
    let mut rest = String::new();
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let ending = &line[body.len()..];
        match body.find(prefix) {
            Some(at) if path.is_none() => {
                let cut = at + prefix.len();
                path = Some(body[cut..].to_string());
                rest.push_str(&body[..cut]);
                rest.push_str("<PATH>");
                rest.push_str(ending);
            }
            _ => rest.push_str(line),
        }
    }
    (
        rest,
        path.unwrap_or_else(|| panic!("no line containing {prefix:?} in {text:?}")),
    )
}

/// Apply the unified hunks `prikk diff` renders to `left`, and return the result -- **the "renderer cannot
/// lie" applier** (RFC 153 §6.1). It is deliberately a second, independent implementation of what `patch(1)`
/// does, in plain `std`, so it runs on every platform whether or not a `patch` binary exists, and shares no
/// code with the renderer it checks.
///
/// It is strict: a context or deleted line that is not really there at that place is an error, not a
/// shrug. A hunk header's left range says where the hunk starts (an empty range names the line *before* it,
/// as `diff -u` writes it), and `\ No newline at end of file` says the line just above it has no terminator.
pub fn apply_unified_hunks(left: &str, hunks: &[String]) -> Result<String, String> {
    let left_lines: Vec<&str> = left.split_inclusive('\n').collect();
    let mut out = String::new();
    let mut taken = 0usize;
    for hunk in hunks {
        let mut lines: Vec<&str> = hunk.split('\n').collect();
        if lines.pop() != Some("") {
            return Err(format!("a hunk must end with a newline: {hunk:?}"));
        }
        let header = lines.first().ok_or("an empty hunk")?;
        let ranges = header
            .strip_prefix("@@ -")
            .and_then(|rest| rest.strip_suffix(" @@"))
            .ok_or_else(|| format!("not a hunk header: {header:?}"))?;
        let (left_range, right_range) = ranges
            .split_once(" +")
            .ok_or_else(|| format!("no right range in {header:?}"))?;
        let parse_range = |range: &str| -> Result<(usize, usize), String> {
            match range.split_once(',') {
                Some((start, count)) => Ok((
                    start.parse::<usize>().map_err(|e| e.to_string())?,
                    count.parse::<usize>().map_err(|e| e.to_string())?,
                )),
                None => Ok((range.parse::<usize>().map_err(|e| e.to_string())?, 1)),
            }
        };
        let (start, count) = parse_range(left_range)?;
        let (right_start, right_count) = parse_range(right_range)?;
        let before = if count == 0 { start } else { start - 1 };
        while taken < before {
            out.push_str(left_lines.get(taken).ok_or("a hunk starts past the end")?);
            taken += 1;
        }
        // The header is a claim about the body and about where this hunk lands in the right side; `patch`
        // checks both, so this applier does too -- a header that is off by one is a lie, not a cosmetic slip.
        let written_before = out.split_inclusive('\n').count();
        let expected_right_start = if right_count == 0 {
            written_before
        } else {
            written_before + 1
        };
        if right_start != expected_right_start {
            return Err(format!(
                "{header:?}: the right side of this hunk starts at line {expected_right_start}, not {right_start}"
            ));
        }
        let (mut seen_left, mut seen_right) = (0usize, 0usize);
        let body = &lines[1..];
        for (index, line) in body.iter().enumerate() {
            if line.starts_with('\\') {
                continue;
            }
            let unterminated = body
                .get(index + 1)
                .is_some_and(|next| next.starts_with("\\ No newline"));
            let marker = line.chars().next().ok_or("a blank hunk line")?;
            let text = &line[marker.len_utf8()..];
            let content = if unterminated {
                text.to_string()
            } else {
                format!("{text}\n")
            };
            match marker {
                ' ' | '-' => {
                    seen_left += 1;
                    seen_right += usize::from(marker == ' ');
                    let have = left_lines.get(taken).ok_or("a hunk reads past the end")?;
                    if *have != content {
                        return Err(format!(
                            "left line {} is {have:?}, but the hunk says {content:?}",
                            taken + 1
                        ));
                    }
                    taken += 1;
                    if marker == ' ' {
                        out.push_str(&content);
                    }
                }
                '+' => {
                    seen_right += 1;
                    out.push_str(&content);
                }
                other => return Err(format!("an unknown hunk marker {other:?}")),
            }
        }
        if (seen_left, seen_right) != (count, right_count) {
            return Err(format!(
                "{header:?} counts {count} left and {right_count} right lines, but the body has \
                 {seen_left} and {seen_right}"
            ));
        }
    }
    while let Some(line) = left_lines.get(taken) {
        out.push_str(line);
        taken += 1;
    }
    Ok(out)
}
