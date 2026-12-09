//! POSIX-subset shell parser supporting quoting, env vars, redirections,
//! pipelines (`|`), chains (`;`, `&&`, `||`), `while true`, subshells, and function definitions.

/// List connector operator between pipelines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChainOp {
    Seq,
    And,
    Or,
}

/// Redirection target for stdin/stdout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Redir {
    pub stdin_file: Option<String>,
    pub stdout_file: Option<(String, bool)>,
}

/// A single simple command in a pipeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimpleCommand {
    pub assigns: Vec<(String, String)>,
    pub words: Vec<String>,
    pub redir: Redir,
    pub is_subshell: bool,
    pub subshell_body: Option<String>,
}

/// A pipeline of one or more commands (`cmd1 | cmd2 | ...`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pipeline {
    pub stages: Vec<SimpleCommand>,
    pub background: bool,
}

/// Top-level parsed shell statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stmt {
    Pipeline(Pipeline),
    WhileTrue(Vec<Stmt>),
    FuncDef { name: String, body: String },
    Chain(Vec<(Option<ChainOp>, Stmt)>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Word(String),
    /// The digits right before a redirection, as in `2>`.
    Fd,
    Pipe,
    Semi,
    AndIf,
    OrIf,
    Amp,
    Gt,
    DblGt,
    Lt,
}

fn scan_operator(bytes: &[u8], i: &mut usize) -> Option<Tok> {
    let first = bytes[*i];
    if bytes.get(*i + 1) == Some(&first) {
        if let Some(tok) = doubled_operator(first) {
            *i += 2;
            return Some(tok);
        }
    }
    let tok = single_operator(first)?;
    *i += 1;
    Some(tok)
}

fn doubled_operator(byte: u8) -> Option<Tok> {
    match byte {
        b'|' => Some(Tok::OrIf),
        b'&' => Some(Tok::AndIf),
        b'>' => Some(Tok::DblGt),
        _ => None,
    }
}

fn single_operator(byte: u8) -> Option<Tok> {
    match byte {
        b'|' => Some(Tok::Pipe),
        b'&' => Some(Tok::Amp),
        b';' => Some(Tok::Semi),
        _ => redirect_operator(byte),
    }
}

fn redirect_operator(byte: u8) -> Option<Tok> {
    match byte {
        b'>' => Some(Tok::Gt),
        b'<' => Some(Tok::Lt),
        _ => None,
    }
}

fn scan_subshell(input: &str, bytes: &[u8], i: &mut usize) -> Tok {
    let start = *i;
    let mut depth = 0usize;
    while *i < bytes.len() {
        if bytes[*i] == b'(' {
            depth += 1;
        } else if bytes[*i] == b')' {
            depth -= 1;
            if depth == 0 {
                *i += 1;
                break;
            }
        }
        *i += 1;
    }
    Tok::Word(input[start..*i].to_string())
}

/// Push the whole char at byte `i`, which is always a char boundary, and step past it.
pub(crate) fn push_char(input: &str, i: &mut usize, word: &mut String) {
    let c = input[*i..].chars().next().unwrap_or_default();
    word.push(c);
    *i += c.len_utf8();
}

fn scan_single_quoted(input: &str, i: &mut usize, word: &mut String) {
    let bytes = input.as_bytes();
    word.push('\x01');
    *i += 1;
    while *i < bytes.len() && bytes[*i] != b'\'' {
        push_char(input, i, word);
    }
    if *i < bytes.len() {
        *i += 1;
    }
    word.push('\x01');
}

fn scan_double_quoted(input: &str, i: &mut usize, word: &mut String) {
    let bytes = input.as_bytes();
    *i += 1;
    while *i < bytes.len() && bytes[*i] != b'"' {
        if bytes[*i] == b'\\' && *i + 1 < bytes.len() {
            *i += 1;
        }
        push_char(input, i, word);
    }
    if *i < bytes.len() {
        *i += 1;
    }
}

fn is_tok_delim(c: u8) -> bool {
    matches!(
        c,
        b' ' | b'\t' | b'\r' | b'\n' | b'|' | b'&' | b';' | b'>' | b'<'
    )
}

