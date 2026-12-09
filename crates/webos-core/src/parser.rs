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
    /// The text inside `( )`.
    Subshell(String),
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
        b';' | b'\n' => Some(Tok::Semi),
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

fn scan_subshell(input: &str, i: &mut usize) -> Result<Tok, String> {
    let start = *i + 1;
    let mut depth = 0usize;
    for (at, byte) in input.bytes().enumerate().skip(*i) {
        match byte {
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            *i = at + 1;
            return Ok(Tok::Subshell(input[start..at].trim().to_string()));
        }
    }
    Err("syntax error: '(' is not closed".to_string())
}

/// Push the whole char at byte `i`, which is always a char boundary, and step past it.
pub(crate) fn push_char(input: &str, i: &mut usize, word: &mut String) {
    let c = input[*i..].chars().next().unwrap_or_default();
    word.push(c);
    *i += c.len_utf8();
}

/// Text between two `\x01` marks is literal: expansion and syntax leave it alone.
fn scan_single_quoted(input: &str, i: &mut usize, word: &mut String) -> Result<(), String> {
    let text = &input[*i + 1..];
    let len = text.find('\'').ok_or_else(|| unclosed('\''))?;
    word.push('\x01');
    word.push_str(&text[..len]);
    word.push('\x01');
    *i += len + 2;
    Ok(())
}

fn unclosed(quote: char) -> String {
    format!("syntax error: {quote} is not closed")
}

fn scan_double_quoted(input: &str, i: &mut usize, word: &mut String) -> Result<(), String> {
    let bytes = input.as_bytes();
    *i += 1;
    word.push_str("\x01\x01");
    while *bytes.get(*i).ok_or_else(|| unclosed('"'))? != b'"' {
        match bytes[*i] {
            b'\\' if matches!(bytes.get(*i + 1), Some(b'$' | b'"' | b'\\' | b'`')) => {
                scan_escape(input, i, word)?;
            }
            b'$' => scan_variable(input, i, word)?,
            b'`' => return Err(unsupported('`')),
            _ => push_char(input, i, word),
        }
    }
    *i += 1;
    Ok(())
}

fn scan_escape(input: &str, i: &mut usize, word: &mut String) -> Result<(), String> {
    *i += 1;
    if matches!(input.as_bytes().get(*i), None | Some(b'\n')) {
        return Err("syntax error: nothing follows '\\'".to_string());
    }
    word.push('\x01');
    push_char(input, i, word);
    word.push('\x01');
    Ok(())
}

/// Write `$NAME` or `${NAME}` as `${NAME}`.
fn scan_variable(input: &str, i: &mut usize, word: &mut String) -> Result<(), String> {
    let after = &input[*i + 1..];
    let braced = after.strip_prefix('{');
    let text = braced.unwrap_or(after);
    let len = text
        .bytes()
        .take_while(|&b| b.is_ascii_alphanumeric() || b == b'_')
        .count();
    let name = &text[..len];
    if !is_name(name) || (braced.is_some() && !text[len..].starts_with('}')) {
        return Err("syntax error: '$' only works as $NAME or ${NAME}".to_string());
    }
    word.push_str("${");
    word.push_str(name);
    word.push('}');
    *i += 1 + len + if braced.is_some() { 2 } else { 0 };
    Ok(())
}

