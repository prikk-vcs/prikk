//! One reading of a YAML mapping key, for every caller that must not miss one (0.63.0 Series 1c, 1d).
//!
//! A workflow line can hold a key in more ways than "starts the line": after `-`, after `{`, `[` or `,` inside a flow collection (on
//! one line or across several), quoted or not, with spaces before the colon. [`workflow_keys`] finds every one the way YAML reads it.
//! It is **allowed to over-match** (a false refusal is the safe side) and is not a YAML parser: it knows block and flow context,
//! quotes, comments and block scalars, and nothing else. A key is never found inside a quoted value, after a `#` comment, or in the
//! body of a block scalar (`|`, `>`).
//!
//! **The parse refuses what it does not model** (Series 1d). YAML gives a key spellings this finder does not decode or resolve: an
//! escape in a double-quoted key (`"\x72un"`), an explicit key (`? run`), an alias as a key (`*k : …`). Reading each one is a YAML
//! parser by instalments, and the next spelling would be the next hole, so a key in a governed workflow is plain, single-quoted, or
//! double-quoted with no backslash in it, and any other key position is `unsupported-yaml-key-form`: the workflow is refused whole.

/// The refusal for a key written in a form this finder does not model (see the module doc).
pub(crate) const UNSUPPORTED_KEY_FORM: &str = "unsupported-yaml-key-form";

/// Every mapping key the text holds, as `(0-based line, key)` in order. The key is unquoted and trimmed. **`Err` when any key is written in a form the finder does not
/// model**, every key and not only `run` and `shell`.
pub(crate) fn workflow_keys(text: &str) -> Result<Vec<(usize, String)>, &'static str> {
    let mut keys = Vec::new();
    let mut depth = 0_u32;
    let mut body_deeper_than: Option<usize> = None;
    for (at, line) in text.lines().enumerate() {
        if let Some(column) = body_deeper_than {
            if line.trim().is_empty() || indentation(line) > column {
                continue;
            }
        }
        let found = line_keys(line, &mut depth)?;
        keys.extend(found.keys.into_iter().map(|key| (at, key)));
        body_deeper_than = found.block_scalar_at;
    }
    Ok(keys)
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
            // `''` inside a single-quoted scalar is one quote, not the end.
            if quote == '\'' && chars.get(index) == Some(&'\'') {
                index += 1;
                continue;
            }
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
fn read_key(chars: &[char], at: usize, depth: u32) -> Result<Read, &'static str> {
    let colon_ends = |index: usize| depth > 0 || is_space(chars.get(index + 1));
    if matches!(chars.get(at), Some('"' | '\'')) {
        let end = after_quoted(chars, at);
        let colon = skip_space(chars, end);
        if chars.get(colon) == Some(&':') && colon_ends(colon) {
            let inner = chars.get(at + 1..end.saturating_sub(1)).unwrap_or_default();
            if chars.get(at) == Some(&'"') && inner.contains(&'\\') {
                return Err(UNSUPPORTED_KEY_FORM);
            }
            let name = if chars.get(at) == Some(&'\'') {
                unquoted(
                    &inner
                        .iter()
                        .collect::<String>()
                        .replace("''", "'")
                        .chars()
                        .collect::<Vec<_>>(),
                )
            } else {
                unquoted(inner)
            };
            return Ok(Read::Key {
                name,
                after: colon + 1,
            });
        }
        return Ok(Read::Scalar { next: end });
    }
    let mut index = at;
    while let Some(&character) = chars.get(index) {
        if character == ':' && colon_ends(index) {
            let name = chars.get(at..index).unwrap_or_default();
            return Ok(Read::Key {
                name: unquoted(name),
                after: index + 1,
            });
        }
        let flow_edge = matches!(character, ',' | '{' | '[' | '}' | ']');
        if (depth > 0 && flow_edge) || comment_at(chars, index) {
            break;
        }
        index += 1;
    }
    Ok(Read::Scalar { next: index })
}

/// An alias (`*name`) standing where a key may, followed by a colon: an alias as a key. A bare alias (`- *name`, `[*a, *b]`) is a value and is not this.
fn alias_key(chars: &[char], at: usize) -> bool {
    let mut end = at;
    while chars.get(end).is_some_and(|value| {
        !value.is_whitespace() && !matches!(value, ',' | '{' | '[' | '}' | ']')
    }) {
        end += 1;
    }
    let token_ends_in_colon = end > at + 1 && chars.get(end - 1) == Some(&':');
    token_ends_in_colon || chars.get(skip_space(chars, end)) == Some(&':')
}

/// The keys one line holds, given the flow depth the lines before it left open (and leaving the depth this one leaves).
fn line_keys(line: &str, depth: &mut u32) -> Result<LineKeys, &'static str> {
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
            return Ok(out);
        };
        if comment_at(&chars, at) {
            return Ok(out);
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
            '?' if is_space(chars.get(at + 1)) => return Err(UNSUPPORTED_KEY_FORM),
            '*' if alias_key(&chars, at) => return Err(UNSUPPORTED_KEY_FORM),
            _ => {}
        }
        let key_at = at;
        match read_key(&chars, at, *depth)? {
            Read::Scalar { next } => {
                if *depth == 0 {
                    return Ok(out);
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
            None => return Ok(out),
            _ if comment_at(&chars, at) => return Ok(out),
            Some('{' | '[') => {}
            Some('|' | '>') if *depth == 0 => {
                out.block_scalar_at = Some(key_at);
                return Ok(out);
            }
            Some('"' | '\'') => {
                at = after_quoted(&chars, at);
                if *depth == 0 {
                    return Ok(out);
                }
            }
            Some(_) if *depth == 0 => return Ok(out),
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
