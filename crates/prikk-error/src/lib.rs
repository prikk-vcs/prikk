#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(not(test), deny(clippy::print_stderr))]

//! Shared error taxonomy for Prikk crates.

use core::fmt;
use std::borrow::Cow;

/// Shared result type.
pub type Result<T> = core::result::Result<T, PrikkError>;

/// `value` with every non-ASCII character written `\u{..}` (0.57.0 U2/U3). A sentence that names a path must show the
/// characters that make it refused: an invisible one (ZWJ, a bidirectional control) prints as nothing, so `a<ZWJ>b.md` would
/// read as `ab.md`, and an NFC and an NFD `é` print identically. ASCII is left readable. Lives here, the lowest crate, so
/// the error's own `Display` and every sentence above it use the one definition.
#[must_use]
pub fn escape_non_ascii(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_ascii() {
                character.to_string()
            } else {
                character.escape_unicode().to_string()
            }
        })
        .collect()
}

/// What a [`PrikkError::Refusal`] is (0.60.0 J-1a). Closed on purpose and `#[non_exhaustive]` for callers: a kind is added only with the
/// `refusal-v1` id it decides. **A kind carries the typed value its `details` object needs** (0.60.0 J-1b), so `prikk-cli` never reads it back
/// from the message.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RefusalKind {
    /// The directory is not a prikk repository (no `.prikk` there).
    NotARepository,
    /// A ref name or a block id the command was given as a point does not name anything the repository holds.
    PointNotFound,
    /// An object id the command was given names no object the repository holds.
    ObjectNotFound,
    /// Another command is publishing (a running holder's lock): wait and run the command again. `holder_pid` is the pid the holder recorded in its
    /// lock, when the lock judge read one.
    LockConflict {
        /// The pid the holder recorded, when one was read.
        holder_pid: Option<u32>,
    },
    /// `trust maintainer add` (and `setup`) refused a key id that has the shape of a derived id (`ed25519-` and 16 hex digits) and is not the key's own (0.61.0
    /// Series 1 part 2): a reader takes that shape for a fingerprint.
    MaintainerKeyIdNotTheKeys,
    /// `trust maintainer add` refused a public key that cannot verify anything: not a valid Ed25519 point, or a small-order key (0.61.0 Series 1 part 2).
    MaintainerPublicKeyUnusable,
    /// A refusal whose `refusal-v1` id the raise site names itself (0.61.0 Series 4: `trust apply`'s checks, each with an id a program can read). The id is a
    /// kebab-case string constant, never built from the message.
    Named {
        /// The id.
        id: &'static str,
    },
    /// An interrupted publication that names the ref it left behind (0.60.0 J-1b); the states that name no ref stay
    /// [`PrikkError::IncompletePublication`]. `Display` is `Precondition`'s.
    InterruptedPublication {
        /// The ref whose publication was interrupted.
        ref_name: String,
    },
}

