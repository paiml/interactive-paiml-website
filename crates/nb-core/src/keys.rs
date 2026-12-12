//! Keyboard-shortcut scoping (pure Rust, natively tested). The DOM host only reports where a
//! `keydown` landed; this module decides whether the notebook may claim it.

/// Facts about the element a `keydown` landed on.
#[derive(Clone, Copy, Debug)]
pub struct KeyTarget<'a> {
    /// Upper-case element tag name.
    pub tag: &'a str,
    /// The element is, or sits inside, `[data-notebook-stage]`.
    pub in_stage: bool,
    /// The element is, or sits inside, a link.
    pub in_link: bool,
}

/// Modifier keys held during a `keydown`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    /// `Ctrl` or `Meta`.
    pub ctrl_meta: bool,
    pub alt: bool,
}

/// Notebook action claimed by a `keydown`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    /// `Ctrl`/`Meta`+`Enter`.
    Run,
    /// `Shift`+`Enter`.
    RunAndAdvance,
    /// `Alt`+`Enter`.
    RunAndInsert,
    Escape,
    FocusNext,
    FocusPrev,
    InsertAbove,
    InsertBelow,
    EditCell,
}

/// Return the shortcut for `key`, or `None` to leave the event to the browser.
///
/// Nothing is claimed outside the notebook stage (including `BODY`) or on a link (WCAG 2.1.4).
pub fn shortcut_for(key: &str, mods: Modifiers, target: KeyTarget<'_>) -> Option<Shortcut> {
    if !target.in_stage || target.in_link {
        return None;
    }
    stage_key(key, mods, target.tag)
}

/// Keys claimed once the target is known to be a non-link inside the stage.
fn stage_key(key: &str, mods: Modifiers, tag: &str) -> Option<Shortcut> {
    match key {
        "Escape" => Some(Shortcut::Escape),
        "Enter" if mods != Modifiers::default() => Some(run_chord(mods)),
        _ => command_key(key, mods, tag),
    }
}

/// Which run action a modified `Enter` asks for.
fn run_chord(mods: Modifiers) -> Shortcut {
    if mods.shift {
        Shortcut::RunAndAdvance
    } else if mods.alt {
        Shortcut::RunAndInsert
    } else {
        Shortcut::Run
    }
}

/// Single-key commands other than `Enter`.
const COMMAND_KEYS: [(&str, Shortcut); 6] = [
    ("j", Shortcut::FocusNext),
    ("ArrowDown", Shortcut::FocusNext),
    ("k", Shortcut::FocusPrev),
    ("ArrowUp", Shortcut::FocusPrev),
    ("a", Shortcut::InsertAbove),
    ("b", Shortcut::InsertBelow),
];

