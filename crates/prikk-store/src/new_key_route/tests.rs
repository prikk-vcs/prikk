use super::*;

/// The Windows route never names `--out`, which refuses there; the Unix route does, and names the role.
#[test]
fn the_windows_words_never_name_out_and_the_unix_words_do() {
    for role in [NewKeyRole::Author, NewKeyRole::Maintainer] {
        for words in [windows_command(), windows_makes()] {
            assert!(!words.contains("--out"), "{words}");
            assert!(words.contains("prikk key generate"), "{words}");
        }
        let unix = unix_command(role);
        assert!(unix.contains("--out <path>"), "{unix}");
        assert!(unix.ends_with(&format!("--role {}", role.word())), "{unix}");
    }
    let at = windows_command_at("a.seed", "a.seed.key-id");
    assert!(!at.contains("--out"), "{at}");
    assert!(
        at.contains("a.seed") && at.contains("a.seed.key-id"),
        "{at}"
    );
    assert_eq!(
        unix_command_at("a.seed"),
        "`prikk key generate --out a.seed`"
    );
}

/// This platform's public functions give this platform's words.
#[test]
fn the_platform_functions_give_the_words_of_the_platform() {
    let role = NewKeyRole::Maintainer;
    if cfg!(windows) {
        assert!(!new_key_command(role).contains("--out"));
        assert!(!new_key_makes(role).contains("--out"));
        assert!(!new_key_command_at("s", "k").contains("--out"));
    } else {
        assert!(new_key_command(role).contains("--out <path> --role maintainer"));
        assert!(new_key_makes(role).contains("--out <path> --role maintainer"));
        assert!(new_key_command_at("s", "k").contains("--out s"));
    }
}

/// The clause for a machine that holds the other role's key keeps its words on Unix (the tutorial quotes them), and on Windows names no `--out`.
#[test]
fn the_to_path_words_keep_their_unix_order_and_the_windows_ones_name_no_out() {
    assert_eq!(
        unix_to_path(NewKeyRole::Maintainer),
        "run `prikk key generate --role maintainer --out <path>`"
    );
    let windows = windows_to_path();
    assert!(!windows.contains("--out"), "{windows}");
    assert!(windows.contains("<path>.key-id"), "{windows}");
}