/// Error type used by the initial implementation crates.
///
/// `#[non_exhaustive]` (RFC 132 increment 1): `prikk-error` is published, and until this attribute
/// landed, adding any new variant was a breaking change for every downstream match. Verified free to
/// add before landing it: no exhaustive `match` on a `PrikkError` value exists anywhere in this
/// workspace.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrikkError {
    /// Canonical encoding failed because input data violates the frozen schema contract.
    CanonicalEncoding(String),
    /// An object identifier had an invalid form.
    InvalidObjectId(String),
    /// A signature had an invalid form or did not match its envelope context.
    InvalidSignature(String),
    /// A path-like name failed Prikk path/ref validation.
    InvalidName(String),
    /// 0.57.0 U2: a path containing a character the **decode table** refuses (`prikk-object`'s `path/decode_table.rs`):
    /// a C1 control, a noncharacter, a line or paragraph separator, a bidirectional control, or an invisible format
    /// character (ZWJ and ZWNJ among them, by the owner's ruling). Before U2 this variant (then named
    /// `NonAsciiRepoPath`) meant *any* non-ASCII path; format 8 admits non-ASCII paths, so it now names the one
    /// character. Everything below was written for that earlier meaning and holds for this one:
    ///
    /// 0.56.0 step 3d2 (A6 correction): `validate_repo_path`'s refusal, specifically --
    /// the one `InvalidName` cause that is genuinely version-relative (a future `prikk` version may
    /// accept non-ASCII paths; no future version will ever accept an empty, absolute, too-long, or
    /// otherwise ill-formed path, so every other `validate_repo_path` refusal stays plain
    /// [`Self::InvalidName`]). Exists apart from `InvalidName` for the same reason
    /// [`Self::IncompletePublication`] exists apart from [`Self::Precondition`]: a caller
    /// ([`Self::decode_failure_kind`]) that needs to tell this cause apart from every other decode
    /// failure matches the variant, never the rendered text. Its own `Display` is the sentence for
    /// reading stored or delivered history (every reader, and every importer's admission decode) --
    /// the common case this variant reaches unwrapped; the five authoring call sites
    /// (`prikk-object`'s own `payload/patch/operations.rs`, reached from `commit` encoding a
    /// worktree file) explicitly reword it into [`Self::InvalidName`] with the authoring sentence
    /// instead, since a worktree file is not "stored or delivered history".
    RefusedPathCharacter {
        /// The offending path, exactly as given to `validate_repo_path`.
        path: String,
        /// The first character of `path` that the decode table refuses (0.57.0 U2).
        character: char,
        /// What kind of character it is, for the sentence: `"control"`, `"noncharacter"`, `"line or paragraph
        /// separator"`, `"bidirectional control"` or `"invisible format character"`.
        reason: &'static str,
    },
    /// A persistent object had an unexpected type.
    ObjectTypeMismatch {
        /// The object type required by the caller.
        expected: String,
        /// The object type actually found in the stored envelope.
        actual: String,
    },
    /// The persistent format version is unsupported: **a record's own version** (a WAL, container, index, witness or envelope version this prikk does not read). Not the repository's
    /// format, which is [`Self::UnsupportedRepositoryFormat`].
    UnsupportedFormatVersion(u32),
    /// **The repository's own format marker (`.prikk/FORMAT`) holds a number this prikk does not read** (0.71.0 Series 1b): the one raiser is the marker reader. Its sentence is the one
    /// [`Self::UnsupportedFormatVersion`] has always had, and a command with a JSON form prints it as the `refusal-v1` id `unsupported-repository-format`, not the fallback `refused`.
    /// It does not say *newer*: the number may be a newer prikk's, and the sentence says so as it did.
    UnsupportedRepositoryFormat(u32),
    /// A persisted object or record has malformed bytes.
    MalformedData(String),
    /// A persisted object was found at a path that does not match its computed ID.
    Integrity(String),
    /// A lock could not be acquired because another writer may be active. **One variant for a held lock file, whether or not the lock judge read a
    /// pid** (0.60.0 J-1b2): a match on this variant sees every held lock, never half of them. Build one with [`Self::lock_conflict`].
    LockConflict {
        /// The sentence, without the `lock conflict:` prefix `Display` adds.
        message: String,
        /// The pid the holder recorded in its lock, when the lock judge read one (never when the wait is off, which refuses without reading the lock).
        /// It can name another process in another pid namespace, or a process that is gone: for a person to read, never to decide on.
        holder_pid: Option<u32>,
    },
    /// A caller precondition for the requested operation is not satisfied. Distinct from
    /// [`Self::LockConflict`], which means another writer may hold a lock: nothing here is
    /// transient and waiting does not help — the caller must change what they asked for.
    Precondition(String),
    /// 019 §5.2/Part B review: repository mutation is blocked because a ref's own pointer and the
    /// ref log disagree -- the one condition a writer's generic [`Self::Precondition`] used to
    /// cover for this specific case, until classifying it by matching the message's own words (so
    /// an edit to the text could silently drop the classification) was ruled out. Its own `Display`
    /// text is unchanged from `Precondition`'s; only callers that need to tell this condition apart
    /// from every other precondition -- to decide whether `prikk ref complete <ref>` is the way out
    /// -- match the variant instead of the words.
    IncompletePublication(String),
    /// Handoff 165 Q1b: a compacting container's generation log is lost, and its two slots fit two
    /// genuinely different, equally honest histories -- not damage, and not a state content can
    /// decide (Q1's own proof: two command sequences that disagree on a revoked key's trust leave
    /// byte-identical slots). Distinct from [`Self::Integrity`] so a caller can tell "guessing would
    /// be wrong either way" apart from "a record is corrupt" by matching the variant, the same
    /// reason [`Self::IncompletePublication`] exists apart from [`Self::Precondition`].
    AmbiguousGenerationLog(String),
    /// The requested object type cannot be persisted in the requested store.
    UnsupportedObjectType(String),
    /// RFC 158 Stage A: an object frame inside an incoming artifact (a bundle or a patch-exchange
    /// artifact) declared a size over the caller's per-object bound. Checked on the length prefix,
    /// before the frame is copied or decoded — the frame's bytes were never read into memory. This
    /// variant's own `Display` deliberately says neither "malformed" nor "persisted": the input may
    /// be perfectly well-formed, just larger than this caller is willing to accept, and the CLI
    /// layer re-renders this into a refusal naming where the bound came from and how to change it
    /// (`prikk-store` has no notion of a flag or a config file to name).
    ObjectOverBound {
        /// The size this frame declared, in bytes.
        declared_bytes: u64,
        /// The per-object bound that was exceeded, in bytes.
        bound_bytes: u64,
    },
    /// RFC 155 Part I-C (external review 023): a DC-86 bound on a *count* -- entries, sections,
    /// records -- not a byte length. [`Self::ObjectOverBound`]'s own `Display` text says "bytes"
    /// unconditionally, which misleads when the thing actually bounded is a count; this variant
    /// exists so a count-bound refusal reads honestly, without borrowing byte-shaped wording for a
    /// unit it never had.
    ///
    /// I-E item 3 (review `rfc155-impl-IC-review-v1`): the first version named no subject at all
    /// (*"declares 20000 entries, over the bound of 10000"* -- a user cannot tell what declared
    /// them). `declared_what`/`unit` are the call site's own words for what was counted, so every
    /// construction site states its own subject explicitly rather than this shared variant
    /// guessing one.
    CountOverBound {
        /// What owns the count, in the call site's own words (e.g. `"the archive manifest"`).
        declared_what: &'static str,
        /// The plural noun for what was counted (e.g. `"sections"`).
        unit: &'static str,
        /// The count this frame declared.
        declared_count: u64,
        /// The bound that was exceeded.
        bound_count: u64,
    },
    /// 0.56.0 step 3b (A4), generalized in step 3c2 (R2): `bundle import`'s and `archive import`'s
    /// own refusal of a rollback, a diverged rewrite, or a history that does not connect to the
    /// pointer it would replace (0.56.0 step 3a, A3). Exists apart from [`Self::Precondition`] for
    /// the same reason [`Self::IncompletePublication`] does: `prikk-cli`'s own `refusal-v1`
    /// document must classify this refusal structurally, never by matching this error's own
    /// message text (an edit to the text could silently drop the classification). Its own
    /// `Display` text is unchanged from what `Precondition` would have rendered for the identical
    /// message; only a caller that needs the class (or which command raised it) matches the
    /// variant.
    ///
    /// **One variant for both importers, not two** (R2's own choice, stated here so a future
    /// reader does not wonder why `archive import` does not get its own sibling): the two call
    /// sites differ only in which command raised the refusal and in how the "prior pointer" side
    /// is resolved (`bundle import`'s own pass-1 metadata vs. `archive import`'s local store /
    /// archive-side graph) -- a difference already fully absorbed before either ever constructs
    /// this value. The `class`/`message` fields, and every caller that matches on them, are
    /// otherwise identical between the two, so a second, structurally-duplicate variant would
    /// carry no information a `command` field does not already carry more cheaply.
    BundleNonFastForward {
        /// Which command raised this refusal: `"bundle-import"` or `"archive-import"` -- matches
        /// `refusal-v1`'s own `"command"` field for each (`bundle-import-report-v1`'s is
        /// `"bundle-import"`; `prepo-import-report-v1`'s new one is `"archive-import"`).
        command: &'static str,
        /// The connectivity class that was refused: one of `"rollback"`, `"diverged"`, or
        /// `"does-not-connect"` (`prikk_store::BundleConnectivityClass::as_str`'s own values for
        /// those three variants). Kept as a plain `&'static str` here, not `prikk-store`'s own
        /// enum: `prikk-error` sits below `prikk-store` in the dependency graph and must not depend
        /// on it.
        class: &'static str,
        /// The fully rendered message, exactly what `Precondition`'s own `Display` would have
        /// carried for this refusal.
        message: String,
    },
    /// 0.56.0 step F: `bundle import`'s and `archive import`'s own refusal of a delivered tip
    /// whose own `Block` or `RefState` carries a MAINTAINER signature naming an adopted key id
    /// that does not verify against it -- a forgery, or another maintainer using the same key id
    /// (stikk 023 part 6). Both importers already compute this exact verdict, through
    /// `prikk_store::trust::verify_trusted_publication_envelope`, but used to only report it
    /// (`publication_trusted: bool`) and admit the object regardless; this variant is what turns
    /// it into a hard refusal, before the first write. Exists apart from [`Self::Precondition`]
    /// for the same reason [`Self::BundleNonFastForward`] does: `prikk-cli`'s own `refusal-v1`
    /// document must classify this refusal structurally, never by matching this error's own
    /// message text.
    ///
    /// **One variant for both importers, not two**, for the identical reason
    /// [`Self::BundleNonFastForward`]'s own doc comment gives: the two call sites differ only in
    /// which command raised the refusal, already fully absorbed into `command` before this value
    /// is ever constructed.
    ForgedPublicationSignature {
        /// Which command raised this refusal: `"bundle-import"`, `"archive-import"` or
        /// `"sync-accept"` (0.57.0 step 1b3: the same condition on an object already held).
        command: &'static str,
        /// The fully rendered message, naming both possible causes.
        message: String,
    },
    /// 0.57.0 U4b: a bundle or archive declares a repository format that can hold non-ASCII paths (8 and later), and the
    /// receiving repository is older (6 or 7). Exists apart from [`Self::Precondition`] for the same reason
    /// [`Self::BundleNonFastForward`] does: `prikk-cli`'s own `refusal-v1` document classifies it
    /// (`"repository-format-too-old"`) by the variant, never by the text. Its `Display` keeps the `precondition not
    /// met:` prefix, so stderr and exit code `1` are what [`Self::Precondition`] gave before.
    ///
    /// **One variant for `bundle import`, `bundle preview` and `archive import`**: the three differ only in which
    /// command raised it, which the caller knows.
    RepositoryFormatTooOld {
        /// `"bundle"` or `"archive"`.
        artifact: &'static str,
        /// The format the artifact declares.
        declared: u32,
        /// The format of the repository that was asked to receive it.
        have: u32,
        /// The fully rendered message: both formats, `prikk format upgrade`, the cost, and that nothing was written.
        message: String,
    },
    /// 0.57.0 U4b: a bundle or archive declares a repository format number this build does not know. A number outside
    /// what this version accepts, not damage: a different version of `prikk` may have written it, and the file's
    /// checksum was sound. [`Self::decode_failure_kind`] says [`DecodeFailureKind::OutsideVersionRule`], so every
    /// surface that tells "outside this version" from "damaged" (the `refusal-v1` id `"outside-version-rule"`) gets it
    /// from the variant, never from text. Replaces the `MalformedData` the archive used to raise, whose `malformed
    /// persisted data:` prefix read as damage.
    UnknownArtifactFormat {
        /// `"bundle"` or `"archive"`.
        artifact: &'static str,
        /// The number the artifact declares.
        declared: u32,
    },
    /// 0.60.0 J-1a: a refusal whose **kind** is one of the three the CLI's `refusal-v1` ids need to tell apart and that a `Precondition`'s
    /// text cannot carry: there is no repository at the path, a ref or block the point names is absent, or the object an id names is absent.
    /// Exists apart from [`Self::Precondition`] for the same reason [`Self::BundleNonFastForward`] does: `prikk-cli` classifies it from the
    /// variant, never from the message. Its `Display` is `Precondition`'s, so stderr and the exit code are what they were.
    Refusal {
        /// Which of the three.
        kind: RefusalKind,
        /// The message `Precondition` carried (without the `precondition not met:` prefix).
        message: String,
    },
    /// 0.56.0 step T: `trust maintainer add` refused because the key id is already bound to a
    /// different public key (trust on first use). Exists apart from [`Self::Precondition`] for the
    /// same reason [`Self::BundleNonFastForward`] does: `prikk-cli`'s own `refusal-v1` document
    /// must classify this refusal structurally, never by matching this error's own message text.
    /// Its `Display` text keeps the `precondition not met:` prefix, so stderr and exit code `1`
    /// are what [`Self::Precondition`] gave before.
    ///
    /// **One variant for two causes, told apart by `currently_adopted`**, because both are the
    /// same rule (an id stays bound to its first key) reached from two states: the id is in the
    /// adopted set now, or it was removed from it and its key material was kept as TOFU history.
    /// The two read differently to the operator (the second used to be reported, falsely, as
    /// "already adopted"), so the two causes keep distinct `refusal-v1` ids.
    MaintainerKeyIdBound {
        /// The key id the refused `add` named.
        key_id: String,
        /// `true` when the id is in the active adopted set; `false` when it was removed from it
        /// and only its first key remains on record.
        currently_adopted: bool,
        /// The fully rendered message.
        message: String,
    },
    /// An I/O failure. `kind` is `Some` when this value was built from a real
    /// `std::io::Error` via [`From`], **and** at the few explicit construction sites that
    /// state a kind because a caller reads it (0.60.0 J-1c2): a directory entry that vanished
    /// between the listing and the look at it is `NotFound` by statement, so `init` can tell it
    /// from another failure by the kind and not by the words. Every other explicit construction
    /// site elsewhere in the workspace (a caller-precondition violation, a platform-capability
    /// refusal, or a validation failure wearing this variant rather than one that describes it)
    /// sets `kind: None`, which is the truth, not a placeholder to "tidy" into something
    /// non-optional. RFC 132 increment 2 is expected to move those sites onto variants that
    /// describe them and narrow this field.
    Io {
        /// The underlying `std::io::ErrorKind`, when this was built from a real `std::io::Error`.
        kind: Option<std::io::ErrorKind>,
        /// Human-readable context. Alone carries the full `Display` message -- see that impl.
        context: String,
    },
}

