//! Built-in shell lint-breaker presets (`rm-rf-cve`, `eval-inject`, `unquoted-var`, `strict-header`).

/// Named playground preset with failing input script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preset {
    pub id: &'static str,
    pub before_code: &'static str,
}

pub const PRESETS: [Preset; 4] = [
    Preset {
        id: "rm-rf-cve",
        before_code: "#!/usr/bin/env bash\nBUILD_DIR=\"\"\nrm -rf $BUILD_DIR/dist\n",
    },
    Preset {
        id: "eval-inject",
        before_code: "#!/usr/bin/env bash\nset -euo pipefail\nCMD=\"echo hello\"\neval $CMD\n",
    },
    Preset {
        id: "unquoted-var",
        before_code: "#!/usr/bin/env bash\nset -euo pipefail\nTARGET_FILE=\"report final.csv\"\ncp $TARGET_FILE /tmp/backup.csv\n",
    },
    Preset {
        id: "strict-header",
        before_code: "#!/usr/bin/env bash\nBUILD_STAMP=$(date +%Y%m%d)\nNONCE=$RANDOM\necho \"build=${BUILD_STAMP}-${NONCE}\"\n",
    },
];

/// Look up a preset by its `data-bashrs-preset` identifier.
pub fn find_preset(id: &str) -> Option<Preset> {
    PRESETS.iter().copied().find(|p| p.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linter::{auto_fix, lint, RuleId};

    #[test]
    fn all_four_presets_fail_before_and_pass_after_autofix() {
        let expected_rules = [
            ("rm-rf-cve", RuleId::Sec001),
            ("eval-inject", RuleId::Sec002),
            ("unquoted-var", RuleId::Sc2086),
            ("strict-header", RuleId::Det001),
        ];

        for (id, expected_rule) in expected_rules {
            let preset = find_preset(id);
            assert!(preset.is_some(), "missing preset {id}");
            if let Some(p) = preset {
                let before = lint(p.before_code);
                assert!(
                    !before.is_clean(),
                    "preset {id} should fail lint before auto_fix"
                );
                assert!(
                    before.diagnostics.iter().any(|d| d.rule == expected_rule),
                    "preset {id} did not trigger {expected_rule:?}: {:?}",
                    before.diagnostics
                );

                let fixed = auto_fix(p.before_code);
                let after = lint(&fixed);
                assert!(
                    after.is_clean(),
                    "preset {id} failed lint after auto_fix:\n{fixed}\n{:?}",
                    after.diagnostics
                );
                assert!(after.receipt.starts_with("sha256:"));
                assert_eq!(after.receipt.len(), 71);
                assert_eq!(auto_fix(&fixed), fixed);
            }
        }
    }
}
