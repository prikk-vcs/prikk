# Content-Anchored Text Edits

Prikk generates and replays deterministic arbitrary-span `EditText` for existing text-file nodes. A modified text file is represented as one enclosing span selected by byte LCP/LCS and widened
to UTF-8 character boundaries. The record remains the FDD-03 node-addressed, span-anchored `EditText`
shape; no offsets or new identity fields are added.

Author text edits from worktree changes with:

```sh
prikk commit --from-worktree --text-edits -m "record text changes"
```

`--text-edits` (and `--from-worktree`) are accepted and change nothing: existing-node kind is authoritative, so text-file
modifications author `EditText` and binary-file modifications author `ReplaceBinary`.

Generation and replay remain conservative:

- Only modified tracked files are candidates.
- Both baseline and current bytes must be valid UTF-8.
- Text edits use a single deterministic enclosing span; a change is never split into several smaller edits.
- Byte-level differences that split a multibyte character are widened to the enclosing UTF-8 character.
- Binary or invalid UTF-8 modifications fail closed for text nodes; they do not become `ReplaceBinary`.
- Replay localizes by `old_span_text`, left/right anchor hashes, and `span_id`, then splices exactly.

This deliberately avoids byte offsets and line offsets: no offset is part of patch identity or a replay
precondition.

Current validation rules:

- `old_span_hash` is exactly 32 bytes.
- `old_span_hash` must equal `text_span_hash(old_span_text)`.
- `old_span_text` and `replacement_text` must be well-formed UTF-8.
- The target `node_id` must name a live `TextFile` during replay.

An edit's inverse is planned by [`inverse-plan`](patch-inverse.md). Splitting one change into several
edits is not done (see [worktree patch authoring](worktree-patch.md)), and **when both sides of a merge edit the same file, the merge refuses** (`Deferred`, or `Conflict` where the edits touch the same line;
[Patch Algebra](../../reference/patch-algebra.md#evidence-outcomes)).
