//! `prikk setup` — one command over a first-class sequence (RFC 135 §3/§9.8.2).
//!
//! `key generate`, `trust maintainer add`, and `init` stay first-class and documented — that is
//! the sequence a reader follows to *understand* what this command does. `setup` composes them
//! for someone who wants a working repository now, without weakening any of the five binding
//! properties the individual commands already establish:
//!
//! 1. One command reaches a working repository.
//! 2. prikk invents no location for a secret -- the user names every output path.
//! 3. No secret reaches scrollback when the user provides an output path for it.
//! 4. The trust decision is shown -- registering a maintainer key is a trust act, and this
//!    composition may remove the *typing*, never the *seeing*.
//! 5. Seeds never on argv. Paths are fine.

use std::path::{Path, PathBuf};

use prikk_store::{
    ActiveLock, DEFAULT_ACTIVE_NAME, RepositoryLayout, add_trusted_maintainer_at_setup,
    load_maintainer_trust_policy_or_empty,
};

use crate::arg_scan::{SetOnce, flag_value, unknown_argument};
use crate::commands::CliError;
use crate::key::write_seed_to_path;
use crate::stdout::println;
use prikk_crypto::Ed25519KeyPair;

/// One generated seed's disposition. RFC 148 removed the third case that used to exist — printing
/// the hex — because there is no longer an environment variable to paste it into. A seed is written
/// to a file, always; the only question is which file.
enum SeedOutput {
    /// The default key directory's own file. Nothing to export: every new shell finds it.
    DefaultDirectory(PathBuf),
    /// A path the user named with `--author-seed-out`/`--maintainer-seed-out`. The corresponding
    /// `PRIKK_*_SEED_FILE` line is printed, because prikk will not look here on its own.
    UserNamed(PathBuf),
}

impl SeedOutput {
    fn path(&self) -> &Path {
        match self {
            SeedOutput::DefaultDirectory(path) | SeedOutput::UserNamed(path) => path,
        }
    }
}

