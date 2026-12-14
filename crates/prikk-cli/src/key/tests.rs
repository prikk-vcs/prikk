#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::Path;

use super::unwritten_seed_next_steps;

const ID: &str = "ed25519-0123456789abcdef";
const PUBLIC: &str = "ab";

/// **The Windows words never recommend `--out` and never name a mode** (0.68.0 Series 1f): `--out` refuses there, and no 0600 exists. They name the key directory, and
/// the variable to point at a seed saved elsewhere, and say a second maintainer key goes elsewhere so the current seed is not overwritten.
#[test]
fn the_windows_next_steps_do_not_recommend_out_or_name_a_mode() {
    for key_dir in [
        Some(Path::new("C:\\Users\\a\\AppData\\Roaming\\prikk")),
        None,
    ] {
        let said = unwritten_seed_next_steps(ID, PUBLIC, key_dir, true).join("\n");
        assert!(!said.contains("--out"), "{said}");
        assert!(!said.contains("0600"), "{said}");
        assert!(!said.contains("recommended"), "{said}");
        assert!(
            said.contains("PRIKK_MAINTAINER_SEED_FILE")
                && said.contains("is not overwritten")
                && said.contains(&format!(
                    "prikk trust maintainer add --key-id {ID} --public-key {PUBLIC}"
                ))
                && said.contains(&format!("exactly {ID}")),
            "{said}"
        );
    }
}

/// **The Unix words are what they always were**: the `--out` recommendation, the mode 0600 on the by-hand route. (The paths are joined as the platform joins them, so the
/// test holds on Windows too, where it holds the Unix words as text.)
#[test]
fn the_unix_next_steps_are_unchanged() {
    let dir = Path::new("/home/a/.config/prikk");
    let seed = dir.join("maintainer.seed");
    let key_id_file = dir.join("maintainer.key-id");
    let said = unwritten_seed_next_steps(ID, PUBLIC, Some(dir), false);
    assert_eq!(
        said,
        vec![
            "  recommended: re-run with --out <path>, which writes the seed and its key-id file".to_string(),
            format!("  prikk trust maintainer add --key-id {ID} --public-key {PUBLIC}"),
            "  or save by hand -- both files, mode 0600:".to_string(),
            format!("    {}  (the seed above and a newline)", seed.display()),
            format!("    {}  (exactly {ID} and a newline)", key_id_file.display()),
            "note: a seed saved without its key-id file signs under the shared legacy id `maintainer`, which other installations may also use".to_string(),
            "note: the same seed works as an AUTHOR key instead -- name the files author.seed and author.key-id and skip the trust step".to_string(),
        ]
    );
}
