//! `sim-lab-v1` Track E Coursera Lab Pack specification, starter-fail / solution-pass
//! falsifier verifier, and deterministic Coursera reading + seed-varied quiz exporter.

use std::collections::{BTreeMap, BTreeSet};

use crate::hash::sha256_hex;
use crate::product::{CheckResult, SimProduct};
use crate::state::{encode_url_or_file, ContractError, EncodedState, SimStateV1};

/// Minimum number of tasks required in a Track E `LabPackV1`.
pub const MIN_LAB_TASKS: usize = 3;
/// Maximum number of tasks allowed in a Track E `LabPackV1`.
pub const MAX_LAB_TASKS: usize = 5;

const FORBIDDEN_QUIZ_TOKENS: &[&str] = &[
    "completion_code",
    "completion code",
    "magic_token",
    "passcode",
];

/// A single verifiable student task inside a Coursera lab pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LabTask {
    pub id: String,
    pub prompt: String,
    pub hint: String,
    pub check_id: String,
}

/// Seed-varied numerical quiz question read directly from deterministic simulation state.
/// Forged or static completion codes are strictly refused.
#[derive(Clone, Debug, PartialEq)]
pub struct SeededQuizItem {
    pub id: String,
    pub seed: u64,
    pub question: String,
    pub expected_value: f64,
    pub tolerance: f64,
    pub unit: String,
    pub explanation: String,
}

/// Track E Coursera Lab Pack (`sim-lab-v1`).
#[derive(Clone, Debug, PartialEq)]
pub struct LabPackV1 {
    pub id: String,
    pub page_id: String,
    pub route_slug: String,
    pub title: String,
    pub learning_objective: String,
    pub starter_state: SimStateV1,
    pub solution_state: SimStateV1,
    pub tasks: Vec<LabTask>,
    pub quiz_bank: Vec<SeededQuizItem>,
}

/// Receipt proving 100% of tasks FAIL on `starter_state` and 100% PASS on `solution_state`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LabVerificationReport {
    pub lab_id: String,
    pub starter_failed_checks: Vec<String>,
    pub solution_passed_checks: Vec<String>,
    pub starter_hash: [u8; 32],
    pub solution_hash: [u8; 32],
    pub passed: bool,
}

fn lab_err(invariant: &'static str, observed: impl Into<String>) -> ContractError {
    ContractError::new("sim-lab-v1", invariant, observed)
}

fn require_non_empty(value: &str, invariant: &'static str) -> Result<(), ContractError> {
    if value.trim().is_empty() {
        return Err(lab_err(invariant, "<empty>"));
    }
    Ok(())
}

fn validate_route_slug(slug: &str) -> Result<(), ContractError> {
    let valid = !slug.is_empty()
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !valid {
        return Err(lab_err("invalid_route_slug", slug.to_string()));
    }
    Ok(())
}

fn validate_base_url(base_url: &str) -> Result<&str, ContractError> {
    let trimmed = base_url.trim().trim_end_matches('/');
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or_else(|| lab_err("invalid_base_url_scheme", trimmed.to_string()))?;
    let has_forbidden = trimmed
        .bytes()
        .any(|b| b.is_ascii_whitespace() || b == b'(' || b == b')');
    if rest.is_empty() || has_forbidden {
        return Err(lab_err("invalid_base_url", trimmed.to_string()));
    }
    Ok(trimmed)
}

/// Escape double-quoted YAML scalar characters (`\`, `"`, `\n`, `\r`).
#[must_use]
pub fn yaml_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

fn validate_tasks(tasks: &[LabTask]) -> Result<(), ContractError> {
    if !(MIN_LAB_TASKS..=MAX_LAB_TASKS).contains(&tasks.len()) {
        return Err(lab_err("task_count_bounds", tasks.len().to_string()));
    }
    let mut seen_ids = BTreeSet::new();
    let mut seen_checks = BTreeSet::new();
    for task in tasks {
        require_non_empty(&task.id, "task_id_empty")?;
        require_non_empty(&task.prompt, "task_prompt_empty")?;
        require_non_empty(&task.hint, "task_hint_empty")?;
        require_non_empty(&task.check_id, "task_check_id_empty")?;
        if !seen_ids.insert(task.id.as_str()) {
            return Err(lab_err("duplicate_task_id", task.id.clone()));
        }
        if !seen_checks.insert(task.check_id.as_str()) {
            return Err(lab_err("duplicate_task_check_id", task.check_id.clone()));
        }
    }
    Ok(())
}