pub fn run_setup(args: Vec<String>) -> std::result::Result<(), CliError> {
    let mut path = None;
    let mut author_seed_out = None;
    let mut maintainer_seed_out = None;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--author-seed-out" => {
                let value = flag_value(&mut iter, "setup --author-seed-out")?;
                author_seed_out.set_once("--author-seed-out", PathBuf::from(value))?;
            }
            "--maintainer-seed-out" => {
                let value = flag_value(&mut iter, "setup --maintainer-seed-out")?;
                maintainer_seed_out.set_once("--maintainer-seed-out", PathBuf::from(value))?;
            }
            other if other.starts_with('-') => return Err(unknown_argument("setup", other)),
            _ => {
                if path.is_some() {
                    return Err(CliError::Usage(
                        "setup accepts at most one repository path".to_string(),
                    ));
                }
                path = Some(arg);
            }
        }
    }
    let root = match path {
        Some(path) => PathBuf::from(path),
        None => crate::args::current_dir()?,
    };

    // RFC 135 §(c) -- "a flow, not storage" -- never said what a *re-run* does, and the answer was
    // the worst available one: `RepositoryLayout::init` is idempotent, so it succeeded, "initialized
    // Prikk repository at ..." printed, two fresh keys were minted, any `--*-seed-out` file was
    // written, and only then did the trust step collide with the key already adopted here. A command
    // that prints "initialized" and then fails has started something it should not have. Worse, the
    // seeds it left on disk belong to keys **no repository adopted** -- a user has every reason to
    // think those are their keys.
    //
    // So the check is *before* `create_dir_all`, ahead of every write and every line of output: if
    // this directory already holds a repository, nothing at all runs. A caller-fixable state, and
    // the message names both ways out rather than only reporting the collision.
    // 0.59.0 K6: a `.prikk` that holds nothing yet but what `init` creates and the baseline `init` records (no key adopted, nothing committed or
    // sealed: what a killed `init`, or a `setup` killed before it adopted a key, leaves) is **finished**, not refused: `init` completes it, whole keys
    // are reused, missing ones are made, and the maintainer key is adopted. Anything else is a repository, and the sentence spells out the one command
    // that adopts the keys this directory already has.
    let existing = root.join(".prikk");
    let finishing = existing.exists()
        && RepositoryLayout::holds_nothing_yet(root.clone()).map_err(CliError::from)?;
    // 0.64.0 Series 2d I1: a `setup` killed while it wrote the worktree record leaves the lock it held. Taking it refuses with that
    // lock's own way out (`prikk unlock`), and the rerun after that finishes; a lock whose holder runs is waited for.
    if existing.exists()
        && !finishing
        && RepositoryLayout::holds_nothing_yet_but_an_active_lock(root.clone())
            .map_err(CliError::from)?
    {
        let layout = RepositoryLayout::open(root.clone()).map_err(CliError::from)?;
        drop(ActiveLock::acquire_for_write(&layout, DEFAULT_ACTIVE_NAME).map_err(CliError::from)?);
    }
    if existing.exists() && !finishing {
        return Err(CliError::Failure(
            prikk_error::PrikkError::Precondition(already_a_repository_sentence(&root)).to_string(),
        ));
    }

    // RFC 148 §2c: the **second** check, and it must also come before anything is created. With
    // keys already in the key directory, the previous version printed "initialized Prikk repository
    // at ..." and then failed on `refusing to overwrite an existing file: .../author.seed`, leaving
    // a repository with no maintainer adopted -- the same half-run shape the check above exists to
    // prevent, reintroduced one release later by a failure mode that check could not see.
    //
    // Deciding here, before `create_dir_all`, is what makes the refusal arm honest: a missing
    // counterpart seed stops the command with nothing written and nothing printed.
    let existing_keys = classify_existing_keys(&author_seed_out, &maintainer_seed_out, finishing)?;
    // A seed this run creates, and the key-id file that will belong to it, must both be new -- checked
    // here, before anything is created, so a refusal leaves nothing behind.
    if !existing_keys.author_is_reused {
        require_new_role_paths(&author_seed_out, crate::key_material::Role::Author)?;
    }
    if !existing_keys.maintainer_is_reused {
        require_new_role_paths(&maintainer_seed_out, crate::key_material::Role::Maintainer)?;
    }

    // 0.61.0 Series 1 part 2: `PRIKK_MAINTAINER_KEY_ID` set to a fingerprint-shaped id that is not the key's own is refused here, before anything is created, by the
    // same function `trust maintainer add` uses. A reused key is compared with its own derived id; a key not yet made cannot own a specific fingerprint-shaped name.
    if let Ok(chosen) = std::env::var(crate::key_material::Role::Maintainer.key_id_var()) {
        let chosen = chosen.trim();
        let reused_public: Option<[u8; prikk_crypto::ED25519_KEY_LEN]> = existing_keys
            .maintainer_public_key_hex
            .as_deref()
            .and_then(|hex| {
                let mut out = [0_u8; prikk_crypto::ED25519_KEY_LEN];
                if hex.len() != out.len() * 2 {
                    return None;
                }
                for (slot, pair) in out.iter_mut().zip(hex.as_bytes().chunks_exact(2)) {
                    *slot = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
                }
                Some(out)
            });
        let known_key = existing_keys.maintainer_public_key_hex.is_some();
        if !chosen.is_empty() && (!known_key || reused_public.is_some()) {
            prikk_store::refuse_a_misleading_binding(chosen, reused_public.as_ref())
                .map_err(CliError::from)?;
        }
    }

    // Property 1: one command reaches a working repository, without the user running anything
    // else first -- `RepositoryLayout::init` itself does not create a missing leading directory
    // (the same is true of plain `prikk init`), so `setup` must, or naming a path that does not
    // yet exist would silently reintroduce a step this command exists to remove.
    std::fs::create_dir_all(&root)
        .map_err(|err| format!("failed to create {}: {err}", root.display()))?;

    if finishing {
        println!(
            "this repository holds nothing yet (no key adopted, nothing committed or sealed): setup finishes it ({})",
            existing.display()
        );
    }
    let layout = RepositoryLayout::init(root.clone()).map_err(CliError::from)?;
    // 0.56.0 step W2 (R1): see `run_init`'s identical call -- `setup` performs `init` as its own
    // first step (this function's own doc), so it needs the same genesis-record establishment, not a
    // second, independently-written one.
    prikk_store::record_initial_worktree_baseline(&layout).map_err(CliError::from)?;
    println!(
        "initialized Prikk repository at {}",
        root.join(".prikk").display()
    );

    // RFC 148: with no flags, both seeds land in the default key directory and nothing is printed.
    // The directory is created before either key is generated, so a failure to create it does not
    // leave one seed written and one lost.
    let key_dir = match (&author_seed_out, &maintainer_seed_out) {
        (Some(_), Some(_)) => None,
        _ => Some(crate::key_material::ensure_key_dir()?),
    };

    let author_output: SeedOutput;
    let author_key_id: String;
    match existing_keys.author_is_reused {
        // RFC 148 §2c: a second project reuses the keys you already have. Nothing is generated and
        // nothing is written -- `setup` here is `init` plus the trust act, which is the only step a
        // new repository actually needs when the keys already exist.
        true => {
            let status = crate::key_material::status(crate::key_material::Role::Author)?;
            note_legacy_key_id(&status);
            author_key_id = status.key_id;
            author_output = SeedOutput::DefaultDirectory(status.path);
        }
        false => {
            let seed = Ed25519KeyPair::generate_seed().map_err(CliError::from)?;
            let (output, key_id) = write_role_seed(
                &seed,
                author_seed_out,
                key_dir.as_deref(),
                crate::key_material::Role::Author,
            )?;
            author_output = output;
            author_key_id = key_id;
        }
    }

    let (maintainer_output, maintainer_public_key_hex, maintainer_key_id) =
        match &existing_keys.maintainer_public_key_hex {
            // Already derived, and already mode-checked, during classification above.
            Some(hex) => {
                let status = crate::key_material::status(crate::key_material::Role::Maintainer)?;
                note_legacy_key_id(&status);
                // 0.60.0 J-3d (RFC 172 §2 item 2): reusing a key says so, and does not refuse.
                println!(
                    "reusing the maintainer key {} from {}",
                    status.key_id,
                    status.path.parent().unwrap_or(&status.path).display()
                );
                (
                    SeedOutput::DefaultDirectory(status.path.clone()),
                    hex.clone(),
                    status.key_id,
                )
            }
            None => {
                let seed = Ed25519KeyPair::generate_seed().map_err(CliError::from)?;
                let public_key = Ed25519KeyPair::from_seed(&seed).public_key_bytes();
                let hex = prikk_hash::to_hex(&public_key);
                let (output, key_id) = write_role_seed(
                    &seed,
                    maintainer_seed_out,
                    key_dir.as_deref(),
                    crate::key_material::Role::Maintainer,
                )?;
                (output, hex, key_id)
            }
        };

    // Property 4: the trust decision is shown, not performed invisibly -- this is the one step in
    // the composed sequence that is a trust act, and `setup` must print it exactly as `trust
    // maintainer add` itself would, not fold it silently into "repository ready."
    let (adopted, _newly_added) =
        add_trusted_maintainer_at_setup(&layout, &maintainer_key_id, &maintainer_public_key_hex)
            .map_err(CliError::from)?;
    println!("trusted maintainer key: {}", adopted.key_id);
    // RFC 138 §4.2 carried-defects B: a derived count, not the `policy: required=1` literal that
    // used to print here -- see `main.rs`'s identical fix at the `trust maintainer add` site for
    // why.
    let policy = load_maintainer_trust_policy_or_empty(&layout).map_err(CliError::from)?;
    println!("adopted maintainer keys: {}", policy.keys.len());

    println!();
    match (&author_output, &maintainer_output) {
        (SeedOutput::DefaultDirectory(author), SeedOutput::DefaultDirectory(_)) => {
            // The whole point of RFC 148: no export block, because there is nothing to export.
            // "using" rather than "your keys are in" when nothing was minted -- a user who just ran
            // this in a second project should be able to tell, from one word, that no new key was
            // created and their existing one is now trusted here too.
            let dir = author.parent().unwrap_or(author);
            let verb = if existing_keys.any_reused() {
                "using your keys in"
            } else {
                "your keys are in"
            };
            println!("{verb} {}", dir.display());
            println!("every new shell finds them -- nothing to export");
        }
        _ => {
            println!("set these before committing:");
            print_seed_file_line(
                crate::key_material::Role::Author,
                &author_output,
                &author_key_id,
            );
            print_seed_file_line(
                crate::key_material::Role::Maintainer,
                &maintainer_output,
                &maintainer_key_id,
            );
        }
    }
    println!();
    println!("next steps:");
    println!("  prikk commit -m \"<message>\"");
    println!(
        "  prikk seal --allow-no-audit  # no audit trust policy is configured yet; see \
         `prikk seal --help`"
    );
    Ok(())
}