fn is_name(name: &str) -> bool {
    !name.starts_with(|c: char| c.is_ascii_digit())
        && !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn unsupported(c: char) -> String {
    format!("syntax error: {c} is not supported here; quote it to use it as text")
}

fn is_tok_delim(c: u8) -> bool {
    matches!(
        c,
        b' ' | b'\t' | b'\r' | b'\n' | b'|' | b'&' | b';' | b'>' | b'<'
    )
}

/// Scan the next part of a word that starts at byte `start`.
fn scan_word_part(
    input: &str,
    start: usize,
    i: &mut usize,
    word: &mut String,
) -> Result<(), String> {
    match input.as_bytes()[*i] {
        b'\'' => scan_single_quoted(input, i, word),
        b'"' => scan_double_quoted(input, i, word),
        b'\\' => scan_escape(input, i, word),
        b'$' => scan_variable(input, i, word),
        byte => {
            refuse_special(byte, *i == start)?;
            push_char(input, i, word);
            Ok(())
        }
    }
}

fn refuse_special(byte: u8, starts_word: bool) -> Result<(), String> {
    if is_special(byte, starts_word) {
        return Err(unsupported(char::from(byte)));
    }
    Ok(())
}

/// Whether a real shell would not take the byte as plain text.
fn is_special(byte: u8, starts_word: bool) -> bool {
    b"()`*?[{}".contains(&byte) || (starts_word && byte == b'~')
}

fn scan_word(input: &str, i: &mut usize) -> Result<Tok, String> {
    let bytes = input.as_bytes();
    let start = *i;
    let mut word = String::new();
    while *i < bytes.len() && !is_tok_delim(bytes[*i]) {
        scan_word_part(input, start, i, &mut word)?;
    }
    let all_digits = input[start..*i].bytes().all(|b| b.is_ascii_digit());
    if all_digits && matches!(bytes.get(*i), Some(b'>' | b'<')) {
        return Ok(Tok::Fd);
    }
    Ok(Tok::Word(word))
}

fn scan_token(input: &str, i: &mut usize) -> Result<Tok, String> {
    if input.as_bytes()[*i] == b'(' {
        return scan_subshell(input, i);
    }
    match scan_operator(input.as_bytes(), i) {
        Some(operator) => Ok(operator),
        None => scan_word(input, i),
    }
}

/// Where the text after blanks and a comment starts.
fn skip_blank(input: &str, i: usize) -> usize {
    let rest = input[i..].trim_start_matches([' ', '\t', '\r']);
    let len = match rest.strip_prefix('#') {
        Some(comment) => comment.find('\n').map_or(0, |end| comment.len() - end),
        None => rest.len(),
    };
    input.len() - len
}

fn tokenize(input: &str) -> Result<Vec<Tok>, String> {
    let mut out = Vec::new();
    let mut i = skip_blank(input, 0);
    while i < input.len() {
        out.push(scan_token(input, &mut i)?);
        i = skip_blank(input, i);
    }
    Ok(out)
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
        } else if text != ";" || needs_command(cur_op) {
            return Err(format!("syntax error near '{text}'"));
        }
    }
    if !cur_toks.is_empty() {
        segments.push((cur_op, cur_toks));
    } else if needs_command(cur_op) {
        return Err("syntax error: nothing follows '&&' or '||'".to_string());
    }
    Ok(segments)
}

fn needs_command(op: Option<ChainOp>) -> bool {
    matches!(op, Some(ChainOp::And | ChainOp::Or))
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
    if input.contains('\x01') {
        return Err("syntax error: control character".to_string());
    }
    let trimmed = input.trim();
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
    let segments = split_chain_segments(tokenize(trimmed)?)?;
    if segments.is_empty() {
        return Ok(None);
    }
    Ok(Some(parse_chain_segments(segments)?))
}

/// A leading `name() { body }` and what follows it, which must be a new command.
fn try_parse_func_def(s: &str) -> Option<(Stmt, &str)> {
    let (name, after) = s.split_once("()")?;
    let name = function_name(name)?;
    let open = after.trim_start().strip_prefix('{')?;
    let close = body_end(open)?;
    let rest = open[close + 1..].trim_start_matches([' ', '\t', '\r']);
    if !rest.is_empty() && !rest.starts_with([';', '\n', '#']) {
        return None;
    }
    Some((
        Stmt::FuncDef {
            name: name.to_string(),
            body: open[..close].trim().to_string(),
        },
        rest.trim_start_matches(';').trim(),
    ))
}

fn function_name(text: &str) -> Option<&str> {
    let name = text.trim();
    let plain = name
        .chars()
        .all(|c| !c.is_ascii() || c.is_ascii_alphanumeric() || "_-:".contains(c));
    (plain && !name.is_empty()).then_some(name)
}

