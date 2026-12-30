//! The note `prikk commit` prints after its output when a file it took in is too large to be shared or backed up (0.73.0 part 6).
//!
//! A file whose object is over the per-object bound is committed and sealed without a word, and then the branch can never be bundled nor the repository archived. The note is the word: it names
//! each file and its size, says what will not work once the file is sealed, and gives the way out in **two** steps -- `prikk uncommit <id>`, then the path in `.prikkignore` (`uncommit` alone is a
//! circle: the next `commit` takes the file in again). The exit code is unchanged and nothing is refused. The lines of the way out are commands, printed so that they can be typed as they stand.

use prikk_store::{FileTooLargeToShare, TooLargeKind};

/// The lines of the note, or none where no file is too large.
pub(crate) fn lines(files: &[FileTooLargeToShare], patch_id: &str) -> Vec<String> {
    let Some(first) = files.first() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    out.push(format!(
        "note: {} too large to be shared or backed up: an object may be at most {} bytes, which is a file of {} bytes at most",
        if files.len() == 1 {
            "this file is".to_string()
        } else {
            format!("these {} files are", files.len())
        },
        first.bound,
        first.largest_file_that_travels,
    ));
    for file in files {
        out.push(match file.kind {
            TooLargeKind::TextEdit => format!(
                "  {}: {} bytes of text in one edit (the patch holds them, and a patch is an object too)",
                file.path, file.size
            ),
            TooLargeKind::NewFile | TooLargeKind::ReplacedFile => {
                format!("  {}: {} bytes", file.path, file.size)
            }
        });
    }
    out.push(
        "once sealed, `prikk bundle export` of this branch and `prikk archive export` of this repository refuse for good, and neither carries the file; a copy of `.prikk/` is the only backup of such a repository"
            .to_string(),
    );
    let (new, in_the_project): (Vec<_>, Vec<_>) = files
        .iter()
        .partition(|file| file.kind == TooLargeKind::NewFile);
    out.push(
        "to leave it out, in two steps (`uncommit` takes back this whole commit, and alone it is a circle: the next `commit` takes the file in again):"
            .to_string(),
    );
    out.push(format!("  prikk uncommit {patch_id}"));
    for file in &new {
        out.push(format!(
            "  echo {} >> .prikkignore",
            shell_quoted(&file.path)
        ));
    }
    if !new.is_empty() {
        out.push("(or move the file out of the project)".to_string());
    }
    for file in &in_the_project {
        let smaller = if file.kind == TooLargeKind::TextEdit {
            "change less of it in one commit (the patch holds the old text and the new)".to_string()
        } else {
            format!("make it at most {} bytes", file.largest_file_that_travels)
        };
        out.push(format!(
            "{} is in the project already, and `.prikkignore` does not hide a file that is: after `uncommit`, {smaller}, or move it out of the project and `prikk commit` its removal",
            file.path
        ));
    }
    out
}

/// `text` as one shell word, quoted only where it needs it.
fn shell_quoted(text: &str) -> String {
    let plain = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '+' | ','));
    if plain {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_quoted_only_where_a_shell_would_read_it_otherwise() {
        assert_eq!(shell_quoted("big.bin"), "big.bin");
        assert_eq!(shell_quoted("data/a-b_c.bin"), "data/a-b_c.bin");
        assert_eq!(shell_quoted("my file.bin"), "'my file.bin'");
        assert_eq!(shell_quoted("it's.bin"), "'it'\\''s.bin'");
    }
}