/// The refusal for a directory that already holds a repository (`prikk setup` over a repository that has history, an adopted key, or a queue). It
/// **spells out the one command that adopts the keys this directory already has**, from the key directory: a key id and a public key are not secret
/// (0.59.0 K6; it used to name `prikk trust maintainer add` with no arguments, which cannot be run from the sentence).
fn already_a_repository_sentence(root: &Path) -> String {
    let own = crate::key_material::status(crate::key_material::Role::Maintainer)
        .ok()
        .and_then(|status| {
            status
                .public_key_hex()
                .map(|public_key| (status.key_id.clone(), public_key))
        });
    let Some((key_id, public_key)) = own else {
        return format!(
            "{} already holds a repository, and your key directory holds no usable maintainer key; make one: {}, then run `prikk trust maintainer add --key-id <id> --public-key <hex>` with them, or pick a different directory for a new project",
            root.display(),
            prikk_store::new_key_makes(prikk_store::NewKeyRole::Maintainer)
        );
    };
    let adopt = format!("prikk trust maintainer add --key-id {key_id} --public-key {public_key}");
    // 0.69.0 Series 1b T3: the advice is of what this repository's trust record says of the key (one read), so the command it names is one that works. `add` is refused
    // for a key adopted under another id, for a retired key and for an id that is bound to another key; for a key adopted already it only says so.
    let standing = decode_public_key(&public_key).and_then(|bytes| {
        let layout = RepositoryLayout::open(root.to_path_buf()).ok()?;
        prikk_store::key_standing(&layout, &key_id, &bytes).ok()
    });
    let elsewhere = "or pick a different directory for a new project";
    let path = root.display();
    match standing {
        Some(prikk_store::KeyStanding::AdoptedAsItself) => format!(
            "{path} already holds a repository, and your maintainer key is already adopted here as {key_id}, so there is nothing to adopt; {elsewhere}"
        ),
        Some(prikk_store::KeyStanding::AdoptedAs(ids)) => {
            let first = ids.first().cloned().unwrap_or_default();
            format!(
                "{path} already holds a repository, and your maintainer key is already adopted here as {}: a public key is adopted under one key id only, so it signs as {first} (`PRIKK_MAINTAINER_KEY_ID={first}`, or remove the key-id file or variable that names {key_id}); {elsewhere}",
                ids.join(", ")
            )
        }
        Some(prikk_store::KeyStanding::Retired {
            key_id: retired,
            seq,
        }) => format!(
            "{path} already holds a repository, and your maintainer key was retired here as {retired} by transition {seq}: a retired key is not adopted again, under any id. To use this repository make a new maintainer key: {}, then run `prikk trust maintainer add --key-id <id> --public-key <hex>` with it; {elsewhere}",
            prikk_store::new_key_makes(prikk_store::NewKeyRole::Maintainer)
        ),
        Some(prikk_store::KeyStanding::RemovedAs(ids)) => {
            let first = ids.first().cloned().unwrap_or_default();
            format!(
                "{path} already holds a repository, and your maintainer key was adopted here as {} and removed: a public key is adopted under one key id only, so add it back under that id, `prikk trust maintainer add --key-id {first} --public-key {public_key}`, and sign as {first} (`PRIKK_MAINTAINER_KEY_ID={first}`); {elsewhere}",
                ids.join(", ")
            )
        }
        Some(prikk_store::KeyStanding::IdBoundToAnotherKey) => format!(
            "{path} already holds a repository, and the key id {key_id} is bound here to another key, which an id keeps for good: adopt yours under a different id, `prikk trust maintainer add --key-id <a different id> --public-key {public_key}`, and sign as it (`PRIKK_MAINTAINER_KEY_ID=<a different id>`); {elsewhere}"
        ),
        Some(prikk_store::KeyStanding::AddWorks) | None => format!(
            "{path} already holds a repository; to use your existing maintainer key here run `{adopt}`, {elsewhere}"
        ),
    }
}

