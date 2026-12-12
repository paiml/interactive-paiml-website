//! Allocation-light pure-Rust Markdown AST parser for inline Colab text cells.
//! Headings are clamped to `h3`..=`h6` so they never violate the page `h1 -> h2` outline.
//! Only `https://` links are permitted; rendered via DOM `createElement` (zero `innerHTML`).

/// Inline span inside a Markdown block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MdSpan {
    Text(String),
    Strong(String),
    Code(String),
    Link { label: String, href: String },
}

/// Block-level Markdown element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MdBlock {
    Heading { level: u8, spans: Vec<MdSpan> },
    Paragraph(Vec<MdSpan>),
    BulletList(Vec<Vec<MdSpan>>),
}

/// Parse Markdown source into clamped blocks (`h3`..=`h6`, paragraphs, bullet lists).
pub fn parse_markdown(src: &str) -> Vec<MdBlock> {
    let mut blocks = Vec::new();
    let mut para_lines: Vec<&str> = Vec::new();
    let mut list_items: Vec<Vec<MdSpan>> = Vec::new();

    for raw_line in src.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            flush_para(&mut para_lines, &mut blocks);
            flush_list(&mut list_items, &mut blocks);
            continue;
        }
        if let Some((level, rest)) = parse_heading_line(line) {
            flush_para(&mut para_lines, &mut blocks);
            flush_list(&mut list_items, &mut blocks);
            blocks.push(MdBlock::Heading {
                level,
                spans: parse_inline(rest),
            });
            continue;
        }
        if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            flush_para(&mut para_lines, &mut blocks);
            list_items.push(parse_inline(item.trim()));
            continue;
        }
        flush_list(&mut list_items, &mut blocks);
        para_lines.push(line);
    }
    flush_para(&mut para_lines, &mut blocks);
    flush_list(&mut list_items, &mut blocks);
    blocks
}

fn flush_para(lines: &mut Vec<&str>, blocks: &mut Vec<MdBlock>) {
    if !lines.is_empty() {
        let mut joined = String::new();
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                joined.push(' ');
            }
            joined.push_str(line);
        }
        blocks.push(MdBlock::Paragraph(parse_inline(&joined)));
        lines.clear();
    }
}

fn flush_list(items: &mut Vec<Vec<MdSpan>>, blocks: &mut Vec<MdBlock>) {
    if !items.is_empty() {
        blocks.push(MdBlock::BulletList(std::mem::take(items)));
    }
}

pub(crate) fn parse_heading_line(line: &str) -> Option<(u8, &str)> {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if hashes == 0 {
        return None;
    }
    let rest = line.get(hashes..)?.strip_prefix(' ')?.trim();
    if rest.is_empty() {
        return None;
    }
    // Clamp # -> h3, ## -> h4, ### -> h5, ####+ -> h6 (strictly under cell h2/h3)
    let level = hashes.min(4) as u8 + 2;
    Some((level, rest))
}

fn push_text(spans: &mut Vec<MdSpan>, buf: &mut String) {
    if !buf.is_empty() {
        spans.push(MdSpan::Text(std::mem::take(buf)));
    }
}

fn find_sub(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn try_parse_delimited<'a>(s: &'a str, delim: &str) -> Option<(&'a str, &'a str)> {
    let rest = s.strip_prefix(delim)?;
    let end = find_sub(rest.as_bytes(), delim.as_bytes())?;
    let inner = rest.get(..end)?;
    if inner.is_empty() {
        return None;
    }
    Some((inner, rest.get(end + delim.len()..)?))
}

fn try_parse_link(s: &str) -> Option<(&str, &str, &str)> {
    let rest = s.strip_prefix('[')?;
    let close_br = find_sub(rest.as_bytes(), b"](")?;
    let label = rest.get(..close_br)?;
    let after = rest.get(close_br + 2..)?;
    let close_paren = after.as_bytes().iter().position(|&b| b == b')')?;
    let href = after.get(..close_paren)?.trim();
    if label.is_empty() || !href.starts_with("https://") {
        return None;
    }
    Some((label, href, after.get(close_paren + 1..)?))
}

/// The span starting at byte `i` of `s`, as `(tag, href, text, end)`, for the DOM renderer.
///
/// This path and its helpers use byte search and `get`, never `str` indexing or
/// `str::find`, which would link kilobytes of panic formatting into every WASM pack.
pub fn match_span(s: &str, i: usize) -> Option<(&'static str, &str, &str, usize)> {
    let at = s.get(i..)?;
    let (tag, href, text, rest) = if let Some((inner, rest)) = try_parse_delimited(at, "**") {
        ("strong", "", inner, rest)
    } else if let Some((inner, rest)) = try_parse_delimited(at, "`") {
        ("code", "", inner, rest)
    } else {
        let (label, href, rest) = try_parse_link(at)?;
        ("a", href, label, rest)
    };
    Some((tag, href, text, s.len() - rest.len()))
}

