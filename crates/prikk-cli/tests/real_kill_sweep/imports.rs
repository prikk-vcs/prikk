// SPDX-License-Identifier: Apache-2.0
//! **0.71.0 Series 3b: the three importers that wait once for a chunk, killed at every mutating syscall.** A plain `bundle import`, a plain `archive import` and `sync accept` each place a chunk of
//! records in their containers, wait once on each container touched, append the chunk's index entries in one write, wait once on the index, and only then go on to what they do after their objects
//! (author keys, the received pointer, the journal's last word, the claims). Killed at every one of their mutating syscalls (the kill at a syscall boundary, as every row here), then recovered as a
//! user would, **every ordinal ends sound: `verify` 0 and `doctor` clean after the same command again, and what the command brought is there.** The rows existed for the other importers before
//! this series (`bundle import --adopt`, `archive import --adopt`, `cancel-import`); these are the ones that did not.

use super::harness::{Ctx, Shape, args, text};
use super::shapes::shape;
use std::path::Path;

const COMMITS: u32 = 12;

fn brought(ctx: &Ctx, dir: &Path) -> bool {
    text(&ctx.out(dir, &["log", "--ref", "remotes/heads/main"])).contains(&format!("s{COMMITS}"))
}

pub fn bundle_import(ctx: &Ctx) -> Shape {
    let source = ctx.repo("src-bundle-import");
    ctx.gens(&source, COMMITS, false, 1);
    let bundle = ctx.root.join("b.pbndl");
    let _ = std::fs::remove_file(&bundle);
    ctx.ok(
        &source,
        &[
            "bundle",
            "export",
            "--ref",
            "heads/main",
            "--output",
            bundle.to_str().unwrap(),
        ],
    );
    let base = ctx.repo("base-bundle-import");
    shape(
        "bundle-import",
        base,
        args(&["bundle", "import", "--input", bundle.to_str().unwrap()]),
        |ctx, dir| ctx.clean(dir) && brought(ctx, dir),
    )
}

pub fn archive_import(ctx: &Ctx) -> Shape {
    let source = ctx.repo("src-archive-import");
    ctx.gens(&source, COMMITS, false, 1);
    let archive = ctx.root.join("a-plain.prepo");
    let _ = std::fs::remove_file(&archive);
    ctx.ok(&source, &["archive", "export", archive.to_str().unwrap()]);
    let base = ctx.repo("base-archive-import");
    shape(
        "archive-import",
        base,
        args(&["archive", "import", archive.to_str().unwrap()]),
        |ctx, dir| ctx.clean(dir) && brought(ctx, dir),
    )
}

pub fn sync_accept(ctx: &Ctx) -> Shape {
    let source = ctx.repo("src-sync-accept");
    ctx.gens(&source, COMMITS, false, 1);
    let base = ctx.repo("base-sync-accept");
    let have = ctx.root.join("accept-have.bin");
    let art = ctx.root.join("accept-art.bin");
    ctx.ok(
        &base,
        &[
            "sync",
            "have",
            "heads/main",
            "--output",
            have.to_str().unwrap(),
        ],
    );
    ctx.ok(
        &source,
        &[
            "sync",
            "build",
            "heads/main",
            "--have",
            have.to_str().unwrap(),
            "--output",
            art.to_str().unwrap(),
            "--force",
        ],
    );
    // The claims file is written inside the repository copy, so each ordinal starts without the previous one's.
    shape(
        "sync-accept",
        base,
        args(&[
            "sync",
            "accept",
            art.to_str().unwrap(),
            "--claims-out",
            "claims.txt",
        ]),
        |ctx, dir| ctx.clean(dir) && dir.join("claims.txt").is_file(),
    )
}

/// 0.73.0 step 1, part 2: `received adopt remotes/heads/main`, killed at every mutating syscall. The receiver holds the sender's twelve generations as a received pointer (a plain import of a bundle with its records),
/// has adopted the sender's key and has a key of its own; the command publishes the branch under that key, writes the files and removes the pointer. Recovered as a user would and run again, **every ordinal ends
/// sound**: `verify` 0, `doctor` clean, and the branch holds what the pointer named.
pub fn received_adopt(ctx: &Ctx) -> Shape {
    use super::advance::export_with_records;
    let sender_ctx = Ctx::new("received-adopt-s");
    let source = sender_ctx.repo("src");
    sender_ctx.gens(&source, COMMITS, false, 1);
    let bundle = ctx.root.join("ra.pbndl");
    export_with_records(&sender_ctx, &source, "heads/main", &bundle);
    let value_after = |said: &str, label: &str| -> String {
        said.lines()
            .find_map(|line| line.strip_prefix(label))
            .unwrap_or_else(|| panic!("no `{label}` line in: {said}"))
            .trim()
            .to_string()
    };
    let key_id = value_after(
        &sender_ctx.ok(&source, &["key", "status", "--role", "maintainer"]),
        "key id:",
    )
    .split_whitespace()
    .next()
    .unwrap()
    .to_string();
    let public = value_after(
        &sender_ctx.ok(&source, &["key", "public", "--role", "maintainer"]),
        "public key:",
    );
    let base = ctx.repo("base-received-adopt");
    ctx.ok(
        &base,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            &key_id,
            "--public-key",
            &public,
        ],
    );
    ctx.ok(
        &base,
        &["bundle", "import", "--input", bundle.to_str().unwrap()],
    );
    let _ = std::fs::remove_dir_all(&sender_ctx.root);
    shape(
        "received-adopt",
        base,
        args(&["received", "adopt", "remotes/heads/main"]),
        |ctx, dir| {
            ctx.clean(dir)
                && text(&ctx.out(dir, &["log", "--ref", "heads/main"]))
                    .contains(&format!("s{COMMITS}"))
        },
    )
}
