//! `webos-web`: Live browser WASM adapter for the Glass Kernel metered POSIX Web OS.

#![forbid(unsafe_code)]

pub mod scene;

#[cfg(target_arch = "wasm32")]
mod dom;

use scene::{build_webos_scene, DrawOp};
use sim_contract_core::{
    decode_url, digest_hex, encode_url_or_file, sha256_hex, CommandCap, EncodedState, SimProduct,
};
use webos_core::GlassKernel;

/// Five curated presets demonstrating the Pixar hook and adversarial sandbox guarantees.
pub const WEBOS_PRESETS: &[(&str, &str)] = &[
    ("pixar-hook", "cat /var/log/access.log | grep 500 | wc -l"),
    ("sigpipe", "yes | head -n 5"),
    ("fork-bomb", ":(){ :|:& };:"),
    ("vfs-bomb", "dd bs=1024 count=524288 of=/tmp/bomb.img"),
    ("deadlock", "__deadlock__"),
];

const MAX_LOG_CHARS: usize = 3072;

/// Pure-Rust interactive state controller for the Glass Kernel browser stage.
#[derive(Clone, Debug)]
pub struct WebOsApp {
    pub kernel: GlassKernel,
    pub playing: bool,
    pub anim_t: f64,
    pub steps: u64,
    pub scenario_idx: usize,
    pub last_cmd: String,
    pub last_exit_code: i32,
    pub last_gas: u32,
    pub terminal_log: String,
    /// Pre-filled shell command decoded from a `sim-state-v1` `#s=...` `script` field
    /// (`script_armed == false` always — NEVER auto-executed on decode!).
    pub pending_script: Option<String>,
}

