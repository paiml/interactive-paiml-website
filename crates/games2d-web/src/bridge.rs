//! Pure state behind `window.__paimlSim` (`SIM-BRIDGE-001`), native-testable.

/// Manual-step and size-override state the sim bridge exposes to the host.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BridgeState {
    /// True when the host drives time through `step`.
    pub manual: bool,
    /// Explicit render size; `None` means the canvas rect is used.
    pub size: Option<(u32, u32)>,
    /// Manual time advanced so far, in seconds.
    pub elapsed: f64,
}

impl BridgeState {
    /// Enable or disable manual stepping.
    pub fn set_manual(&mut self, enabled: bool) {
        self.manual = enabled;
    }

    /// Set the size override; a zero width or height clears it.
    pub fn set_size(&mut self, w: u32, h: u32) {
        self.size = (w > 0 && h > 0).then_some((w, h));
    }

    /// Advance by `dt` seconds when manual; returns the advance count (1, or 0 when not manual).
    pub fn step(&mut self, dt: f64) -> u32 {
        if !self.manual {
            return 0;
        }
        self.elapsed += dt;
        1
    }
}

/// Canvas attribute that marks the export target (`window.__paimlSim` binds to it).
pub const EXPORT_TARGET_ATTR: &str = "data-sim-export-target";

/// Index of the export-target candidate: the first whose attribute value is `""` or `"true"`.
/// `None` when no candidate is marked.
pub fn export_target_index(attrs: &[Option<&str>]) -> Option<usize> {
    attrs.iter().position(|a| matches!(a, Some("" | "true")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_target_is_none_without_candidates_or_marks() {
        assert_eq!(export_target_index(&[]), None);
        assert_eq!(export_target_index(&[None, Some("false"), Some("0")]), None);
    }

    #[test]
    fn export_target_is_first_marked_candidate() {
        assert_eq!(export_target_index(&[None, Some("")]), Some(1));
        assert_eq!(export_target_index(&[Some("true"), Some("")]), Some(0));
        assert_eq!(
            export_target_index(&[Some("false"), None, Some("true")]),
            Some(2)
        );
    }

    #[test]
    fn default_is_manual_off_no_size_and_no_time() {
        let s = BridgeState::default();
        assert!(!s.manual);
        assert_eq!(s.size, None);
        assert_eq!(s.elapsed, 0.0);
    }

    #[test]
    fn set_manual_toggles_both_ways() {
        let mut s = BridgeState::default();
        s.set_manual(true);
        assert!(s.manual);
        s.set_manual(false);
        assert!(!s.manual);
    }

    #[test]
    fn set_size_overrides_and_zero_width_or_height_clears() {
        let mut s = BridgeState::default();
        s.set_size(1920, 1080);
        assert_eq!(s.size, Some((1920, 1080)));
        s.set_size(0, 720);
        assert_eq!(s.size, None);
        s.set_size(3840, 2160);
        s.set_size(640, 0);
        assert_eq!(s.size, None);
        s.set_size(3840, 2160);
        s.set_size(0, 0);
        assert_eq!(s.size, None);
        s.set_size(1, 1);
        assert_eq!(s.size, Some((1, 1)));
        s.set_size(1, 720);
        assert_eq!(s.size, Some((1, 720)));
        s.set_size(640, 1);
        assert_eq!(s.size, Some((640, 1)));
    }

    #[test]
    fn step_is_ignored_when_not_manual() {
        let mut s = BridgeState::default();
        assert_eq!(s.step(0.5), 0);
        assert_eq!(s.elapsed, 0.0);
    }

    #[test]
    fn step_counts_and_accumulates_time_when_manual() {
        let mut s = BridgeState::default();
        s.set_manual(true);
        assert_eq!(s.step(0.25), 1);
        assert_eq!(s.step(0.5), 1);
        assert_eq!(s.elapsed, 0.75);
        s.set_manual(false);
        assert_eq!(s.step(0.5), 0);
        assert_eq!(s.elapsed, 0.75);
        // Precedent bind_manual_and_size never resets time on toggle: elapsed is kept across off/on.
        s.set_manual(true);
        assert_eq!(s.elapsed, 0.75);
        assert_eq!(s.step(0.25), 1);
        assert_eq!(s.elapsed, 1.0);
    }
}
