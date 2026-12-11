# Snapshot Checkout Planning

`prikk checkout --snapshot-plan` is the read-only snapshot checkout plan:

```sh
prikk checkout --snapshot-plan [path] [--ref <ref|block-id>]
```

validates the current ref, target block, snapshot Blob object, and snapshot manifest paths. It does
not write the worktree. A target that is not a checkpoint (a ref's first block, and every 64th block after
it) carries no snapshot, and the plan refuses, naming `checkout --patch-plan`, which replays without one.

The path rules are deliberately conservative. They reject:

- absolute paths
- `.` and `..` components
- empty components
- backslashes and colon characters
- control characters
- Windows reserved names such as `CON`, `NUL`, `COM1`, and `LPT1`
- characters the path rules refuse (controls, noncharacters, ZWJ and ZWNJ, bidirectional controls, other invisible format characters); a non-ASCII name itself is accepted at repository format 8
- duplicate paths and case-insensitive collisions

Use `prikk checkout --snapshot-materialize` to write validated snapshot files, and
[`--patch-plan`](checkout.md) to replay without a snapshot. For exact validator rules, see
[path and worktree safety](../../reference/path-safety.md).