impl fmt::Display for PrikkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CanonicalEncoding(msg) => write!(f, "canonical encoding error: {msg}"),
            Self::InvalidObjectId(msg) => write!(f, "invalid object id: {msg}"),
            Self::InvalidSignature(msg) => write!(f, "invalid signature: {msg}"),
            Self::InvalidName(msg) => write!(f, "invalid name: {msg}"),
            Self::RefusedPathCharacter {
                path,
                character,
                reason,
            } => write!(
                f,
                "invalid name: {} contains U+{:04X} ({reason}), which is outside what this version of prikk \
                 accepts, and a newer version of prikk may have written it",
                escape_non_ascii(path),
                u32::from(*character)
            ),
            Self::ObjectTypeMismatch { expected, actual } => {
                write!(f, "object type mismatch: expected {expected}, got {actual}")
            }
            Self::UnsupportedFormatVersion(0) | Self::UnsupportedRepositoryFormat(0) => {
                write!(f, "unsupported format version: 0")
            }
            // 0.69.0 Series 1c: a version this prikk does not read **may be a newer prikk's**, and is never called damage; the way on is to upgrade prikk, not to restore a copy.
            Self::UnsupportedFormatVersion(version)
            | Self::UnsupportedRepositoryFormat(version) => write!(
                f,
                "unsupported format version: {version}; this repository may have been written by a newer prikk (format version {version}): upgrade prikk before restoring or changing anything"
            ),
            Self::MalformedData(msg) => write!(f, "malformed persisted data: {msg}"),
            Self::Integrity(msg) => write!(f, "integrity error: {msg}"),
            Self::LockConflict { message, .. } => write!(f, "lock conflict: {message}"),
            Self::Precondition(msg) => write!(f, "precondition not met: {msg}"),
            Self::Refusal { message, .. } => write!(f, "precondition not met: {message}"),
            Self::IncompletePublication(msg) => write!(f, "precondition not met: {msg}"),
            Self::BundleNonFastForward { message, .. } => {
                write!(f, "precondition not met: {message}")
            }
            Self::ForgedPublicationSignature { message, .. } => {
                write!(f, "precondition not met: {message}")
            }
            Self::MaintainerKeyIdBound { message, .. } => {
                write!(f, "precondition not met: {message}")
            }
            Self::RepositoryFormatTooOld { message, .. } => {
                write!(f, "precondition not met: {message}")
            }
            Self::UnknownArtifactFormat { artifact, declared } => write!(
                f,
                "{artifact} declares repository format {declared}, which this build does not know how to read; that \
                 is outside what this version of prikk accepts, and a different version of prikk may have written it, \
                 so this is not damage -- refusing the whole {artifact}"
            ),
            Self::AmbiguousGenerationLog(msg) => write!(f, "ambiguous generation log: {msg}"),
            Self::UnsupportedObjectType(msg) => write!(f, "unsupported object type: {msg}"),
            Self::ObjectOverBound {
                declared_bytes,
                bound_bytes,
            } => write!(
                f,
                "an object declares {declared_bytes} bytes, over the per-object bound of \
                 {bound_bytes} bytes"
            ),
            Self::CountOverBound {
                declared_what,
                unit,
                declared_count,
                bound_count,
            } => write!(
                f,
                "{declared_what} declares {declared_count} {unit}, over the bound of {bound_count}"
            ),
            Self::Io { context, .. } => write!(f, "i/o error: {context}"),
        }
    }
}

