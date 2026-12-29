# Repository Status

```sh
prikk status [--format json]
```

Unlike most other commands, `status` takes no path or `--ref` argument (either is refused as an unknown
argument, exit `2`): it always reports on the
repository rooted at the current working directory, using its default active-session WAL.

For each invocation, the CLI reports:

- the repository's `.prikk` directory path;
- the number of active (unsealed) WAL records, and any trailing partial bytes from an interrupted
  append;
- `heads/main`'s current `RefState` ID, specifically — not whichever ref the active queue is targeting,
  which is reported separately (`heads/main RefState: <not published>` where `heads/main` has none);
- `current branch: <branch>`, the branch every `--ref` default resolves to (`(closed)` follows a closed one;
  ``<unresolved; run `prikk doctor`>`` where the pointer names no branch that exists);
- the queued-patch count: `queued patches: 0` for an empty queue, `queued patches: <n> targeting <ref>`
  otherwise;
- under a non-empty queue, its commits, oldest first, at most ten: the first eight characters of the patch id,
  the first line of the message and the number of operations, for example `  8e28b742 two  (1 operation)`.
  A longer queue ends with ``  and <n> more: `prikk status --format json` lists all of them``. A control character
  in a message is shown escaped (`\u{1b}`);
- when the worktree was written by `checkout --snapshot-materialize` and `prikk verify` has not replayed
  the repository since, `provisional worktree: materialized from the snapshot of <block> on <ref>; not
  replay-verified — run prikk verify` (`provisional_worktree` in `--format json`, `null` otherwise; see
  [snapshot materialization](checkout/snapshot-materialization.md));
- when a checkout or `branch switch` stopped part-way (a crash, or a file changed during it),
  `interrupted materialization: a checkout or branch switch stopped part-way; move aside any file it
  named, then run <command>`, where `<command>` is the one that finishes the stopped run, the same one
  `commit` names (`interrupted_materialization` in `--format json`, holding it as `routes`, `null`
  otherwise; see [troubleshooting](troubleshooting.md)). Only where the marker names no target (its
  target line is missing or torn) are two named, on the current branch: `checkout --patch-materialize`
  and `branch switch`, and only the switch where the branch has no published history;

- in `--format json`, `queue.already_sealed`: `null` for an ordinary queue; `{"block_id": "<id>", "route": "prikk seal
  --allow-no-audit"}` when a `seal` published its Block and was stopped before it cleaned the queue. The field means
  exactly this: **the queue is the patches of `block_id`, which the ref already points at** (the state `verify` calls
  `PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING`, decided by the same predicate), so `queue.patches` lists what that Block
  sealed, not new work, and `route` is the command that finishes the cleanup (see
  [troubleshooting](troubleshooting.md#prikk-verify-ref-active-cleanup-pending));
- a warning once the queued-patch count reaches the recommended threshold or the configured hard
  limit (`PRIKK_ACTIVE_PATCH_WARN`/`PRIKK_ACTIVE_PATCH_LIMIT`; see NFR-PERF-02), the same thresholds
  [`prikk commit`](patches/worktree-patch.md) enforces on the write path.
- when the next `commit` or `seal` would refuse, `warning: the next commit or seal will refuse: <reason>`,
  where the reason is the one that write would give;
- otherwise, when a queued commit was written durably but never confirmed (a previous command was
  interrupted after its own write, or an older prikk wrote it), `note: a queued commit was already written
  but not confirmed`; the two cases cannot be told apart (`run_status` in `crates/prikk-cli/src/main.rs`).

`--format json` is `status-report-v1`; its fields are in the [JSON reference](../reference/json.md#status-report-v1).
At the top level it holds `active_wal_records`, `trailing_partial_wal_bytes`, `heads_main_ref_state`,
`current_branch`, `provisional_worktree`, `interrupted_materialization` and `queue`. `queue` holds `count`,
`target_ref`, `target_ref_status` (`missing-metadata` or `malformed-metadata` where the text says
`<missing metadata>` or `<malformed metadata>`), `threshold_status` (`none`, `warn` or `hard-limit`),
`warn_threshold`, `hard_limit`, `already_sealed` and `patches`. `patches` lists **every** queued commit, not ten.
Each has `patch_id`, `message`, `author` (`outcome`, `key_id` and `public_key`) and `operations`.

`status` does not run [`verify`](../reference/integrity-recovery.md)'s integrity checks, and does not
report the worktree's own divergence from the replay baseline — that is
[`worktree-status`](worktree-status.md).