fn contains_forbidden_token(text: &str) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    FORBIDDEN_QUIZ_TOKENS
        .iter()
        .copied()
        .find(|tok| lower.contains(tok))
}

fn validate_quiz_item<'a>(
    item: &'a SeededQuizItem,
    seen_ids: &mut BTreeSet<&'a str>,
) -> Result<(), ContractError> {
    require_non_empty(&item.id, "quiz_id_empty")?;
    require_non_empty(&item.question, "quiz_question_empty")?;
    require_non_empty(&item.unit, "quiz_unit_empty")?;
    require_non_empty(&item.explanation, "quiz_explanation_empty")?;
    if !seen_ids.insert(item.id.as_str()) {
        return Err(lab_err("duplicate_quiz_id", item.id.clone()));
    }
    if !item.expected_value.is_finite() {
        return Err(lab_err(
            "quiz_expected_non_finite",
            item.expected_value.to_string(),
        ));
    }
    if !item.tolerance.is_finite() || item.tolerance < 0.0 {
        return Err(lab_err(
            "quiz_tolerance_invalid",
            item.tolerance.to_string(),
        ));
    }
    if let Some(tok) = contains_forbidden_token(&item.question)
        .or_else(|| contains_forbidden_token(&item.explanation))
    {
        return Err(lab_err("forgeable_completion_code_forbidden", tok));
    }
    Ok(())
}

fn validate_quiz_bank(items: &[SeededQuizItem]) -> Result<(), ContractError> {
    if items.is_empty() {
        return Err(lab_err("quiz_bank_empty", "0"));
    }
    let mut seen_ids = BTreeSet::new();
    for item in items {
        validate_quiz_item(item, &mut seen_ids)?;
    }
    Ok(())
}

/// Validate `LabPackV1` structural, task-count, canonical-state, and quiz-bank invariants.
pub fn validate_lab_pack(pack: &LabPackV1) -> Result<(), ContractError> {
    require_non_empty(&pack.id, "lab_id_empty")?;
    require_non_empty(&pack.page_id, "lab_page_id_empty")?;
    validate_route_slug(&pack.route_slug)?;
    require_non_empty(&pack.title, "lab_title_empty")?;
    require_non_empty(&pack.learning_objective, "lab_objective_empty")?;
    if pack.starter_state.page_id != pack.page_id {
        return Err(lab_err(
            "starter_page_id_mismatch",
            pack.starter_state.page_id.clone(),
        ));
    }
    if pack.solution_state.page_id != pack.page_id {
        return Err(lab_err(
            "solution_page_id_mismatch",
            pack.solution_state.page_id.clone(),
        ));
    }
    let _ = pack.starter_state.to_canonical_json()?;
    let _ = pack.solution_state.to_canonical_json()?;
    validate_tasks(&pack.tasks)?;
    validate_quiz_bank(&pack.quiz_bank)?;
    Ok(())
}

fn index_checks(checks: &[CheckResult]) -> BTreeMap<&str, bool> {
    checks.iter().map(|c| (c.id.as_str(), c.passed)).collect()
}

fn verify_lab_pack_dyn(
    pack: &LabPackV1,
    starter_sim: &mut dyn SimProduct,
    solution_sim: &mut dyn SimProduct,
) -> Result<LabVerificationReport, ContractError> {
    validate_lab_pack(pack)?;

    starter_sim.import_state(&pack.starter_state)?;
    starter_sim.step_tick(1.0);
    let starter_checks = starter_sim.checks();
    let starter_map = index_checks(&starter_checks);
    let mut starter_failed_checks = Vec::with_capacity(pack.tasks.len());
    for task in &pack.tasks {
        let Some(&passed) = starter_map.get(task.check_id.as_str()) else {
            return Err(lab_err("starter_missing_check_id", task.check_id.clone()));
        };
        if passed {
            return Err(lab_err(
                "starter_check_unexpectedly_passed",
                task.check_id.clone(),
            ));
        }
        starter_failed_checks.push(task.check_id.clone());
    }

    solution_sim.import_state(&pack.solution_state)?;
    solution_sim.step_tick(1.0);
    let solution_checks = solution_sim.checks();
    let solution_map = index_checks(&solution_checks);
    let mut solution_passed_checks = Vec::with_capacity(pack.tasks.len());
    for task in &pack.tasks {
        let Some(&passed) = solution_map.get(task.check_id.as_str()) else {
            return Err(lab_err("solution_missing_check_id", task.check_id.clone()));
        };
        if !passed {
            return Err(lab_err("solution_check_failed", task.check_id.clone()));
        }
        solution_passed_checks.push(task.check_id.clone());
    }

    let starter_hash = starter_sim.state_hash();
    let solution_hash = solution_sim.state_hash();
    if starter_hash == solution_hash {
        return Err(lab_err(
            "identical_starter_and_solution_hash",
            pack.id.clone(),
        ));
    }

    Ok(LabVerificationReport {
        lab_id: pack.id.clone(),
        starter_failed_checks,
        solution_passed_checks,
        starter_hash,
        solution_hash,
        passed: true,
    })
}