fn scan_word(input: &str, i: &mut usize) -> Tok {
    let bytes = input.as_bytes();
    let start = *i;
    let mut word = String::new();
    while *i < bytes.len() && !is_tok_delim(bytes[*i]) {
        match bytes[*i] {
            b'\'' => scan_single_quoted(input, i, &mut word),
            b'"' => scan_double_quoted(input, i, &mut word),
            _ => push_char(input, i, &mut word),
        }
    }
    let all_digits = input[start..*i].bytes().all(|b| b.is_ascii_digit());
    if all_digits && matches!(bytes.get(*i), Some(b'>' | b'<')) {
        return Tok::Fd;
    }
    Tok::Word(word)
}

fn tokenize(input: &str) -> Vec<Tok> {
    let bytes = input.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
        } else if b == b'#' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if let Some(tok) = scan_operator(bytes, &mut i) {
            out.push(tok);
        } else if b == b'(' {
            out.push(scan_subshell(input, bytes, &mut i));
        } else {
            out.push(scan_word(input, &mut i));
        }
    }
    out
}

type ChainSegment = (Option<ChainOp>, Vec<Tok>);

fn split_chain_segments(tokens: Vec<Tok>) -> Result<Vec<ChainSegment>, String> {
    let mut segments: Vec<ChainSegment> = Vec::new();
    let mut cur_op: Option<ChainOp> = None;
    let mut cur_toks: Vec<Tok> = Vec::new();

    for tok in tokens {
        let Some((op, text)) = chain_operator(&tok) else {
            cur_toks.push(tok);
            continue;
        };
        if !cur_toks.is_empty() {
            segments.push((cur_op.replace(op), std::mem::take(&mut cur_toks)));
        } else if text != ";" {
            return Err(format!("syntax error near '{text}'"));
        }
    }
    if !cur_toks.is_empty() {
        segments.push((cur_op, cur_toks));
    }
    Ok(segments)
}

fn chain_operator(tok: &Tok) -> Option<(ChainOp, &'static str)> {
    match tok {
        Tok::Semi => Some((ChainOp::Seq, ";")),
        Tok::AndIf => Some((ChainOp::And, "&&")),
        Tok::OrIf => Some((ChainOp::Or, "||")),
        _ => None,
    }
}

fn parse_chain_segments(segments: Vec<ChainSegment>) -> Result<Stmt, String> {
    if segments.len() == 1 {
        return Ok(Stmt::Pipeline(parse_pipeline(&segments[0].1)?));
    }
    let mut chain = Vec::with_capacity(segments.len());
    for (op, seg) in segments {
        chain.push((op, Stmt::Pipeline(parse_pipeline(&seg)?)));
    }
    Ok(Stmt::Chain(chain))
}

/// Parse a POSIX-subset command line into a `Stmt`.
pub fn parse_line(input: &str) -> Result<Option<Stmt>, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return Ok(None);
    }
    if let Some((func_stmt, rest)) = try_parse_func_def(trimmed) {
        if rest.is_empty() {
            return Ok(Some(func_stmt));
        }
        let mut items = vec![(None, func_stmt)];
        if let Some(tail) = parse_line(rest)? {
            items.push((Some(ChainOp::Seq), tail));
        }
        return Ok(Some(Stmt::Chain(items)));
    }
    if let Some(body_str) = try_parse_while_true(trimmed) {
        let body_stmts: Vec<Stmt> = parse_line(body_str)?.into_iter().collect();
        return Ok(Some(Stmt::WhileTrue(body_stmts)));
    }
    let segments = split_chain_segments(tokenize(trimmed))?;
    Ok(Some(parse_chain_segments(segments)?))
}

fn try_parse_func_def(s: &str) -> Option<(Stmt, &str)> {
    let paren = s.find("()")?;
    let name = s[..paren].trim();
    if name.is_empty() || name.contains(char::is_whitespace) {
        return None;
    }
    let after = s[paren + 2..].trim_start();
    let open = after.strip_prefix('{')?;
    let close_idx = open.find('}')?;
    let body = open[..close_idx].trim().to_string();
    let rest = open[close_idx + 1..].trim().trim_start_matches(';').trim();
    Some((
        Stmt::FuncDef {
            name: name.to_string(),
            body,
        },
        rest,
    ))
}

fn try_parse_while_true(s: &str) -> Option<&str> {
    let after = s.strip_prefix("while")?.trim_start();
    let after = after.strip_prefix("true")?.trim_start();
    let after = after.strip_prefix(';')?.trim_start();
    let after = after.strip_prefix("do")?.trim_start();
    let body = after
        .strip_suffix("done")?
        .trim()
        .trim_end_matches(';')
        .trim();
    Some(body)
}

