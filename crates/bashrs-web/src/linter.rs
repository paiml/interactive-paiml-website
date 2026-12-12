//! Deterministic shell security & determinism linter + auto-fixer.

use crate::lexer::{
    find_matching_subshell_end, find_unquoted_vars, has_active_dollar, has_active_random,
    is_var_cont, replace_active_random, split_shell_segments, split_shell_tokens, strip_comment,
    QuoteState,
};
use crate::sha256::{hex_encode, sha256};

/// Severity of a bashrs lint diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warning => "WARN",
        }
    }
}

/// Rule identifier detected by the browser linter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleId {
    Sec001,
    Sec002,
    Sc2086,
    Det001,
    Det002,
}

impl RuleId {
    pub fn code(self) -> &'static str {
        match self {
            Self::Sec001 => "SEC001",
            Self::Sec002 => "SEC002",
            Self::Sc2086 => "SC2086",
            Self::Det001 => "DET001",
            Self::Det002 => "DET002",
        }
    }

    pub fn severity(self) -> Severity {
        match self {
            Self::Sec001 | Self::Sec002 | Self::Det001 => Severity::Error,
            Self::Sc2086 | Self::Det002 => Severity::Warning,
        }
    }
}

/// Single diagnostic produced by `lint()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: usize,
    pub rule: RuleId,
    pub message: String,
}

/// Complete lint evaluation result with deterministic SHA-256 receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintReport {
    pub diagnostics: Vec<Diagnostic>,
    pub receipt: String,
}

impl LintReport {
    pub fn is_clean(&self) -> bool {
        self.diagnostics.is_empty()
    }

    pub fn format_status(&self) -> String {
        if self.diagnostics.is_empty() {
            return "PASS: 0 issues (hardened & deterministic)".to_string();
        }
        let mut codes: Vec<&str> = Vec::new();
        for d in &self.diagnostics {
            let c = d.rule.code();
            if !codes.contains(&c) {
                codes.push(c);
            }
        }
        format!(
            "FAIL: {} issue(s) [{}]",
            self.diagnostics.len(),
            codes.join(", ")
        )
    }

    pub fn format_output(&self) -> String {
        if self.diagnostics.is_empty() {
            return "All checks passed: SEC001, SEC002, SC2086, DET001, DET002 clean.".to_string();
        }
        let mut lines = Vec::with_capacity(self.diagnostics.len());
        for d in &self.diagnostics {
            lines.push(format!(
                "L{}: [{}] {} — {}",
                d.line,
                d.rule.severity().as_str(),
                d.rule.code(),
                d.message
            ));
        }
        lines.join("\n")
    }
}

fn has_strict_header(script: &str) -> bool {
    script.lines().any(|line| {
        let trimmed = strip_comment(line).trim();
        trimmed == "set -euo pipefail" || trimmed == "set -eu -o pipefail"
    })
}

fn script_has_epoch(script: &str) -> bool {
    script
        .lines()
        .any(|line| strip_comment(line).contains("SOURCE_DATE_EPOCH"))
}

fn is_rm_flag(tok: &str) -> bool {
    tok.starts_with('-') && tok != "-" && tok != "--"
}

fn token_has_short_flag(tok: &str, ch: char) -> bool {
    tok.starts_with('-') && !tok.starts_with("--") && tok[1..].contains(ch)
}

fn has_rm_rf(code: &str) -> bool {
    let tokens = split_shell_tokens(code);
    if !tokens.contains(&"rm") {
        return false;
    }
    let has_recursive = tokens.iter().any(|t| {
        *t == "--recursive" || token_has_short_flag(t, 'r') || token_has_short_flag(t, 'R')
    });
    let has_force = tokens
        .iter()
        .any(|t| *t == "--force" || token_has_short_flag(t, 'f'));
    has_recursive && has_force
}

fn segment_is_eval_injection(seg: &str) -> bool {
    let tokens = split_shell_tokens(seg);
    tokens.first() == Some(&"eval") && has_active_dollar(seg)
}

fn has_eval_injection(code: &str) -> bool {
    split_shell_segments(code)
        .into_iter()
        .any(|(seg, _)| segment_is_eval_injection(seg))
}

