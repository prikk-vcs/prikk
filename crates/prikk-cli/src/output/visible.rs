//! **Text that another person wrote, made safe to show in a terminal** (0.71.0 round 1, fix 1.3).
//!
//! A commit message, or any free text a delivery brings, is printed by a command into **your** terminal. A control character in it is not text: an escape sequence can set the window title, clear
//! or rewrite lines already shown, move the cursor, or fake the next line of output; a carriage return overwrites the line; a right-to-left override reorders what follows it. This is the one
//! helper for text output that prints such text. It makes visible:
//!
//! * the control characters of the C0 range (U+0000 to U+001F) and DEL (U+007F);
//! * the C1 controls (U+0080 to U+009F), among them the single-character form of the escape introducer (U+009B);
//! * the bidirectional controls (U+061C, U+200E, U+200F, U+202A to U+202E, U+2066 to U+2069).
//!
//! Each is shown as `\u{1b}`, its code point in hexadecimal. **Everything else is printed as it is**: quotes, backslashes, other scripts, emoji, a path in a message.
//!
//! **What is kept is what a message may be made of:** a line feed and a tab, and a carriage return that is followed by a line feed (a message that was written with CRLF line ends). A lone carriage
//! return is the one that overwrites, and it is shown. A message of several lines keeps its lines, so `log` prints it as it did; a command that shows one line takes the line first.
//!
//! JSON is not touched: it already carries a control character of the C0 range as `\u001b`, and a consumer decodes the rest; this helper is for the text forms.

use std::borrow::Cow;

/// Whether `ch` is made visible by [`visible`] wherever it stands (the line feed, the tab and a carriage return before a line feed are decided by [`visible`], which sees the next character).
fn is_shown(ch: char) -> bool {
    matches!(
        ch,
        '\u{0}'..='\u{8}'
            | '\u{b}'..='\u{c}'
            | '\u{e}'..='\u{1f}'
            | '\u{7f}'..='\u{9f}'
            | '\u{61c}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
    )
}

/// `text` with every character [`is_shown`] written as `\u{..}`; the text itself, unchanged and not copied, when there is none.
pub(crate) fn visible(text: &str) -> Cow<'_, str> {
    let needs = {
        let mut chars = text.chars().peekable();
        let mut found = false;
        while let Some(ch) = chars.next() {
            if is_shown(ch) || (ch == '\r' && chars.peek() != Some(&'\n')) {
                found = true;
                break;
            }
        }
        found
    };
    if !needs {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 16);
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if is_shown(ch) || (ch == '\r' && chars.peek() != Some(&'\n')) {
            out.push_str(&format!("\\u{{{:x}}}", u32::from(ch)));
        } else {
            out.push(ch);
        }
    }
    Cow::Owned(out)
}

/// **File content on its way to a terminal** (0.71.0 round 2, fix 1.6): `show`, `diff` and `cat` print what a file holds, and a file may hold what a message may. Controls are made visible **only when
/// standard output is a terminal**; a pipe, a file and `cat --output` get the bytes as they are. `stdout_is_terminal` is a parameter so that the decision is a function the tests call.
pub(crate) fn for_a_terminal(text: &str, stdout_is_terminal: bool) -> Cow<'_, str> {
    if stdout_is_terminal {
        visible(text)
    } else {
        Cow::Borrowed(text)
    }
}

/// [`for_a_terminal`] for this process's standard output.
pub(crate) fn for_stdout(text: &str) -> Cow<'_, str> {
    use std::io::IsTerminal as _;
    for_a_terminal(text, std::io::stdout().is_terminal())
}

/// The first line of `message` that is not blank, made visible: what a command that shows one line of a message prints. A message with no such line gives an empty string.
pub(crate) fn first_line_visible(message: &str) -> String {
    let line = message
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .find(|line| !line.trim().is_empty())
        .unwrap_or("");
    visible(line).into_owned()
}

#[cfg(test)]
mod tests {
    use super::{first_line_visible, visible};

    #[test]
    fn ordinary_text_is_printed_as_it_is() {
        for text in [
            "plain",
            "don't \"quote\" me",
            "C:\\path\\to",
            "日本語 café ✓ 🙂",
            "two\nlines\twith a tab",
            "crlf\r\nend",
            "עברית",
            "",
        ] {
            assert!(
                matches!(visible(text), std::borrow::Cow::Borrowed(_)),
                "{text:?}"
            );
            assert_eq!(visible(text), text);
        }
    }

    #[test]
    fn controls_are_made_visible() {
        assert_eq!(visible("a\u{1b}[2Kb"), "a\\u{1b}[2Kb");
        assert_eq!(visible("a\u{7}b\u{0}"), "a\\u{7}b\\u{0}");
        assert_eq!(visible("a\u{7f}"), "a\\u{7f}");
        assert_eq!(visible("a\u{9b}b"), "a\\u{9b}b");
        assert_eq!(visible("fake\rline"), "fake\\u{d}line");
        assert_eq!(visible("x\u{202e}y\u{2066}"), "x\\u{202e}y\\u{2066}");
        assert_eq!(
            visible("\u{61c}\u{200e}\u{200f}"),
            "\\u{61c}\\u{200e}\\u{200f}"
        );
        assert_eq!(visible("a\r"), "a\\u{d}");
    }

    #[test]
    fn content_is_made_visible_for_a_terminal_and_never_for_a_pipe() {
        let content = "line\u{1b}[2J\r\nnext\u{202e}";
        assert_eq!(
            super::for_a_terminal(content, true),
            "line\\u{1b}[2J\r\nnext\\u{202e}"
        );
        assert!(matches!(
            super::for_a_terminal(content, false),
            std::borrow::Cow::Borrowed(_)
        ));
        assert_eq!(super::for_a_terminal(content, false), content);
    }

    #[test]
    fn the_first_line_that_is_not_blank_is_the_one_shown() {
        assert_eq!(first_line_visible("\n\nthird line\nfourth"), "third line");
        assert_eq!(first_line_visible("  \t\nreal\u{1b}"), "real\\u{1b}");
        assert_eq!(first_line_visible("crlf\r\nnext"), "crlf");
        assert_eq!(first_line_visible("   "), "");
    }
}