impl WebOsApp {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut app = Self {
            kernel: GlassKernel::new(seed),
            playing: true,
            anim_t: 0.0,
            steps: 0,
            scenario_idx: 0,
            last_cmd: String::new(),
            last_exit_code: 0,
            last_gas: 0,
            terminal_log: String::new(),
            pending_script: None,
        };
        app.run_preset(0);
        app
    }

    /// Execute one of the 5 curated presets by index (modulo preset count).
    pub fn run_preset(&mut self, idx: usize) {
        self.scenario_idx = idx % WEBOS_PRESETS.len();
        let (_, cmd) = WEBOS_PRESETS[self.scenario_idx];
        self.run_command(cmd);
    }

    /// Cycle to the next scenario preset.
    pub fn cycle_scenario(&mut self) {
        self.run_preset(self.scenario_idx + 1);
    }

    /// Current scenario button label (ASCII-only).
    #[must_use]
    pub fn scenario_label(&self) -> String {
        let (slug, _) = WEBOS_PRESETS[self.scenario_idx % WEBOS_PRESETS.len()];
        format!("Scenario: {slug}")
    }

    /// Execute a POSIX command or special `__deadlock__` falsifier inside the metered kernel.
    pub fn run_command(&mut self, raw: &str) {
        let cmd = raw.trim();
        if cmd.is_empty() {
            return;
        }
        let out = if cmd == "__deadlock__" {
            self.last_cmd = "pipe-deadlock (cooperative scheduler check)".into();
            self.kernel.simulate_pipe_deadlock()
        } else {
            self.last_cmd = cmd.to_string();
            self.kernel.exec_command(cmd)
        };
        self.last_exit_code = out.exit_code;
        self.last_gas = out.gas_used;
        self.steps += 1;

        let mut block = format!("$ {}\n", self.last_cmd);
        if !out.stdout.is_empty() {
            block.push_str(&out.stdout);
        }
        if !out.stderr.is_empty() {
            block.push_str(&out.stderr);
        }
        if let Some(f) = &out.fault {
            block.push_str(&format!(
                "[{f}] exit={} gas={}\n",
                out.exit_code, out.gas_used
            ));
        } else {
            block.push_str(&format!(
                "[ok] exit={} gas={}\n",
                out.exit_code, out.gas_used
            ));
        }
        self.terminal_log.push_str(&block);
        if self.terminal_log.len() > MAX_LOG_CHARS {
            let cut = self.terminal_log.len() - MAX_LOG_CHARS;
            // Search bytes: `cut` may fall inside a multi-byte char, a newline never does.
            let split = self.terminal_log.as_bytes()[cut..]
                .iter()
                .position(|b| *b == b'\n')
                .map_or(0, |o| cut + o + 1);
            self.terminal_log.drain(..split);
        }
    }

    /// Reset kernel state cleanly and re-run the opening Pixar viral hook.
    pub fn reset(&mut self) {
        let seed = self.kernel.seed;
        *self = Self::new(seed);
    }

    /// Advance animation & kernel tick deterministically.
    pub fn step_deterministic(&mut self, dt_s: f64) {
        let dt = dt_s.clamp(0.0, 0.25);
        self.anim_t += dt;
        self.kernel.step_tick(dt);
        self.steps += 1;
    }

    /// Deterministic jump to target timestamp `t_s` for headless frame capture.
    pub fn step_to(&mut self, t_s: f64) {
        let target = t_s.max(0.0);
        self.reset();
        let ticks = (target * 60.0).round() as usize;
        for _ in 0..ticks.min(1800) {
            self.step_deterministic(1.0 / 60.0);
        }
    }

    /// Apply key=value parameter overrides from `window.__paimlSim.setParams`.
    pub fn apply_params(&mut self, spec: &str) {
        for part in spec.split([';', '&', '\n']) {
            if let Some((k, v)) = part.split_once('=') {
                self.apply_param(k.trim(), v.trim());
            }
        }
    }

    fn apply_param(&mut self, key: &str, val: &str) {
        match key {
            "preset" => self.apply_preset_param(val),
            "cmd" => self.run_command(val),
            "seed" => self.apply_seed_param(val),
            "pids_max" => {
                let fallback = self.kernel.cgroup.pids_max;
                let wanted = val.parse::<usize>().ok();
                self.kernel.cgroup.pids_max =
                    wanted.map_or(fallback, |p| p.clamp(4, webos_core::MAX_PROCS));
            }
            _ => {}
        }
    }

    fn apply_seed_param(&mut self, val: &str) {
        if let Ok(seed) = val.parse::<u64>() {
            self.kernel = GlassKernel::new(seed);
            self.run_preset(self.scenario_idx);
        }
    }

    /// Run a preset named by index or by slug.
    fn apply_preset_param(&mut self, val: &str) {
        let named = WEBOS_PRESETS.iter().position(|(s, _)| *s == val);
        if let Some(i) = val.parse::<usize>().ok().or(named) {
            self.run_preset(i);
        }
    }

    /// Encode current state into a canonical `sim-state-v1` `#s=...` URL fragment.
    #[must_use]
    pub fn export_url_hash(&self) -> String {
        encoded_to_hash(encode_url_or_file(&self.kernel.export_state()).expect("canonical state"))
    }

    /// Import a `sim-state-v1` `#s=...` URL fragment (strictly non-autorun for `script`).
    /// When a non-empty `script` is present, pre-fills `pending_script` without executing it.
    pub fn import_url_hash(&mut self, hash: &str) -> Result<(), sim_contract_core::ContractError> {
        let state = decode_url(hash)?;
        let prefill = state
            .script
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        self.kernel.import_state(&state)?;
        self.pending_script = prefill;
        Ok(())
    }

    #[must_use]
    pub fn state_hash_hex(&self) -> String {
        digest_hex(&self.kernel.state_hash())
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        let snap = self.kernel.snapshot();
        if let Some(f) = snap.last_fault {
            format!(
                "GUARD: {f:?} | oom={} reaped={}",
                snap.oom_kills, snap.reaped_zombies
            )
        } else {
            format!(
                "OK: gas={} exit={} sha={}",
                self.last_gas,
                self.last_exit_code,
                &self.state_hash_hex()[..12]
            )
        }
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        let snap = self.kernel.snapshot();
        format!(
            "pids={} pipes={} zram={:.2}x mem={:.1}%",
            snap.active_pids.len(),
            snap.pipe_fills.len(),
            snap.zram_compression_ratio,
            snap.cgroup_mem_ratio * 100.0
        )
    }

    #[must_use]
    pub fn scene(&self) -> Vec<DrawOp> {
        let snap = self.kernel.snapshot();
        build_webos_scene(&snap, self.anim_t, &self.last_cmd)
    }
}