fn parse_pipeline(tokens: &[Tok]) -> Result<Pipeline, String> {
    let (slice, background) = if matches!(tokens.last(), Some(Tok::Amp)) {
        (&tokens[..tokens.len() - 1], true)
    } else {
        (tokens, false)
    };
    if slice.is_empty() {
        return Err("empty pipeline".to_string());
    }

    let mut stages = Vec::new();
    let mut cur: Vec<&Tok> = Vec::new();
    for tok in slice {
        if matches!(tok, Tok::Pipe) {
            if cur.is_empty() {
                return Err("syntax error near '|'".to_string());
            }
            stages.push(parse_simple(&cur)?);
            cur.clear();
        } else {
            cur.push(tok);
        }
    }
    if cur.is_empty() {
        return Err("syntax error near trailing '|'".to_string());
    }
    stages.push(parse_simple(&cur)?);
    check_redirects(&stages)?;
    Ok(Pipeline { stages, background })
}

/// Refuse the redirections the kernel would not apply: a subshell stands alone and may redirect
/// only its output, and a pipeline's output is the last command's.
fn check_redirects(stages: &[SimpleCommand]) -> Result<(), String> {
    let alone = stages.len() == 1;
    if stages
        .iter()
        .any(|s| s.is_subshell && !(alone && s.redir.stdin_file.is_none()))
    {
        return Err("'|' and '<' are not supported with ( )".to_string());
    }
    let before_last = &stages[..stages.len() - 1];
    if before_last.iter().any(|s| s.redir.stdout_file.is_some()) {
        return Err("'>' is only supported on the last command of a pipeline".to_string());
    }
    Ok(())
}

fn parse_simple_word(
    w: &str,
    assigns: &mut Vec<(String, String)>,
    words: &mut Vec<String>,
) -> Option<String> {
    if words.is_empty() && w.starts_with('(') && w.ends_with(')') && w.len() >= 2 {
        return Some(w[1..w.len() - 1].trim().to_string());
    }
    if words.is_empty() && is_assignment(w) {
        let (k, v) = w.split_once('=').unwrap_or((w, ""));
        assigns.push((k.to_string(), v.to_string()));
    } else {
        words.push(w.to_string());
    }
    None
}

fn parse_simple(tokens: &[&Tok]) -> Result<SimpleCommand, String> {
    let mut cmd = SimpleCommand {
        assigns: Vec::new(),
        words: Vec::new(),
        redir: Redir {
            stdin_file: None,
            stdout_file: None,
        },
        is_subshell: false,
        subshell_body: None,
    };

    let mut i = 0;
    while i < tokens.len() {
        if parse_redirect(tokens[i], tokens.get(i + 1), &mut cmd.redir)? {
            i += 2;
            continue;
        }
        let w = command_word(tokens[i])?;
        if cmd.is_subshell {
            return Err("syntax error: unexpected word after ')'".to_string());
        }
        cmd.subshell_body = parse_simple_word(w, &mut cmd.assigns, &mut cmd.words);
        cmd.is_subshell = cmd.subshell_body.is_some();
        i += 1;
    }
    Ok(cmd)
}

fn command_word(tok: &Tok) -> Result<&str, String> {
    match tok {
        Tok::Word(w) => Ok(w),
        Tok::Fd => Err("file descriptor redirections like '2>' are not supported".to_string()),
        _ => Err("unexpected operator in command".to_string()),
    }
}

/// Record the redirection `tok` starts, if it is one, and say whether it was.
fn parse_redirect(tok: &Tok, next: Option<&&Tok>, redir: &mut Redir) -> Result<bool, String> {
    match tok {
        Tok::Gt | Tok::DblGt => {
            let target = redirect_target(next, "redirection")?;
            redir.stdout_file = Some((target, matches!(tok, Tok::DblGt)));
            Ok(true)
        }
        Tok::Lt => {
            redir.stdin_file = Some(redirect_target(next, "input redirection")?);
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn redirect_target(tok: Option<&&Tok>, kind: &str) -> Result<String, String> {
    match tok {
        Some(Tok::Word(target)) => Ok(target.clone()),
        _ => Err(format!("missing {kind} target")),
    }
}

fn is_assignment(word: &str) -> bool {
    if word.contains('\x01') {
        return false;
    }
    if let Some((k, _)) = word.split_once('=') {
        !k.is_empty()
            && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && !k.as_bytes()[0].is_ascii_digit()
    } else {
        false
    }
}
