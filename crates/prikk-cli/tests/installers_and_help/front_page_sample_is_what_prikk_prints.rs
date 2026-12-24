//! The front page's sample is what `prikk` prints (the front-page handoff v1, 0.71.0). `docs/landing/index.html` shows, under *Real output, not a mockup*, a terminal session. Two of its lines
//! were notes `prikk commit` has not printed since 0.32.0 (*the message is validated but not stored*) and 0.67.0 (*patch algebra … remain later increments*), and nothing read the page.
//!
//! This test reads **the page itself** (`docs/landing/index.html`, not a copy): it takes the `<pre class="term">` block, makes a fresh `prikk setup` repository holding one new file `hello.txt`, runs
//! each `$` command the block shows, and compares each line shown under it with what the command printed (standard output, then standard error), **ids and the repository's path masked**.
//! A line the page leaves out is marked `…` on a line of its own, visibly; any other line the binary prints and the page does not show is a failure, and so is any line the page shows that the
//! binary did not print. The failure names the page's line.
//!
//! **Control:** put one of the old notes back into the block (after `create-file hello.txt`): the test fails and names *note: the message is validated but not stored …*.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;

const PAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/landing/index.html");

/// The text of the page's terminal block: tags removed, the four entities the block uses decoded.
fn terminal_block(page: &str) -> String {
    let start = page
        .find("<pre class=\"term\"><code>")
        .expect("the page has a terminal block")
        + "<pre class=\"term\"><code>".len();
    let end = start + page[start..].find("</code></pre>").expect("the block ends");
    let mut text = String::new();
    let mut in_tag = false;
    for ch in page[start..end].chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if in_tag => {}
            _ => text.push(ch),
        }
    }
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

/// The words of a shown command, as a shell reads one line with double quotes.
fn words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut any = false;
    for ch in command.chars() {
        match ch {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            ' ' if !quoted => {
                if any || !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                    any = false;
                }
            }
            _ => current.push(ch),
        }
    }
    if any || !current.is_empty() {
        words.push(current);
    }
    words
}

/// A line with every id (twelve or more lowercase hex digits, with the `...` of a shortened one) and the repository path of `history repository:` masked.
fn masked(line: &str) -> String {
    if line.starts_with("history repository: ") {
        return "history repository: <path>".to_string();
    }
    let mut out = String::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let mut j = i;
        while j < chars.len() && (chars[j].is_ascii_digit() || ('a'..='f').contains(&chars[j])) {
            j += 1;
        }
        let at_word_start = i == 0 || !chars[i - 1].is_ascii_alphanumeric();
        if j - i >= 12 && at_word_start && (j == chars.len() || !chars[j].is_ascii_alphanumeric()) {
            out.push_str("<id>");
            i = j;
            if line[line.char_indices().nth(i).map_or(line.len(), |(b, _)| b)..].starts_with("...")
            {
                i += 3;
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

#[test]
fn every_line_the_front_page_shows_is_what_prikk_prints() {
    let page = std::fs::read_to_string(PAGE).expect("read docs/landing/index.html");
    let block = terminal_block(&page);

    let repo = support::unique_repo("front-page");
    support::ok(
        &support::prikk(&repo).args(["setup", "."]).output().unwrap(),
        "setup",
    );
    std::fs::write(repo.join("hello.txt"), "hello\n").unwrap();

    // The block: `$ command` lines, each followed by the lines it shows.
    let mut session: Vec<(String, Vec<(usize, String)>)> = Vec::new();
    for (number, line) in block.lines().enumerate() {
        if let Some(command) = line.strip_prefix("$ ") {
            session.push((command.to_string(), Vec::new()));
        } else {
            session
                .last_mut()
                .expect("the block starts with a command")
                .1
                .push((number + 1, line.to_string()));
        }
    }
    assert!(!session.is_empty(), "the block shows no command");

    for (command, shown) in &session {
        let words = words(command);
        assert_eq!(words[0], "prikk", "{command}");
        let out = support::prikk(&repo).args(&words[1..]).output().unwrap();
        support::ok(&out, command);
        let real: Vec<String> = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
        .lines()
        .map(masked)
        .collect();

        let mut at = 0;
        let mut skipping = false;
        for (number, line) in shown {
            if line.trim() == "…" {
                skipping = true;
                continue;
            }
            let want = masked(line);
            if skipping {
                match real[at..].iter().position(|got| *got == want) {
                    Some(found) => at += found + 1,
                    None => panic!(
                        "page line {number} of the terminal block (after `{command}`): `{line}` is not printed after the line left out by `…`\n  printed: {real:#?}"
                    ),
                }
                skipping = false;
            } else {
                match real.get(at) {
                    Some(got) if *got == want => at += 1,
                    got => panic!(
                        "page line {number} of the terminal block (after `{command}`): `{line}`\n  prikk prints: {}\n  (every line the page leaves out is marked `…` on a line of its own)",
                        got.map_or("no more lines".to_string(), |got| format!("`{got}`"))
                    ),
                }
            }
        }
        if !skipping && at < real.len() {
            panic!(
                "after `{command}` prikk prints {} more line(s) the page does not show and does not mark `…`: first, `{}`",
                real.len() - at,
                real[at]
            );
        }
    }
}

/// The two notes that were false are not on the page, in any words (a test of what the page must not say again, beside the one of what it shows).
#[test]
fn the_two_old_notes_are_not_on_the_page() {
    let page = std::fs::read_to_string(PAGE).expect("read docs/landing/index.html");
    for gone in [
        "validated but not stored",
        "later increment",
        "persisting it is a later",
    ] {
        assert!(!page.contains(gone), "the page says `{gone}`");
    }
}