/// 0.56.0 step 3d (A6), narrowed in step 3d2: whether a decode/verification failure is genuine
/// corruption, or specifically this version's own path rule refusing a path that a newer `prikk`
/// version may have written. A patch written by a newer binary decodes fine as a structural shape
/// but can fail this one semantic check ([`PrikkError::RefusedPathCharacter`]) -- that is not damage,
/// and a caller that needs to say so distinctly (rather than calling a healthy repository
/// "malformed") matches this value, never the rendered `Display` text, which can be edited without
/// anyone noticing the classification silently dropped.
///
/// **3d2 correction:** 3d's own first version matched every [`PrikkError::InvalidName`], regardless
/// of which of `validate_repo_path`'s several refusal causes raised it. Only the non-ASCII cause is
/// genuinely version-relative; an empty, absolute, too-long, or otherwise ill-formed path is
/// permanently invalid and no future `prikk` version will ever accept one, so calling that case
/// `OutsideVersionRule` would be actively wrong. [`PrikkError::RefusedPathCharacter`] now exists apart
/// from `InvalidName` specifically so this match can tell the two apart structurally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DecodeFailureKind {
    /// A truncated varint, bad canonical encoding, wrong field count, or other real damage.
    Corrupt,
    /// This version's own path rule refuses a path; a newer `prikk` version may have written it.
    OutsideVersionRule,
}