fn has_subshell_date(code: &str) -> bool {
    let bytes = code.as_bytes();
    let mut qs = QuoteState::default();
    let mut i = 0;
    while i < bytes.len() {
        let was_single = qs.in_single;
        let was_escaped = qs.escaped;
        if !was_single && !was_escaped && bytes[i] == b'$' && bytes.get(i + 1) == Some(&b'(') {
            if let Some(end) = find_matching_subshell_end(code, i) {
                let inner = &code[i + 2..end - 1];
                if has_date_command(inner) {
                    return true;
                }
            }
        }
        let (_meta, next) = qs.step(bytes, i);
        i = next;
    }
    false
}

fn has_date_command(code: &str) -> bool {
    let direct = split_shell_segments(code)
        .into_iter()
        .any(|(seg, _)| split_shell_tokens(seg).first() == Some(&"date"));
    direct || has_subshell_date(code)
}

fn lint_line(line_no: usize, code: &str, has_epoch: bool, out: &mut Vec<Diagnostic>) {
    let unquoted = find_unquoted_vars(code);

    if has_rm_rf(code) && !unquoted.is_empty() {
        out.push(Diagnostic {
            line: line_no,
            rule: RuleId::Sec001,
            message: "Unquoted variable in `rm -rf`; quote with `-- \"${VAR:?}\"`".to_string(),
        });
    }
    if has_eval_injection(code) {
        out.push(Diagnostic {
            line: line_no,
            rule: RuleId::Sec002,
            message: "Dynamic `eval` command injection hazard; use an array instead".to_string(),
        });
    }
    for (s, e) in unquoted {
        let var_txt = &code[s..e];
        out.push(Diagnostic {
            line: line_no,
            rule: RuleId::Sc2086,
            message: format!("Unquoted expansion `{var_txt}` risks word-splitting/globbing"),
        });
    }
    if has_active_random(code) {
        out.push(Diagnostic {
            line: line_no,
            rule: RuleId::Det002,
            message: "Non-deterministic `$RANDOM`; replace with deterministic value".to_string(),
        });
    }
    if has_date_command(code) && !has_epoch {
        out.push(Diagnostic {
            line: line_no,
            rule: RuleId::Det002,
            message: "Non-deterministic `date` without `SOURCE_DATE_EPOCH`".to_string(),
        });
    }
}

/// Compute a deterministic SHA-256 receipt string over script content and diagnostic summary.
pub fn compute_receipt(script: &str, diagnostics: &[Diagnostic]) -> String {
    let mut payload = String::with_capacity(script.len() + 64);
    payload.push_str(script);
    payload.push('\n');
    for d in diagnostics {
        payload.push_str(&format!("{}:{}\n", d.line, d.rule.code()));
    }
    format!("sha256:{}", hex_encode(&sha256(payload.as_bytes())))
}

/// Lint a shell script deterministically and return diagnostics + SHA-256 receipt.
pub fn lint(script: &str) -> LintReport {
    let mut diagnostics = Vec::new();
    let has_epoch = script_has_epoch(script);

    if !has_strict_header(script) {
        diagnostics.push(Diagnostic {
            line: 1,
            rule: RuleId::Det001,
            message: "Missing `set -euo pipefail` strict-mode header".to_string(),
        });
    }

    for (idx, line) in script.lines().enumerate() {
        let code = strip_comment(line);
        if !code.trim().is_empty() {
            lint_line(idx + 1, code, has_epoch, &mut diagnostics);
        }
    }

    let receipt = compute_receipt(script, &diagnostics);
    LintReport {
        diagnostics,
        receipt,
    }
}

fn quote_unquoted_vars_in_line(line: &str) -> String {
    let code = strip_comment(line);
    let comment = &line[code.len()..];
    let spans = find_unquoted_vars(code);
    if spans.is_empty() {
        return line.to_string();
    }
    let mut out = String::with_capacity(line.len() + spans.len() * 2);
    let mut prev = 0;
    for (s, e) in spans {
        out.push_str(&code[prev..s]);
        out.push('"');
        out.push_str(&code[s..e]);
        out.push('"');
        prev = e;
    }
    out.push_str(&code[prev..]);
    out.push_str(comment);
    out
}

fn extract_base_ident(s: &str) -> &str {
    let end = s.bytes().position(|b| !is_var_cont(b)).unwrap_or(s.len());
    &s[..end]
}

