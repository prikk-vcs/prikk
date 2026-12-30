//! The note `prikk commit` prints after its output when a file it took in is too large to be shared or backed up (0.73.0 part 6).
//!
//! A file whose object is over the per-object bound is committed and sealed without a word, and then the branch can never be bundled nor the repository archived. The note is the word: it names
//! each file and its size, says what will not work once the file is sealed, and gives the way out in **two** steps -- `prikk uncommit <id>`, then the path in `.prikkignore` (`uncommit` alone is a
//! circle: the next `commit` takes the file in again). The exit code is unchanged and nothing is refused. The way out is a command and a line to add to `.prikkignore`, said in words: the line is the path as `.prikkignore` reads it, never a shell line (`echo` and `>>` are not the same in every shell, and add the path behind a last line that has no line break).

use prikk_store::{FileTooLargeToShare, TooLargeKind, can_be_an_ignore_line};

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
        "to leave it out (`uncommit` takes back this whole commit, and alone it is a circle: the next `commit` takes the file in again):"
            .to_string(),
    );
    out.push(format!("  prikk uncommit {patch_id}"));
    // Not a shell line: `echo >>` writes the path behind a last line that has no line break, joins the two rules into one, and is not the same thing in every shell. The path is said as it is read.
    let (as_a_line, cannot): (Vec<&&FileTooLargeToShare>, Vec<&&FileTooLargeToShare>) = new
        .iter()
        .partition(|file| can_be_an_ignore_line(&file.path));
    if !as_a_line.is_empty() {
        out.push(format!(
            "then add {} to `.prikkignore`, {} on its own line:",
            if as_a_line.len() == 1 {
                "this line"
            } else {
                "these lines"
            },
            if as_a_line.len() == 1 {
                "alone"
            } else {
                "each"
            },
        ));
        for file in &as_a_line {
            out.push(file.path.clone());
        }
    }
    for file in &cannot {
        out.push(format!(
            "{} cannot be written as a line of `.prikkignore` (a line is read without the spaces around it): after `uncommit`, move it out of the project",
            file.path
        ));
    }
    if !as_a_line.is_empty() {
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