impl PrikkError {
    /// A held-lock conflict with no pid read (0.60.0 J-1b2): what every site that never reads the holder builds.
    #[must_use]
    pub fn lock_conflict(message: impl Into<String>) -> Self {
        Self::LockConflict {
            message: message.into(),
            holder_pid: None,
        }
    }

    /// Classify this error as corruption or a semantic path-rule refusal (0.56.0 step 3d, A6).
    /// Every wrapping site between a `Patch`'s own operations and a user-facing message calls this
    /// *before* folding the error into a `String`, so the classification survives the fold instead
    /// of being re-derived (or lost) later from text that can drift.
    #[must_use]
    pub fn decode_failure_kind(&self) -> DecodeFailureKind {
        match self {
            Self::RefusedPathCharacter { .. } | Self::UnknownArtifactFormat { .. } => {
                DecodeFailureKind::OutsideVersionRule
            }
            _ => DecodeFailureKind::Corrupt,
        }
    }
}

impl std::error::Error for PrikkError {}

impl From<std::io::Error> for PrikkError {
    fn from(value: std::io::Error) -> Self {
        Self::Io {
            kind: Some(value.kind()),
            context: value.to_string(),
        }
    }
}

/// Whether `ch` is made visible by [`visible_controls`] wherever it stands (the line feed, the tab and a carriage return before a line feed are decided by [`visible_controls`], which sees the next character).
fn is_shown(ch: char) -> bool {
    matches!(
        ch,
        '\u{0}'..='\u{8}'
            | '\u{b}'..='\u{c}'
            | '\u{e}'..='\u{1f}'
            | '\u{7f}'..='\u{9f}'
            | '\u{61c}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
    )
}

/// `text` with every character [`is_shown`] written as `\u{..}`; the text itself, unchanged and not copied, when there is none.
#[must_use]
pub fn visible_controls(text: &str) -> Cow<'_, str> {
    let needs = {
        let mut chars = text.chars().peekable();
        let mut found = false;
        while let Some(ch) = chars.next() {
            if is_shown(ch) || (ch == '\r' && chars.peek() != Some(&'\n')) {
                found = true;
                break;
            }
        }
        found
    };
    if !needs {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 16);
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if is_shown(ch) || (ch == '\r' && chars.peek() != Some(&'\n')) {
            out.push_str(&format!("\\u{{{:x}}}", u32::from(ch)));
        } else {
            out.push(ch);
        }
    }
    Cow::Owned(out)
}