/// Parse inline Markdown spans: `**bold**`, `` `code` ``, and safe `[label](https://...)`.
pub fn parse_inline(mut s: &str) -> Vec<MdSpan> {
    let mut spans = Vec::new();
    let mut text = String::new();
    while !s.is_empty() {
        if let Some((inner, rest)) = try_parse_delimited(s, "**") {
            push_text(&mut spans, &mut text);
            spans.push(MdSpan::Strong(inner.to_string()));
            s = rest;
        } else if let Some((inner, rest)) = try_parse_delimited(s, "`") {
            push_text(&mut spans, &mut text);
            spans.push(MdSpan::Code(inner.to_string()));
            s = rest;
        } else if let Some((label, href, rest)) = try_parse_link(s) {
            push_text(&mut spans, &mut text);
            spans.push(MdSpan::Link {
                label: label.to_string(),
                href: href.to_string(),
            });
            s = rest;
        } else {
            let ch = s.chars().next().unwrap_or(' ');
            text.push(ch);
            s = &s[ch.len_utf8()..];
        }
    }
    push_text(&mut spans, &mut text);
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_span_returns_tag_href_text_and_end_offset() {
        let s = "é **b** `c` [d](https://e.io) f";
        assert_eq!(match_span(s, 3), Some(("strong", "", "b", 8)));
        assert_eq!(match_span(s, 9), Some(("code", "", "c", 12)));
        assert_eq!(
            match_span(s, 13),
            Some(("a", "https://e.io", "d", s.len() - 2))
        );
    }

    #[test]
    fn match_span_rejects_text_open_empty_and_unsafe_spans() {
        for s in [
            "plain",
            "**open",
            "****",
            "`open",
            "``",
            "[a]",
            "[a](https://e",
            "[](https://e.io)",
            "[a](http://e.io)",
            "[a](javascript:x)",
        ] {
            assert_eq!(match_span(s, 0), None, "{s}");
        }
        // Inside a multi-byte character, and past the end.
        assert_eq!(match_span("é", 1), None);
        assert_eq!(match_span("a", 9), None);
    }

    #[test]
    fn heading_level_stays_clamped_for_very_long_hash_runs() {
        let line = format!("{} t", "#".repeat(256));
        assert_eq!(parse_heading_line(&line), Some((6, "t")));
    }

    #[test]
    fn parses_clamped_headings_lists_bold_code_and_https_links() {
        let src = "# Top\n#### Deep\n##### Deeper\n\nHello **world** with `x = 1` and [Docs](https://paiml.com) plus [bad](javascript:alert(1)).\nSecond line.\n\n- Item `a`\n* Item **b**\n\n###   \n#nospace\n**** ``";
        assert_eq!(parse_heading_line("###   "), None);
        let blocks = parse_markdown(src);
        assert_eq!(
            blocks[0],
            MdBlock::Heading {
                level: 3,
                spans: vec![MdSpan::Text("Top".into())],
            }
        );
        assert_eq!(
            blocks[1],
            MdBlock::Heading {
                level: 6,
                spans: vec![MdSpan::Text("Deep".into())],
            }
        );
        assert_eq!(
            blocks[2],
            MdBlock::Heading {
                level: 6,
                spans: vec![MdSpan::Text("Deeper".into())],
            }
        );
        assert!(matches!(
            &blocks[3],
            MdBlock::Paragraph(spans)
                if spans.contains(&MdSpan::Strong("world".into()))
                    && spans.contains(&MdSpan::Code("x = 1".into()))
                    && spans.contains(&MdSpan::Link {
                        label: "Docs".into(),
                        href: "https://paiml.com".into(),
                    })
                    && !spans.iter().any(|s| matches!(
                        s,
                        MdSpan::Link { href, .. } if href.starts_with("javascript:")
                    ))
        ));
        assert!(matches!(blocks[4], MdBlock::BulletList(ref items) if items.len() == 2));
        assert!(matches!(blocks[5], MdBlock::Paragraph(_)));
    }
}

#[cfg(test)]
mod ipw503_heading_dash_pins {
    use super::*;

    #[test]
    fn heading_levels_two_and_three_and_missing_space_pins() {
        assert_eq!(parse_heading_line("## Two"), Some((4, "Two")));
        assert_eq!(parse_heading_line("### Three"), Some((5, "Three")));
        assert_eq!(parse_heading_line("#nospace"), None);
        assert_eq!(parse_heading_line("#"), None);
    }

    #[test]
    fn dash_without_space_is_paragraph_not_bullet() {
        assert_eq!(
            parse_markdown("-item"),
            vec![MdBlock::Paragraph(vec![MdSpan::Text("-item".into())])]
        );
    }
}
