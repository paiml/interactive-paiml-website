//! Deterministic `.termtape` v1 binary encoder matching `aprender-term-sim-wasm`.

use crate::content::TerminalEntry;

const MAGIC: [u8; 5] = *b"TRMT\x01";
const COLS: u8 = 80;
const ROWS: u8 = 22;
const LOOP_PAUSE_MS: u16 = 1500;
const OP_PROMPT: u8 = 0;
const OP_LINE: u8 = 1;
const STYLE_DEFAULT: u8 = 0;
const STYLE_INFO: u8 = 1;
const STYLE_OK: u8 = 2;
const STYLE_ACCENT: u8 = 5;

fn parse_sha256_bytes(hex: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (slot, chunk) in out.iter_mut().zip(hex.as_bytes().as_chunks::<2>().0) {
        let hi = hex_nibble(chunk[0]);
        let lo = hex_nibble(chunk[1]);
        *slot = (hi << 4) | lo;
    }
    out
}

fn hex_nibble(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        _ => 0,
    }
}

fn line_style(line: &str) -> u8 {
    let trimmed = line.trim_start();
    if trimmed.starts_with('✓') || trimmed.starts_with("PASS") {
        STYLE_OK
    } else if trimmed.starts_with("Usage:") || trimmed.starts_with("Options:") {
        STYLE_INFO
    } else {
        STYLE_DEFAULT
    }
}

fn push_frame(out: &mut Vec<u8>, at_ms: u32, op: u8, style: u8, typing_ms: u16, text: &str) {
    let bytes = text.as_bytes();
    let len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
    out.extend_from_slice(&at_ms.to_le_bytes());
    out.push(op);
    out.push(style);
    out.extend_from_slice(&typing_ms.to_le_bytes());
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&bytes[..usize::from(len)]);
}

/// Encode a grounded [`TerminalEntry`] into a deterministic `.termtape` v1 payload.
pub fn encode_terminal_tape(t: &TerminalEntry) -> Vec<u8> {
    let lines: Vec<&str> = t.output.lines().take(18).collect();
    let frame_count = (lines.len() + 2) as u16;
    let sha = parse_sha256_bytes(&t.sha256);

    let mut out = Vec::with_capacity(64 + t.command.len() + t.output.len());
    out.extend_from_slice(&MAGIC);
    out.push(COLS);
    out.push(ROWS);
    out.extend_from_slice(&LOOP_PAUSE_MS.to_le_bytes());
    out.extend_from_slice(&sha);
    out.extend_from_slice(&frame_count.to_le_bytes());

    let prompt = format!("$ {}", t.command);
    push_frame(&mut out, 0, OP_PROMPT, STYLE_ACCENT, 22, &prompt);

    let mut cursor_ms: u32 = 550;
    for line in &lines {
        push_frame(&mut out, cursor_ms, OP_LINE, line_style(line), 0, line);
        cursor_ms = cursor_ms.saturating_add(140);
    }

    let short_sha: String = t.sha256.chars().take(12).collect();
    let footer = format!("[exit {} | sha256:{short_sha}]", t.exit_code);
    push_frame(&mut out, cursor_ms + 180, OP_LINE, STYLE_OK, 0, &footer);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::load;
    use std::path::Path;

    #[test]
    fn encodes_deterministic_v1_termtape_for_all_terminals() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        let c = load(&root).expect("content loads");
        for term in &c.terminals {
            let a = encode_terminal_tape(term);
            let b = encode_terminal_tape(term);
            assert_eq!(a, b);
            assert_eq!(&a[..5], b"TRMT\x01");
            assert_eq!(a[5], 80);
            assert_eq!(a[6], 22);
            assert!(a.len() > 43);
        }
        assert_eq!(hex_nibble(b'9'), 9);
        assert_eq!(hex_nibble(b'f'), 15);
        assert_eq!(hex_nibble(b'z'), 0);
        assert_eq!(line_style("✓ ok"), STYLE_OK);
        assert_eq!(line_style("Usage: apr"), STYLE_INFO);
        assert_eq!(line_style("plain"), STYLE_DEFAULT);
    }
}

#[cfg(test)]
mod termtape_cap_edge {
    use super::*;

    fn entry(output: String) -> TerminalEntry {
        TerminalEntry {
            slug: String::from("s"),
            title: String::from("t"),
            tool: String::from("apr"),
            command: String::from("apr --version"),
            exit_code: 0,
            sha256: "0123456789abcdef".repeat(4),
            output,
        }
    }

    fn numbered(count: usize) -> String {
        (0..count)
            .map(|idx| format!("l{idx}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn frame_count(output: String) -> u16 {
        let bytes = encode_terminal_tape(&entry(output));
        u16::from_le_bytes([bytes[41], bytes[42]])
    }

    #[test]
    fn line_cap_at_eighteen_lines() {
        assert_eq!(frame_count(numbered(18)), 20);
    }

    #[test]
    fn line_cap_one_under_and_one_over() {
        assert_eq!(frame_count(numbered(17)), 19);
        assert_eq!(frame_count(numbered(19)), 20);
    }

    #[test]
    fn footer_sha_keeps_exactly_twelve_chars() {
        let bytes = encode_terminal_tape(&entry(String::from("ok")));
        let text = String::from_utf8_lossy(&bytes).into_owned();
        assert!(text.contains("sha256:0123456789ab]"));
        assert!(!text.contains("sha256:0123456789abc"));
    }
}