/// Where the `}` is that closes a `{` right before `s`.
fn body_end(s: &str) -> Option<usize> {
    let mut depth = 1usize;
    s.bytes().position(|b| {
        match b {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        depth == 0
    })
}

fn try_parse_while_true(s: &str) -> Option<&str> {
    let after = s.strip_prefix("while ")?.trim_start();
    let after = after.strip_prefix("true")?.trim_start();
    let after = after.strip_prefix(';')?.trim_start();
    let after = after.strip_prefix("do")?;
    if !after.starts_with([' ', '\t', '\n']) {
        return None;
    }
    let body = after.strip_suffix("done")?.trim_end_matches([' ', '\t']);
    Some(body.strip_suffix([';', '\n'])?.trim())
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
    check_stages(&stages, background)?;
    Ok(Pipeline { stages, background })
}

pub(crate) const BACKGROUND: &str = "'&' is only supported on functions";

fn check_stages(stages: &[SimpleCommand], background: bool) -> Result<(), String> {
    if background && stages.iter().any(|s| s.is_subshell) {
        return Err(BACKGROUND.to_string());
    }
    check_redirects(stages)
}

/// Refuse the redirections the kernel would not apply: a subshell stands alone and may redirect
/// only its output, a pipeline's input is the first command's and its output the last one's.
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
    if stages[1..].iter().any(|s| s.redir.stdin_file.is_some()) {
        return Err("'<' is only supported on the first command of a pipeline".to_string());
    }
    check_dd_input(stages)
}

fn check_dd_input(stages: &[SimpleCommand]) -> Result<(), String> {
    let fed = |at: usize, s: &SimpleCommand| at > 0 || s.redir.stdin_file.is_some();
    let is_dd = |s: &SimpleCommand| s.words.first().is_some_and(|w| w == "dd");
    if stages
        .iter()
        .enumerate()
        .any(|(at, s)| fed(at, s) && is_dd(s))
    {
        return Err("dd only copies /dev/zero, not its input".to_string());
    }
    Ok(())
}

fn add_word(tok: &Tok, cmd: &mut SimpleCommand) -> Result<(), String> {
    if cmd.is_subshell {
        return Err("syntax error: unexpected word after ')'".to_string());
    }
    if let Tok::Subshell(body) = tok {
        return add_subshell(body, cmd);
    }
    let w = command_word(tok)?;
    match w.split_once('=') {
        Some((key, value)) if cmd.words.is_empty() && is_name(key) => {
            cmd.assigns.push((key.to_string(), value.to_string()));
        }
        _ => cmd.words.push(w.to_string()),
    }
    Ok(())
}

fn add_subshell(body: &str, cmd: &mut SimpleCommand) -> Result<(), String> {
    if !cmd.words.is_empty() || !cmd.assigns.is_empty() {
        return Err(unsupported('('));
    }
    cmd.is_subshell = true;
    cmd.subshell_body = Some(body.to_string());
    Ok(())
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
        } else {
            add_word(tokens[i], &mut cmd)?;
            i += 1;
        }
    }
    if !cmd.assigns.is_empty() && !cmd.words.is_empty() {
        return Err("NAME=value must be a command of its own".to_string());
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
    let twice = match tok {
        Tok::Gt | Tok::DblGt => {
            let target = redirect_target(next, "redirection")?;
            let append = matches!(tok, Tok::DblGt);
            redir.stdout_file.replace((target, append)).is_some()
        }
        Tok::Lt => {
            let source = redirect_target(next, "input redirection")?;
            redir.stdin_file.replace(source).is_some()
        }
        _ => return Ok(false),
    };
    if twice {
        return Err("a command can redirect its input and its output only once".to_string());
    }
    Ok(true)
}

fn redirect_target(tok: Option<&&Tok>, kind: &str) -> Result<String, String> {
    match tok {
        Some(Tok::Word(target)) => Ok(target.clone()),
        _ => Err(format!("missing {kind} target")),
    }
}