fn format_guarded_rm_arg(tok: &str) -> String {
    let Some(rest) = tok.strip_prefix('$') else {
        return tok.to_string();
    };
    if let Some(braced) = rest.strip_prefix('{') {
        if let Some(close) = braced.find('}') {
            let name = extract_base_ident(&braced[..close]);
            let suffix = &braced[close + 1..];
            return format!("\"${{{name}:?}}{suffix}\"");
        }
    }
    let name = extract_base_ident(rest);
    let suffix = &rest[name.len()..];
    format!("\"${{{name}:?}}{suffix}\"")
}

fn fix_rm_rf_line(line: &str) -> String {
    let code = strip_comment(line);
    if !has_rm_rf(code) || find_unquoted_vars(code).is_empty() {
        return line.to_string();
    }
    let indent_len = line.len() - line.trim_start().len();
    let indent = &line[..indent_len];
    let comment = &line[code.len()..];

    let tokens = split_shell_tokens(code);
    let mut fixed_tokens: Vec<String> = Vec::with_capacity(tokens.len() + 1);
    let mut added_sep = tokens.contains(&"--");
    let mut seen_rm = false;

    for tok in tokens {
        if tok == "rm" {
            seen_rm = true;
            fixed_tokens.push(tok.to_string());
            continue;
        }
        if seen_rm && is_rm_flag(tok) {
            fixed_tokens.push(tok.to_string());
            continue;
        }
        if seen_rm && !added_sep {
            fixed_tokens.push("--".to_string());
            added_sep = true;
        }
        if tok.starts_with('$') {
            fixed_tokens.push(format_guarded_rm_arg(tok));
        } else {
            fixed_tokens.push(tok.to_string());
        }
    }

    let joined = fixed_tokens.join(" ");
    if comment.is_empty() {
        format!("{indent}{joined}")
    } else {
        format!("{indent}{joined} {comment}")
    }
}

fn rewrite_eval_segment(seg: &str) -> String {
    if !segment_is_eval_injection(seg) {
        return seg.to_string();
    }
    let lead_len = seg.len() - seg.trim_start().len();
    let lead = &seg[..lead_len];
    let tokens = split_shell_tokens(seg);
    let var = tokens
        .get(1)
        .map(|t| {
            let unq = t.trim_matches('"');
            let body = unq.strip_prefix('$').unwrap_or("CMD");
            let inner = body.trim_start_matches('{');
            let name = extract_base_ident(inner);
            if name.is_empty() {
                "CMD"
            } else {
                name
            }
        })
        .unwrap_or("CMD");
    format!("{lead}\"${{{var}[@]}}\"")
}

fn fix_eval_line(line: &str) -> String {
    let code = strip_comment(line);
    if !has_eval_injection(code) {
        return line.to_string();
    }
    let comment = &line[code.len()..];
    let mut out = String::with_capacity(line.len());
    for (seg, sep) in split_shell_segments(code) {
        out.push_str(&rewrite_eval_segment(seg));
        out.push_str(sep);
    }
    out.push_str(comment);
    out
}

const DET_DATE_CMD: &str = "date -u -d \"@${SOURCE_DATE_EPOCH}\" +%Y-%m-%dT%H:%M:%SZ";

fn replace_subshell_dates(code: &str) -> String {
    let bytes = code.as_bytes();
    let mut out = String::with_capacity(code.len());
    let mut qs = QuoteState::default();
    let mut i = 0;
    let mut last = 0;

    while i < bytes.len() {
        let was_single = qs.in_single;
        let was_escaped = qs.escaped;
        if !was_single && !was_escaped && bytes[i] == b'$' && bytes.get(i + 1) == Some(&b'(') {
            if let Some(end) = find_matching_subshell_end(code, i) {
                let inner = &code[i + 2..end - 1];
                if split_shell_tokens(inner).first() == Some(&"date")
                    && !inner.contains("SOURCE_DATE_EPOCH")
                {
                    out.push_str(&code[last..i]);
                    out.push_str(&format!("$({DET_DATE_CMD})"));
                    i = end;
                    last = end;
                    continue;
                }
            }
        }
        let (_meta, next) = qs.step(bytes, i);
        i = next;
    }
    out.push_str(&code[last..]);
    out
}

