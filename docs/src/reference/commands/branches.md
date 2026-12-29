# Commands: Branches and tags

## `branch`

**What `--from` and `--target` accept.** `branch create --from REF` takes any published ref: a
branch ref names its Block directly, and a tag ref is dereferenced through its tag object, so
`--from tags/v1` publishes the new branch at the Block that tag names. `tag create --target` takes a
block id or a **branch** ref, and **refuses a tag ref** — a tag of a tag is outside the model (ref →
tag object → block, one hop), and resolving it silently would make `--target tags/v1` and `--target`
that tag's own block indistinguishable in history. The refusal names both accepted forms. **A bare block id
is held to the same standing `branch create --from <block id>` demands:** the block must be reached by
a local branch or tag. A block held only through a received ref, or reached by nothing, refuses by name before
anything is written, with the same way forward (`bundle import --adopt` or `archive import --adopt`, then the
same command). A block a local branch or tag reaches is unaffected, and so is `--target <branch ref>`.

## `tag`

**Which tip `tag create --target <ref>` names.** The ref's tip **as the command reads it, before it writes**; the `target block:` line it
prints is that block, and it is what the tag is written at. A publication that completes while the command waits for a container lock to write its
tag (the object store's, or the pointer index's) is **not reflected**: the tag then names a tip the ref really had when the command read it, older than what was published while it waited. This is
the same with the wait off (`PRIKK_LOCK_WAIT_SECONDS=0`). `tag create` takes no active lock for its work, on purpose: beside a long `sync seal` it
interleaves instead of waiting for it (after publishing, it tries once for the lock, only to keep its history judgement, and goes on without it if it is taken: see [Concurrency and locking](../concurrency-locking.md)). **`branch create --from <ref>` does take the active lock**, which a running `seal` holds for its whole run, so
it waits for the seal as a whole and names the published tip. To tag the tip a running `seal` is publishing, run `tag create` after that `seal` has returned; `prikk unlock`, with no argument, lists
the locks still held and changes nothing.

## `ref`

- **`ref complete <ref> --plan-only` needs no seed:** it prints the configured key id (from the `.key-id` file beside the seed, or `PRIKK_MAINTAINER_KEY_ID`) and what the real run needs, never opens the seed, and **exits `0` where it exited `1` for a missing seed**; the real run still proves the seed.