fn domain_hash_list(domain: &str, items: &[String]) -> String {
    let mut buf = Vec::with_capacity(64 + items.len() * 72);
    buf.extend_from_slice(domain.as_bytes());
    buf.push(0u8);
    buf.extend_from_slice(&(items.len() as u64).to_le_bytes());
    for item in items {
        buf.extend_from_slice(&(item.len() as u64).to_le_bytes());
        buf.extend_from_slice(item.as_bytes());
        buf.push(0u8);
    }
    sha256_hex(&buf)
}

/// Compute deterministic TF-1 `(behavior_state_hash, behavior_frame_hash)` for a scenario preset.
#[must_use]
pub fn behavioral_hashes(
    seed: u64,
    preset_idx: usize,
    beat_times: &[f64],
    duration_s: f64,
) -> (String, String) {
    let mut beats = Vec::with_capacity(beat_times.len());
    for &t in beat_times {
        let mut app = WebOsApp::new(seed);
        app.run_preset(preset_idx);
        let ticks = (t.max(0.0) * 10.0).round() as usize;
        for _ in 0..ticks {
            app.step_deterministic(0.1);
        }
        beats.push(app.state_hash_hex());
    }
    let mut frames = Vec::with_capacity(5);
    for frac in [0.1, 0.3, 0.5, 0.7, 0.9] {
        let mut app = WebOsApp::new(seed);
        app.run_preset(preset_idx);
        let ticks = (duration_s * frac * 10.0).round() as usize;
        for _ in 0..ticks {
            app.step_deterministic(0.1);
        }
        frames.push(sha256_hex(format!("{:?}", app.scene()).as_bytes()));
    }
    (
        domain_hash_list("sim-behavior-state-v1", &beats),
        domain_hash_list("sim-behavior-frame-v1", &frames),
    )
}