/// Plain command keys. Browser chords pass through, text entry keeps every key, and controls
/// that activate on `Enter` keep it.
fn command_key(key: &str, mods: Modifiers, tag: &str) -> Option<Shortcut> {
    let typing = matches!(tag, "INPUT" | "TEXTAREA" | "SELECT" | "OPTION");
    if typing || mods.ctrl_meta || mods.alt {
        return None;
    }
    if key == "Enter" {
        return (!matches!(tag, "BUTTON" | "SUMMARY")).then_some(Shortcut::EditCell);
    }
    COMMAND_KEYS
        .iter()
        .find_map(|&(k, action)| (k == key).then_some(action))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: [&str; 8] = [
        "j",
        "k",
        "a",
        "b",
        "ArrowDown",
        "ArrowUp",
        "Enter",
        "Escape",
    ];

    fn mods(shift: bool, ctrl_meta: bool, alt: bool) -> Modifiers {
        Modifiers {
            shift,
            ctrl_meta,
            alt,
        }
    }

    fn chords() -> [Modifiers; 4] {
        [
            Modifiers::default(),
            mods(true, false, false),
            mods(false, true, false),
            mods(false, false, true),
        ]
    }

    fn stage(tag: &str) -> KeyTarget<'_> {
        KeyTarget {
            tag,
            in_stage: true,
            in_link: false,
        }
    }

    fn assert_unclaimed(target: KeyTarget<'_>) {
        for key in KEYS {
            for m in chords() {
                assert_eq!(shortcut_for(key, m, target), None, "{key} {m:?} {target:?}");
            }
        }
    }

    #[test]
    fn nothing_is_claimed_outside_the_stage_including_body() {
        for tag in ["BODY", "HTML", "DIV", "BUTTON", "TEXTAREA"] {
            assert_unclaimed(KeyTarget {
                tag,
                in_stage: false,
                in_link: false,
            });
        }
    }

    #[test]
    fn links_keep_every_key_inside_and_outside_the_stage() {
        for in_stage in [false, true] {
            for tag in ["A", "SPAN"] {
                assert_unclaimed(KeyTarget {
                    tag,
                    in_stage,
                    in_link: true,
                });
            }
        }
    }

    #[test]
    fn command_keys_work_on_a_focused_cell() {
        let cases = [
            ("j", Shortcut::FocusNext),
            ("ArrowDown", Shortcut::FocusNext),
            ("k", Shortcut::FocusPrev),
            ("ArrowUp", Shortcut::FocusPrev),
            ("a", Shortcut::InsertAbove),
            ("b", Shortcut::InsertBelow),
            ("Enter", Shortcut::EditCell),
            ("Escape", Shortcut::Escape),
        ];
        for (key, want) in cases {
            let got = shortcut_for(key, Modifiers::default(), stage("SECTION"));
            assert_eq!(got, Some(want), "{key}");
        }
        assert_eq!(
            shortcut_for("x", Modifiers::default(), stage("SECTION")),
            None
        );
    }

    #[test]
    fn run_chords_and_escape_work_from_form_controls_inside_the_stage() {
        let t = stage("TEXTAREA");
        let run = |m| shortcut_for("Enter", m, t);
        assert_eq!(run(mods(true, false, true)), Some(Shortcut::RunAndAdvance));
        assert_eq!(run(mods(false, true, false)), Some(Shortcut::Run));
        assert_eq!(run(mods(false, false, true)), Some(Shortcut::RunAndInsert));
        assert_eq!(
            shortcut_for("Escape", Modifiers::default(), t),
            Some(Shortcut::Escape)
        );
    }

    #[test]
    fn typing_and_browser_chords_are_left_alone() {
        for tag in ["INPUT", "TEXTAREA", "SELECT", "OPTION"] {
            for key in ["j", "a", "ArrowDown", "Enter"] {
                assert_eq!(shortcut_for(key, Modifiers::default(), stage(tag)), None);
            }
        }
        for m in [mods(false, true, false), mods(false, false, true)] {
            assert_eq!(shortcut_for("a", m, stage("SECTION")), None);
        }
        for tag in ["BUTTON", "SUMMARY"] {
            assert_eq!(
                shortcut_for("Enter", Modifiers::default(), stage(tag)),
                None
            );
        }
    }
}

#[cfg(test)]
mod chord_tag_pins_504 {
    use super::*;
    fn mods(shift: bool, ctrl_meta: bool, alt: bool) -> Modifiers {
        Modifiers {
            shift,
            ctrl_meta,
            alt,
        }
    }

    fn stage(tag: &str) -> KeyTarget<'_> {
        KeyTarget {
            tag,
            in_stage: true,
            in_link: false,
        }
    }

    #[test]
    fn modified_enter_chords_resolve_on_button_summary_and_input() {
        let got = shortcut_for("Enter", mods(true, false, false), stage("BUTTON"));
        assert_eq!(got, Some(Shortcut::RunAndAdvance));
        let got = shortcut_for("Enter", mods(false, true, false), stage("SUMMARY"));
        assert_eq!(got, Some(Shortcut::Run));
        let got = shortcut_for("Enter", mods(false, false, true), stage("INPUT"));
        assert_eq!(got, Some(Shortcut::RunAndInsert));
    }
}
