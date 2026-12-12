//! Quote- and subshell-aware shell lexical helpers (pure Rust, UTF-8 safe).

/// Tracks single quotes, double quotes, backslash escapes, and `$(...)` subshell frames.
#[derive(Default)]
pub struct QuoteState {
    pub in_single: bool,
    pub in_double: bool,
    pub escaped: bool,
    subshells: Vec<(bool, bool, usize)>,
}

impl QuoteState {
    pub fn is_unquoted(&self) -> bool {
        !self.in_single && !self.in_double
    }

    /// Advance one byte (or two for `$(`). Returns `(consumed_meta, next_index)`.
    pub fn step(&mut self, bytes: &[u8], i: usize) -> (bool, usize) {
        let b = bytes[i];
        if self.escaped {
            self.escaped = false;
            return (true, i + 1);
        }
        if b == b'\\' && !self.in_single {
            self.escaped = true;
            return (true, i + 1);
        }
        if b == b'\'' && !self.in_double {
            self.in_single = !self.in_single;
            return (true, i + 1);
        }
        if b == b'"' && !self.in_single {
            self.in_double = !self.in_double;
            return (true, i + 1);
        }
        if !self.in_single && b == b'$' && bytes.get(i + 1) == Some(&b'(') {
            self.subshells.push((self.in_single, self.in_double, 0));
            self.in_single = false;
            self.in_double = false;
            return (true, i + 2);
        }
        if self.is_unquoted() && !self.subshells.is_empty() {
            return self.step_subshell_paren(b, i);
        }
        (false, i + 1)
    }

    fn step_subshell_paren(&mut self, b: u8, i: usize) -> (bool, usize) {
        if b == b'(' {
            if let Some(top) = self.subshells.last_mut() {
                top.2 += 1;
            }
            return (true, i + 1);
        }
        if b == b')' {
            if let Some(top) = self.subshells.last_mut() {
                if top.2 > 0 {
                    top.2 -= 1;
                    return (true, i + 1);
                }
            }
            if let Some((s, d, _)) = self.subshells.pop() {
                self.in_single = s;
                self.in_double = d;
            }
            return (true, i + 1);
        }
        (false, i + 1)
    }
}

pub fn is_var_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b.is_ascii_digit()
}

pub fn is_var_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_comment_boundary(bytes: &[u8], idx: usize) -> bool {
    idx == 0 || bytes[idx - 1].is_ascii_whitespace() || bytes[idx - 1] == b';'
}

/// Strip `# ...` comments outside quotes, returning the code prefix of a line.
pub fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut qs = QuoteState::default();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        let (meta, next) = qs.step(bytes, i);
        if !meta && b == b'#' && qs.is_unquoted() && is_comment_boundary(bytes, i) {
            return &line[..i];
        }
        i = next;
    }
    line
}

fn match_var_expansion(bytes: &[u8], start: usize) -> Option<usize> {
    let next = *bytes.get(start + 1)?;
    if next == b'{' {
        let mut j = start + 2;
        while j < bytes.len() && bytes[j] != b'}' {
            j += 1;
        }
        return (j < bytes.len()).then_some(j + 1);
    }
    if is_var_start(next) {
        let mut j = start + 2;
        while j < bytes.len() && is_var_cont(bytes[j]) {
            j += 1;
        }
        return Some(j);
    }
    None
}

/// Find spans `(start, end)` of unquoted `$VAR` or `${VAR...}` expansions in `code`.
pub fn find_unquoted_vars(code: &str) -> Vec<(usize, usize)> {
    let bytes = code.as_bytes();
    let mut spans = Vec::new();
    let mut qs = QuoteState::default();
    let mut i = 0;

    while i < bytes.len() {
        let b = bytes[i];
        let (meta, next) = qs.step(bytes, i);
        if !meta && b == b'$' && qs.is_unquoted() {
            if let Some(end) = match_var_expansion(bytes, i) {
                spans.push((i, end));
                i = end;
                continue;
            }
        }
        i = next;
    }
    spans
}

/// Split `code` into tokens separated by unquoted ASCII whitespace (preserving quoted strings).
pub fn split_shell_tokens(code: &str) -> Vec<&str> {
    let bytes = code.as_bytes();
    let mut tokens = Vec::new();
    let mut qs = QuoteState::default();
    let mut start: Option<usize> = None;
    let mut i = 0;

    while i < bytes.len() {
        let b = bytes[i];
        let (meta, next) = qs.step(bytes, i);
        let is_sep = !meta && qs.is_unquoted() && b.is_ascii_whitespace();
        if is_sep {
            if let Some(s) = start.take() {
                tokens.push(&code[s..i]);
            }
        } else if start.is_none() {
            start = Some(i);
        }
        i = next;
    }
    if let Some(s) = start {
        tokens.push(&code[s..]);
    }
    tokens
}

/// Split `code` on unquoted command separators (`;`, `|`, `&`), keeping `(segment, separator)`.
pub fn split_shell_segments(code: &str) -> Vec<(&str, &str)> {
    let bytes = code.as_bytes();
    let mut out = Vec::new();
    let mut qs = QuoteState::default();
    let mut seg_start = 0;
    let mut i = 0;

    while i < bytes.len() {
        let b = bytes[i];
        let (meta, next) = qs.step(bytes, i);
        if !meta && qs.is_unquoted() && matches!(b, b';' | b'|' | b'&') {
            let sep_end = if bytes.get(i + 1) == Some(&b) && b != b';' {
                i + 2
            } else {
                i + 1
            };
            out.push((&code[seg_start..i], &code[i..sep_end]));
            seg_start = sep_end;
            i = sep_end;
            continue;
        }
        i = next;
    }
    out.push((&code[seg_start..], ""));
    out
}

