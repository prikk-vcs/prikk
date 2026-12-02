//! One reading of a YAML mapping key, for every caller that must not miss one (0.63.0 Series 1c).
//!
//! A workflow line can hold a key in more ways than "starts the line": after `-`, after `{`, `[` or `,` inside a flow collection (on
//! one line or across several), quoted or not, with spaces before the colon. [`workflow_keys`] finds every one the way YAML reads it.
//! It is **allowed to over-match** (a false refusal is the safe side) and is not a YAML parser: it knows block and flow context,
//! quotes, comments and block scalars, and nothing else. A key is never found inside a quoted value, after a `#` comment, or in the
//! body of a block scalar (`|`, `>`).

/// Every mapping key the text holds, as `(0-based line, key)` in order. The key is unquoted and trimmed.
pub(crate) fn workflow_keys(text: &str) -> Vec<(usize, String)> {
    let mut keys = Vec::new();
    let mut depth = 0_u32;
    let mut body_deeper_than: Option<usize> = None;
    for (at, line) in text.lines().enumerate() {
        if let Some(column) = body_deeper_than {
            if line.trim().is_empty() || indentation(line) > column {
                continue;
            }
        }
        let found = line_keys(line, &mut depth);
        keys.extend(found.keys.into_iter().map(|key| (at, key)));
        body_deeper_than = found.block_scalar_at;
    }
    keys
}

#[derive(Default)]
struct LineKeys {
    keys: Vec<String>,
    /// The column of a key whose value is a block scalar: the lines below, indented deeper, are its text and hold no key.
    block_scalar_at: Option<usize>,
}

fn indentation(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn is_space(character: Option<&char>) -> bool {
    character.is_none_or(|value| value.is_whitespace())
}

fn skip_space(chars: &[char], mut at: usize) -> usize {
    while chars.get(at).is_some_and(|value| value.is_whitespace()) {
        at += 1;
    }
    at
}

/// The index after the quoted scalar that opens at `at`, or the end of the line when it does not close.
fn after_quoted(chars: &[char], at: usize) -> usize {
    let Some(&quote) = chars.get(at) else {
        return at;
    };
    let mut index = at + 1;
    while let Some(&character) = chars.get(index) {
        if quote == '"' && character == '\\' {
            index += 2;
            continue;
        }
        index += 1;
        if character == quote {
            return index;
        }
    }
    chars.len()
}

fn comment_at(chars: &[char], at: usize) -> bool {
    chars.get(at) == Some(&'#') && (at == 0 || is_space(chars.get(at - 1)))
}

fn unquoted(text: &[char]) -> String {
    text.iter()
        .collect::<String>()
        .trim()
        .trim_matches(['"', '\''])
        .trim()
        .to_owned()
}

enum Read {
    Key { name: String, after: usize },
    Scalar { next: usize },
}

/// Reads what stands where a key may: a key (quoted or not, spaces before its colon allowed), or a scalar that is not one.
fn read_key(chars: &[char], at: usize, depth: u32) -> Read {
    let colon_ends = |index: usize| depth > 0 || is_space(chars.get(index + 1));
    if matches!(chars.get(at), Some('"' | '\'')) {
        let end = after_quoted(chars, at);
        let colon = skip_space(chars, end);
        if chars.get(colon) == Some(&':') && colon_ends(colon) {
            let inner = chars.get(at + 1..end.saturating_sub(1)).unwrap_or_default();
            return Read::Key {
                name: unquoted(inner),
                after: colon + 1,
            };
        }
        return Read::Scalar { next: end };
    }
    let mut index = at;
    while let Some(&character) = chars.get(index) {
        if character == ':' && colon_ends(index) {
            let name = chars.get(at..index).unwrap_or_default();
            return Read::Key {
                name: unquoted(name),
                after: index + 1,
            };
        }
        let flow_edge = matches!(character, ',' | '{' | '[' | '}' | ']');
        if (depth > 0 && flow_edge) || comment_at(chars, index) {
            break;
        }
        index += 1;
    }
    Read::Scalar { next: index }
}

/// The keys one line holds, given the flow depth the lines before it left open (and leaving the depth this one leaves).
fn line_keys(line: &str, depth: &mut u32) -> LineKeys {
    let chars: Vec<char> = line.chars().collect();
    let mut out = LineKeys::default();
    let mut at = 0;
    if *depth == 0 {
        loop {
            at = skip_space(&chars, at);
            if chars.get(at) == Some(&'-') && is_space(chars.get(at + 1)) {
                at += 1;
            } else {
                break;
            }
        }
    }
    loop {
        at = skip_space(&chars, at);
        let Some(&first) = chars.get(at) else {
            return out;
        };
        if comment_at(&chars, at) {
            return out;
        }
        if matches!(first, '&' | '!') {
            while !is_space(chars.get(at)) {
                at += 1;
            }
            continue;
        }
        match first {
            '{' | '[' => {
                *depth += 1;
                at += 1;
                continue;
            }
            '}' | ']' => {
                *depth = depth.saturating_sub(1);
                at += 1;
                continue;
            }
            ',' => {
                at += 1;
                continue;
            }
            _ => {}
        }
        let key_at = at;
        match read_key(&chars, at, *depth) {
            Read::Scalar { next } => {
                if *depth == 0 {
                    return out;
                }
                at = next;
                continue;
            }
            Read::Key { name, after } => {
                out.keys.push(name);
                at = skip_space(&chars, after);
            }
        }
        while matches!(chars.get(at), Some('&' | '!')) {
            while !is_space(chars.get(at)) {
                at += 1;
            }
            at = skip_space(&chars, at);
        }
        match chars.get(at) {
            None => return out,
            _ if comment_at(&chars, at) => return out,
            Some('{' | '[') => {}
            Some('|' | '>') if *depth == 0 => {
                out.block_scalar_at = Some(key_at);
                return out;
            }
            Some('"' | '\'') => {
                at = after_quoted(&chars, at);
                if *depth == 0 {
                    return out;
                }
            }
            Some(_) if *depth == 0 => return out,
            Some(_) => at = end_of_plain(&chars, at),
        }
    }
}

/// The index of the flow delimiter (or comment, or end) that ends the plain scalar starting at `at`, inside a flow collection.
fn end_of_plain(chars: &[char], at: usize) -> usize {
    let mut index = at;
    while let Some(&character) = chars.get(index) {
        if matches!(character, ',' | '}' | ']') || comment_at(chars, index) {
            break;
        }
        index += 1;
    }
    index
}

#[cfg(test)]
mod tests;