/// Verify the Track E hard rule: 100% of task checks FAIL on `starter_state`
/// AND 100% of task checks PASS on `solution_state`.
pub fn verify_lab_pack<P: SimProduct>(
    pack: &LabPackV1,
    starter_sim: &mut P,
    solution_sim: &mut P,
) -> Result<LabVerificationReport, ContractError> {
    verify_lab_pack_dyn(pack, starter_sim, solution_sim)
}

/// Export deterministic Coursera reading Markdown + starter deep-link + seed-varied YAML quiz bank.
pub fn export_coursera_markdown(pack: &LabPackV1, base_url: &str) -> Result<String, ContractError> {
    validate_lab_pack(pack)?;
    let trimmed_base = validate_base_url(base_url)?;

    let launch_line = match encode_url_or_file(&pack.starter_state)? {
        EncodedState::Url(frag) => {
            format!(
                "[Launch Interactive Starter Lab]({trimmed_base}/simulations/{}/{frag})",
                pack.route_slug
            )
        }
        EncodedState::File(bytes) => format!(
            "Attach starter `.paimlsim` payload (`{} B`, `sha256:{}`) and open `{trimmed_base}/simulations/{}/`.",
            bytes.len(),
            sha256_hex(&bytes),
            pack.route_slug
        ),
    };

    let mut out = String::with_capacity(1024);
    out.push_str(&format!("# {}\n\n", pack.title));
    out.push_str(&format!("- **Lab ID:** `{}`\n", pack.id));
    out.push_str(&format!(
        "- **Learning Objective:** {}\n",
        pack.learning_objective
    ));
    out.push_str(&format!("- **Starter Environment:** {launch_line}\n\n"));

    out.push_str("## Hands-On Tasks\n\n");
    for (idx, task) in pack.tasks.iter().enumerate() {
        out.push_str(&format!(
            "{}. **{}** (`check: {}`): {}\n   - *Hint:* {}\n",
            idx + 1,
            task.id,
            task.check_id,
            task.prompt,
            task.hint
        ));
    }

    out.push_str("\n## Seed-Varied Numerical Quiz Bank\n\n```yaml\nquiz_bank:\n");
    for item in &pack.quiz_bank {
        out.push_str(&format!(
            "  - id: \"{}\"\n    seed: {}\n    question: \"{}\"\n    expected_value: {:.4}\n    tolerance: {:.4}\n    unit: \"{}\"\n    explanation: \"{}\"\n",
            yaml_escape(&item.id),
            item.seed,
            yaml_escape(&item.question),
            item.expected_value,
            item.tolerance,
            yaml_escape(&item.unit),
            yaml_escape(&item.explanation)
        ));
    }
    out.push_str("```\n");
    Ok(out)
}

#[cfg(test)]
mod lab_url_slug_pins {
    use super::*;
    fn fail(invariant: &str, observed: &str) -> ContractError {
        ContractError::new("sim-lab-v1", invariant, observed)
    }
    #[test]
    fn base_url_trims_then_strips_trailing_slash() {
        let ok = validate_base_url("  https://example.com/lab/  ");
        assert_eq!(ok, Ok("https://example.com/lab"));
        let upper = validate_base_url("HTTPS://x.io");
        assert_eq!(upper, Err(fail("invalid_base_url_scheme", "HTTPS://x.io")));
        let spaced = validate_base_url("https://a b");
        assert_eq!(spaced, Err(fail("invalid_base_url", "https://a b")));
        let parens = validate_base_url("https://x(1)");
        assert_eq!(parens, Err(fail("invalid_base_url", "https://x(1)")));
    }

    #[test]
    fn route_slug_accepts_and_rejects_exact_cases() {
        assert_eq!(validate_route_slug("lab-1"), Ok(()));
        for bad in ["-lab", "lab-", "Lab", "a_b", ""] {
            assert_eq!(
                validate_route_slug(bad),
                Err(fail("invalid_route_slug", bad))
            );
        }
    }
}