/// True iff `s` contains a `$` expansion outside single quotes.
pub fn has_active_dollar(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut qs = QuoteState::default();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        let was_single = qs.in_single;
        let was_escaped = qs.escaped;
        let (_meta, next) = qs.step(bytes, i);
        if !was_single && !was_escaped && b == b'$' {
            return true;
        }
        i = next;
    }
    false
}

/// True iff `code` contains `$RANDOM` or `${RANDOM}` outside single quotes.
pub fn has_active_random(code: &str) -> bool {
    let bytes = code.as_bytes();
    let mut qs = QuoteState::default();
    let mut i = 0;
    while i < bytes.len() {
        let was_single = qs.in_single;
        let was_escaped = qs.escaped;
        let (_meta, next) = qs.step(bytes, i);
        if !was_single && !was_escaped && bytes[i] == b'$' {
            let tail = &code[i..];
            if tail.starts_with("${RANDOM}") || starts_with_random_var(tail) {
                return true;
            }
        }
        i = next;
    }
    false
}

fn starts_with_random_var(tail: &str) -> bool {
    let Some(after) = tail.strip_prefix("$RANDOM") else {
        return false;
    };
    after.as_bytes().first().is_none_or(|&b| !is_var_cont(b))
}

/// Replace `$RANDOM` and `${RANDOM}` with `0` only outside single quotes.
pub fn replace_active_random(code: &str) -> String {
    let bytes = code.as_bytes();
    let mut out = String::with_capacity(code.len());
    let mut qs = QuoteState::default();
    let mut i = 0;
    let mut last = 0;

    while i < bytes.len() {
        let was_single = qs.in_single;
        let was_escaped = qs.escaped;
        let (_meta, next) = qs.step(bytes, i);
        if !was_single && !was_escaped && bytes[i] == b'$' {
            let tail = &code[i..];
            if tail.starts_with("${RANDOM}") {
                out.push_str(&code[last..i]);
                out.push('0');
                i += "${RANDOM}".len();
                last = i;
                continue;
            }
            if starts_with_random_var(tail) {
                out.push_str(&code[last..i]);
                out.push('0');
                i += "$RANDOM".len();
                last = i;
                continue;
            }
        }
        i = next;
    }
    out.push_str(&code[last..]);
    out
}

/// Find the matching closing `)` for a `$(` starting at `open_dollar` (quote- and nesting-aware).
pub fn find_matching_subshell_end(code: &str, open_dollar: usize) -> Option<usize> {
    let bytes = code.as_bytes();
    if bytes.get(open_dollar) != Some(&b'$') || bytes.get(open_dollar + 1) != Some(&b'(') {
        return None;
    }
    let mut qs = QuoteState::default();
    let (_, mut i) = qs.step(bytes, open_dollar);
    while i < bytes.len() {
        let (_, next) = qs.step(bytes, i);
        i = next;
        if qs.subshells.is_empty() {
            return Some(i);
        }
    }
    None
}

#[cfg(test)]
mod lexer_span_segment_pins {
    use super::*;

    #[test]
    fn find_unquoted_vars_skips_quoted_and_keeps_subshell_vars() {
        let code = r#"cp $A "$B" ${C}x '$D' $1-"#;
        assert_eq!(find_unquoted_vars(code), vec![(3, 5), (11, 15), (22, 24)]);
        assert_eq!(find_unquoted_vars("$(echo $X)"), vec![(7, 9)]);
        assert_eq!(find_unquoted_vars("$"), Vec::<(usize, usize)>::new());
        assert_eq!(find_unquoted_vars("a$"), Vec::<(usize, usize)>::new());
    }

    #[test]
    fn split_shell_segments_pins_separators_and_empty_segments() {
        assert_eq!(
            split_shell_segments("a && b;c|d"),
            vec![("a ", "&&"), (" b", ";"), ("c", "|"), ("d", "")]
        );
        assert_eq!(
            split_shell_segments("a;;b"),
            vec![("a", ";"), ("", ";"), ("b", "")]
        );
        assert_eq!(
            split_shell_segments(r#"echo "a;b"; c"#),
            vec![(r#"echo "a;b""#, ";"), (" c", "")]
        );
    }
}

#[cfg(test)]
mod split_shell_tokens_quote_escape_pins {
    use super::*;

    #[test]
    fn split_shell_tokens_keeps_quoted_runs_whole() {
        assert_eq!(
            split_shell_tokens(r#"rm "a b" 'c d' e"#),
            vec!["rm", "\"a b\"", "'c d'", "e"]
        );
    }

    #[test]
    fn split_shell_tokens_escaped_space_does_not_separate() {
        assert_eq!(split_shell_tokens(r"a\ b c"), vec![r"a\ b", "c"]);
    }

    #[test]
    fn split_shell_tokens_trims_outer_whitespace() {
        assert_eq!(split_shell_tokens("  x  "), vec!["x"]);
    }
}
