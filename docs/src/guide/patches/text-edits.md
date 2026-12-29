# Content-Anchored Text Edits

Prikk generates and replays deterministic arbitrary-span `EditText` for existing text-file nodes. A modified text file is represented as one enclosing span selected by byte LCP/LCS and widened
to UTF-8 character boundaries. The record remains the FDD-03 node-addressed, span-anchored `EditText`
shape; no offsets or new identity fields are added.

A plain `prikk commit` authors text edits from worktree changes:

```sh
prikk commit -m "record text changes"
```

`--text-edits` and `--from-worktree` are accepted and change nothing: the kind of the existing node decides, so a change to a
text file authors `EditText` and a change to a binary file authors `ReplaceBinary`.

Generation and replay remain conservative:

- Only modified tracked files are candidates.
- Both baseline and current bytes must be valid UTF-8.
- Text edits use a single deterministic enclosing span; a change is never split into several smaller edits.
- Byte-level differences that split a multibyte character are widened to the enclosing UTF-8 character.
- A text node whose new bytes are not valid UTF-8 fails closed: the commit is refused, and the change does not become a `ReplaceBinary`. A binary node stays a binary node ([what `commit` does not do](worktree-patch.md#what-commit-does-not-do)).
- Replay localizes by `old_span_text`, left/right anchor hashes, and `span_id`, then splices exactly.

This deliberately avoids byte offsets and line offsets: no offset is part of patch identity or a replay
precondition.

Current validation rules:

- `old_span_hash` is exactly 32 bytes.
- `old_span_hash` must equal `text_span_hash(old_span_text)`.
- `old_span_text` and `replacement_text` must be well-formed UTF-8.
- The target `node_id` must name a live `TextFile` during replay.

An edit's inverse is planned by [`inverse-plan`](../../reference/commands/undo.md#inverse-plan). Splitting one change into several
edits is not done (see [worktree patch authoring](worktree-patch.md)), and **when both sides of a merge edit the same file, the merge refuses** (`Deferred`, or `Conflict` where the edits touch the same line;
[Patch Algebra](../../reference/patch-algebra.md#evidence-outcomes)).