fn replace_standalone_date_segments(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    for (seg, sep) in split_shell_segments(code) {
        if split_shell_tokens(seg).first() == Some(&"date") && !seg.contains("SOURCE_DATE_EPOCH") {
            let lead_len = seg.len() - seg.trim_start().len();
            out.push_str(&seg[..lead_len]);
            out.push_str(DET_DATE_CMD);
        } else {
            out.push_str(seg);
        }
        out.push_str(sep);
    }
    out
}

fn fix_nondet_line(line: &str) -> String {
    let code = strip_comment(line);
    let comment = &line[code.len()..];
    let step1 = replace_active_random(code);
    let step2 = replace_subshell_dates(&step1);
    let step3 = replace_standalone_date_segments(&step2);
    format!("{step3}{comment}")
}

/// Deterministically auto-fix all detected `SEC001`, `SEC002`, `SC2086`, `DET001`, `DET002` issues.
pub fn auto_fix(script: &str) -> String {
    let needs_strict = !has_strict_header(script);
    let needs_epoch =
        !script_has_epoch(script) && script.lines().any(|l| has_date_command(strip_comment(l)));

    let mut out_lines: Vec<String> = Vec::new();
    let mut raw_lines = script.lines().peekable();

    if let Some(&first) = raw_lines.peek() {
        if first.starts_with("#!") {
            out_lines.push(first.to_string());
            raw_lines.next();
        } else if needs_strict {
            out_lines.push("#!/usr/bin/env bash".to_string());
        }
    } else if needs_strict {
        out_lines.push("#!/usr/bin/env bash".to_string());
    }

    if needs_strict {
        out_lines.push("set -euo pipefail".to_string());
    }
    if needs_epoch {
        out_lines.push("SOURCE_DATE_EPOCH=\"${SOURCE_DATE_EPOCH:-0}\"".to_string());
    }

    for line in raw_lines {
        let step1 = fix_rm_rf_line(line);
        let step2 = fix_eval_line(&step1);
        let step3 = fix_nondet_line(&step2);
        let step4 = quote_unquoted_vars_in_line(&step3);
        out_lines.push(step4);
    }

    out_lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_all_five_rules() {
        let bad =
            "rm -rf $BUILD_DIR\neval $USER_CMD\necho $GREETING\nNOW=$(date +%s)\necho $RANDOM\n";
        let report = lint(bad);
        let codes: Vec<&str> = report.diagnostics.iter().map(|d| d.rule.code()).collect();
        assert!(codes.contains(&"DET001"));
        assert!(codes.contains(&"SEC001"));
        assert!(codes.contains(&"SEC002"));
        assert!(codes.contains(&"SC2086"));
        assert!(codes.contains(&"DET002"));
        assert!(report.receipt.starts_with("sha256:"));
        assert_eq!(report.receipt.len(), 71);
    }

    #[test]
    fn ignores_comments_and_quoted_vars() {
        let clean = "#!/usr/bin/env bash\nset -euo pipefail\n# rm -rf $BAD\necho \"$SAFE\"\n";
        let report = lint(clean);
        assert!(
            report.is_clean(),
            "expected clean, got {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn autofix_eliminates_all_issues_and_is_idempotent() {
        let bad =
            "rm -rf $BUILD_DIR\neval \"$RUN_CMD\"\necho $TARGET\nSTAMP=$(date +%Y%m%d)\nID=$RANDOM\n";
        let fixed = auto_fix(bad);
        let report = lint(&fixed);
        assert!(
            report.is_clean(),
            "fixed script still has issues:\n{fixed}\n{:?}",
            report.diagnostics
        );
        assert_eq!(auto_fix(&fixed), fixed, "auto_fix must be idempotent");
    }

    #[test]
    fn adversarial_nested_subshell_quotes_and_utf8() {
        let script = "#!/usr/bin/env bash\nset -euo pipefail\n# 日本語コメント $IGNORED\necho \"café $(dirname \"$FILE\")\"\n";
        let report = lint(script);
        assert!(
            report.is_clean(),
            "false positive on nested subshell quotes / UTF-8: {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn adversarial_rm_rf_comment_spacing_quoted_dir_and_flags() {
        let s1 = "#!/usr/bin/env bash\nset -euo pipefail\nrm -rf $DIR # clean $OLD\n";
        let f1 = auto_fix(s1);
        assert!(
            f1.contains("rm -rf -- \"${DIR:?}\" # clean $OLD"),
            "got:\n{f1}"
        );
        assert!(lint(&f1).is_clean());

        let s2 = "#!/usr/bin/env bash\nset -euo pipefail\nrm -rf \"$DIR/my dir\" $EXTRA\n";
        let f2 = auto_fix(s2);
        assert!(
            f2.contains("rm -rf -- \"$DIR/my dir\" \"${EXTRA:?}\""),
            "got:\n{f2}"
        );
        assert!(lint(&f2).is_clean());

        let s3 = "#!/usr/bin/env bash\nset -euo pipefail\nrm -r -f $A\nrm -Rf ${DIR:-fallback}/dist\nrm --recursive --force $B\n";
        let r3 = lint(s3);
        let sec001_count = r3
            .diagnostics
            .iter()
            .filter(|d| d.rule == RuleId::Sec001)
            .count();
        assert_eq!(
            sec001_count, 3,
            "expected 3 SEC001 findings, got {:?}",
            r3.diagnostics
        );
        let f3 = auto_fix(s3);
        assert!(f3.contains("rm -Rf -- \"${DIR:?}/dist\""), "got:\n{f3}");
        assert!(lint(&f3).is_clean(), "f3 not clean:\n{f3}");
    }

    #[test]
    fn adversarial_single_quotes_and_comment_bypass() {
        let clean = "#!/usr/bin/env bash\nset -euo pipefail\necho '$RANDOM'\neval 'echo $X'\necho \"a; date\"\n";
        let r = lint(clean);
        assert!(
            r.is_clean(),
            "false positives on literals: {:?}",
            r.diagnostics
        );
        assert_eq!(auto_fix(clean), clean.trim_end_matches('\n'));

        let bypass = "#!/usr/bin/env bash\nset -euo pipefail\n# SOURCE_DATE_EPOCH\necho \"$(date +%Y)-$(date +%m)\" \"$RANDOM\"\n";
        let rb = lint(bypass);
        let det002_count = rb
            .diagnostics
            .iter()
            .filter(|d| d.rule == RuleId::Det002)
            .count();
        assert_eq!(
            det002_count, 2,
            "expected both $RANDOM and date DET002 despite comment bypass, got {:?}",
            rb.diagnostics
        );
        let fb = auto_fix(bypass);
        assert!(lint(&fb).is_clean(), "fixed bypass not clean:\n{fb}");
    }

    #[test]
    fn adversarial_empty_input_autofix() {
        let fixed = auto_fix("");
        assert_eq!(fixed, "#!/usr/bin/env bash\nset -euo pipefail");
        assert!(lint(&fixed).is_clean());
    }
}

#[cfg(test)]
mod pinned_date_and_rm_flag_helpers {
    use super::*;

    #[test]
    fn standalone_date_segments_rewrite_exact_text() {
        assert_eq!(
            replace_standalone_date_segments("date +%s; echo ok"),
            "date -u -d \"@${SOURCE_DATE_EPOCH}\" +%Y-%m-%dT%H:%M:%SZ; echo ok"
        );
        assert_eq!(
            replace_standalone_date_segments("  date +%s SOURCE_DATE_EPOCH"),
            "  date +%s SOURCE_DATE_EPOCH"
        );
        assert_eq!(
            replace_standalone_date_segments("echo a | date"),
            "echo a | date -u -d \"@${SOURCE_DATE_EPOCH}\" +%Y-%m-%dT%H:%M:%SZ"
        );
    }

    #[test]
    fn rm_flag_and_short_flag_booleans() {
        assert!(token_has_short_flag("-rf", 'r'));
        assert!(token_has_short_flag("-Rf", 'R'));
        assert!(!token_has_short_flag("--rf", 'r'));
        assert!(!token_has_short_flag("-", 'r'));
        assert!(!token_has_short_flag("rf", 'r'));
        assert!(is_rm_flag("-f"));
        assert!(is_rm_flag("--force"));
        assert!(!is_rm_flag("-"));
        assert!(!is_rm_flag("--"));
        assert!(!is_rm_flag("file"));
    }
}