/// A public key's 64-hex form as bytes; `None` for anything else.
fn decode_public_key(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.is_ascii() {
        return None;
    }
    let mut out = [0_u8; 32];
    for (index, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(hex.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

/// Which roles already have a seed in the key directory, and therefore reuse it (RFC 148 §2c).
struct ExistingKeys {
    author_is_reused: bool,
    maintainer_is_reused: bool,
    /// The reused maintainer key's public half, derived **during classification** — that is, before
    /// `init` — so that a seed failing the mode rule refuses with nothing created. Deriving it later
    /// would print "initialized Prikk repository at ..." and *then* refuse, which is the exact
    /// half-run this whole check exists to prevent.
    maintainer_public_key_hex: Option<String>,
}

impl ExistingKeys {
    fn any_reused(&self) -> bool {
        self.author_is_reused || self.maintainer_is_reused
    }
}

/// Decide, **before anything is created**, what each role does: reuse the key directory's seed, or
/// mint a new one.
///
/// A role given `--*-seed-out` always mints to that path, as it always has — the user named a
/// destination, so there is nothing to reuse and nothing to refuse.
///
/// A role left to the default follows the key directory: present means reuse, absent means mint.
/// **Exactly one of the two present is refused outright**, and that is the case worth explaining:
/// minting the missing one would silently pair a brand-new key with an existing one the user may
/// have adopted elsewhere, and reusing the present one alone would leave the other role unusable.
/// Neither is a guess `setup` should make, so it names the missing file and the one command that
/// creates it.
fn classify_existing_keys(
    author_seed_out: &Option<PathBuf>,
    maintainer_seed_out: &Option<PathBuf>,
    finishing: bool,
) -> std::result::Result<ExistingKeys, CliError> {
    let author_defaulted = author_seed_out.is_none();
    let maintainer_defaulted = maintainer_seed_out.is_none();
    if !author_defaulted && !maintainer_defaulted {
        return Ok(ExistingKeys {
            author_is_reused: false,
            maintainer_is_reused: false,
            maintainer_public_key_hex: None,
        });
    }

    let author_path = crate::key_material::seed_path(crate::key_material::Role::Author)?;
    let maintainer_path = crate::key_material::seed_path(crate::key_material::Role::Maintainer)?;
    let author_present = author_defaulted && author_path.exists();
    let maintainer_present = maintainer_defaulted && maintainer_path.exists();

    // Only a run where *both* roles default can be half-present; if one role was given a path, the
    // other's presence is simply reuse-or-mint on its own.
    // 0.59.0 K6: **not when finishing** a `.prikk` nothing was adopted in: a key directory with one whole seed is then what the interrupted run
    // itself left (the author seed is written before the maintainer's), so the whole one is reused and the missing one is made.
    if !finishing
        && author_defaulted
        && maintainer_defaulted
        && author_present != maintainer_present
    {
        let missing = if author_present {
            &maintainer_path
        } else {
            &author_path
        };
        return Err(CliError::Failure(
            prikk_error::PrikkError::Precondition(format!(
                "your key directory has one seed but not the other: {} is missing. Create it with \
                 {}, then run `prikk setup` again",
                missing.display(),
                prikk_store::new_key_command_at(
                    &missing.display().to_string(),
                    &crate::key_material::key_id_path(missing)
                        .display()
                        .to_string()
                )
            ))
            .to_string(),
        ));
    }

    // Read every seed that will be reused, here and now. `key_material::read_seed` is what applies
    // the mode rule and the retired-variable refusal, so reading through it is what makes a reused
    // key clear the same checks a used key clears -- and doing it *before* the caller creates
    // anything is what keeps a refusal from arriving after "initialized".
    if author_present {
        let _ = crate::key_material::read_seed(crate::key_material::Role::Author)?;
    }
    let maintainer_public_key_hex = match maintainer_present {
        true => {
            let seed = crate::key_material::read_seed(crate::key_material::Role::Maintainer)?;
            let public_key = Ed25519KeyPair::from_seed(&seed).public_key_bytes();
            Some(prikk_hash::to_hex(&public_key))
        }
        false => None,
    };

    Ok(ExistingKeys {
        author_is_reused: author_present,
        maintainer_is_reused: maintainer_present,
        maintainer_public_key_hex,
    })
}

/// Refuse before anything is created when a seed this run would write, or its key-id file, exists.
fn require_new_role_paths(
    user_named: &Option<PathBuf>,
    role: crate::key_material::Role,
) -> std::result::Result<(), CliError> {
    let seed_path = match user_named {
        Some(path) => {
            // 0.59.0 H2c: the directory the user named must exist, checked here, before `init` writes anything.
            crate::key::require_seed_directory(path)?;
            path.clone()
        }
        None => crate::key_material::default_key_dir()?.join(role.seed_file_name()),
    };
    crate::key_material::require_new_key_paths(&seed_path)
}

/// Write one role's seed to the path the user named, or to the default key directory, then the key-id
/// file beside it; returns where it went and the key id this role now signs under — resolved by the one
/// resolution every signer uses, against the path just written.
fn write_role_seed(
    seed: &[u8; prikk_crypto::ED25519_KEY_LEN],
    user_named: Option<PathBuf>,
    key_dir: Option<&Path>,
    role: crate::key_material::Role,
) -> std::result::Result<(SeedOutput, String), CliError> {
    let output = match user_named {
        Some(path) => {
            crate::key_material::write_new_key(
                seed,
                &path,
                || crate::key::prepare_seed_path(&path),
                || write_seed_to_path(seed, &path),
            )?;
            SeedOutput::UserNamed(path)
        }
        None => {
            let dir = key_dir.ok_or_else(|| {
                CliError::Failure("internal: no key directory for a default seed".to_string())
            })?;
            let path = dir.join(role.seed_file_name());
            crate::key_material::write_new_key(
                seed,
                &path,
                || Ok(()),
                || crate::key::write_seed_to_key_dir(seed, &path),
            )?;
            SeedOutput::DefaultDirectory(path)
        }
    };
    let (key_id, _, mismatch) =
        crate::key_material::resolve_key_id(role, output.path(), &Ok(*seed))?;
    if let Some(mismatch) = mismatch {
        return Err(CliError::Failure(format!(
            "internal: the key-id file just written does not match its seed ({})",
            mismatch.code()
        )));
    }
    Ok((output, key_id))
}

/// A reused seed with no key-id file signs under the legacy role word, which every installation made
/// before 0.45.0 shares. Say so once, and how to use a distinct id.
fn note_legacy_key_id(status: &crate::key_material::KeyStatus) {
    if status.key_id_source == crate::key_material::KeyIdSource::LegacyDefault {
        println!(
            "note: your {role} key uses the shared legacy key id `{id}`, which other installations \
             may also use; for a distinct one, set {var} and adopt the key under that id in each \
             repository",
            role = status.role.label(),
            id = status.key_id,
            var = status.role.key_id_var()
        );
    }
}

/// Print the `PRIKK_*_SEED_FILE` line for a seed prikk will not find on its own, and the key id it signs
/// under. The id is printed, never exported: an exported `PRIKK_<ROLE>_KEY_ID` would win over the key-id
/// file beside the seed and skip the check that the file belongs to it.
fn print_seed_file_line(role: crate::key_material::Role, output: &SeedOutput, key_id: &str) {
    println!("  # {} key id: {key_id}", role.label());
    match output {
        // A default-directory seed needs no variable at all; saying so beside a sibling that does
        // is clearer than silence.
        SeedOutput::DefaultDirectory(path) => {
            println!(
                "  # {} is found automatically at {}",
                role.label(),
                path.display()
            );
        }
        SeedOutput::UserNamed(path) => {
            println!("  export {}=\"{}\"", role.seed_file_var(), path.display());
        }
    }
    let _ = output.path();
}