fn encoded_to_hash(enc: EncodedState) -> String {
    match enc {
        EncodedState::Url(frag) => frag,
        EncodedState::File(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_scene_and_url_hash_round_trip() {
        let mut app = WebOsApp::new(7001);
        assert_eq!(app.last_exit_code, 0);
        assert!(app.terminal_log.contains("3\n"));
        assert!(app.invariant_readout().starts_with("OK:"));
        assert!(app.invariant_readout().is_ascii());
        assert!(app.metric_readout().is_ascii());
        assert_eq!(app.scenario_label(), "Scenario: pixar-hook");

        // Exercise all 5 presets + empty command + scene rendering
        app.run_command("   ");
        for i in 0..WEBOS_PRESETS.len() {
            app.run_preset(i);
            let ops = app.scene();
            assert!(!ops.is_empty());
        }
        assert!(app.invariant_readout().starts_with("GUARD:"));
        app.cycle_scenario();
        assert_eq!(app.scenario_idx, 0);

        // Exercise empty-pipes branch of draw_pipes and long terminal truncation
        let fresh = GlassKernel::new(1);
        let empty_ops = build_webos_scene(&fresh.snapshot(), 0.5, "idle");
        assert!(!empty_ops.is_empty());
        for _ in 0..45 {
            app.run_command(
                "echo 0123456789abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopqrstuvwxyz",
            );
        }
        assert!(app.terminal_log.len() <= MAX_LOG_CHARS + 256);

        // Deterministic step & step_to
        app.step_to(0.5);
        let h1 = app.state_hash_hex();
        app.step_to(0.5);
        assert_eq!(h1, app.state_hash_hex());

        // URL hash round-trip + invalid hash refusal + non-autorun script pre-fill
        let frag = app.export_url_hash();
        assert!(frag.starts_with("#s="));
        assert!(encoded_to_hash(EncodedState::File(vec![1])).is_empty());
        app.import_url_hash(&frag).expect("valid hash imports");
        assert!(app.pending_script.is_none());
        assert!(app.import_url_hash("#s=bad!!!").is_err());

        let mut st_with_script = app.kernel.export_state();
        st_with_script.script = Some("echo hello_world".into());
        let ticks_before = app.kernel.sim_tick;
        let script_frag =
            encoded_to_hash(encode_url_or_file(&st_with_script).expect("encode script state"));
        app.import_url_hash(&script_frag)
            .expect("script state imports without auto-running");
        assert_eq!(app.pending_script.as_deref(), Some("echo hello_world"));
        assert_eq!(
            app.kernel.sim_tick, ticks_before,
            "script MUST NOT auto-run on decode"
        );

        // Params dispatch + invalid param values + all ProcState colors
        app.apply_params(
            "preset=sigpipe;preset=nonexistent;pids_max=16;pids_max=bad;seed=7002;seed=bad;cmd=pwd;unknown=1;bare",
        );
        app.apply_params("preset=2");
        assert_eq!(app.kernel.seed, 7002);
        let mut snap = app.kernel.snapshot();
        snap.last_fault = None;
        snap.last_signal = Some("SIGPIPE".into());
        snap.active_pids = vec![
            webos_core::PidTelemetry {
                pid: 1,
                ppid: 0,
                name: "init".into(),
                state: webos_core::ProcState::Running,
            },
            webos_core::PidTelemetry {
                pid: 2,
                ppid: 1,
                name: "sh".into(),
                state: webos_core::ProcState::Exited(0),
            },
            webos_core::PidTelemetry {
                pid: 3,
                ppid: 2,
                name: "cat".into(),
                state: webos_core::ProcState::BlockedRead(1),
            },
            webos_core::PidTelemetry {
                pid: 4,
                ppid: 2,
                name: "dead".into(),
                state: webos_core::ProcState::Zombie(1),
            },
        ];
        assert!(!build_webos_scene(&snap, 1.0, "test").is_empty());

        // TF-1 behavioral fingerprint determinism & scenario isolation
        let (bs1, bf1) = behavioral_hashes(7001, 0, &[0.0, 6.0, 12.0], 12.0);
        let (bs2, bf2) = behavioral_hashes(7001, 0, &[0.0, 6.0, 12.0], 12.0);
        let (fs1, ff1) = behavioral_hashes(7001, 2, &[0.0, 5.0, 10.0], 10.0);
        assert_eq!((&bs1, &bf1), (&bs2, &bf2));
        assert_ne!(bs1, fs1);
        assert_ne!(bf1, ff1);
        eprintln!("FP webos baseline={bs1}:{bf1} probe={fs1}:{ff1}");
    }

    /// A log of multi-byte output longer than the limit is trimmed at a line, never inside a char.
    #[test]
    fn non_ascii_log_trims_without_a_panic() {
        let mut app = WebOsApp::new(7001);
        for pad in 0..60 {
            app.run_command(&format!("echo {}{}", "a".repeat(pad), "日é".repeat(200)));
        }
        assert!(app.terminal_log.len() <= MAX_LOG_CHARS);
        assert!(app.terminal_log.ends_with('\n'));
        assert!(app.terminal_log.contains("日é日é"));
    }

    #[test]
    fn scene_says_the_zram_is_simulated() {
        let app = WebOsApp::new(7001);
        let texts = app
            .scene()
            .into_iter()
            .filter(|op| format!("{op:?}").contains("ZRAM"))
            .map(|op| format!("{op:?}").to_lowercase())
            .collect::<Vec<_>>();
        assert_eq!(texts.len(), 2);
        assert!(texts.iter().all(|t| t.contains("simulated zram")));
    }
}
