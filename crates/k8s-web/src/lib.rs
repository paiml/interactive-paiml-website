//! `k8s-web`: Live browser WASM adapter for the Living Rack Kubernetes Control Loop.

#![forbid(unsafe_code)]

pub mod scene;

#[cfg(target_arch = "wasm32")]
mod dom;

use k8s_core::{Hpa, K8sCluster, Pod, PodDisruptionBudget, PodPhase, ProbeState, Resources};
use scene::{build_k8s_scene, DrawOp};
use sim_contract_core::{
    decode_url, digest_hex, encode_url_or_file, sha256_hex, EncodedState, ManifestCap, SimProduct,
};
use std::collections::BTreeMap;

/// Five curated Kubernetes failure & control-loop scenarios.
pub const K8S_SCENARIOS: &[(&str, &str)] = &[
    ("surge-3x", "3x Traffic Surge (HPA)"),
    ("rolling-update", "Zero-Drop Rolling Update"),
    ("inject-oom", "Inject OOMKill Cascade"),
    ("pdb-deadlock", "PDB Eviction Deadlock"),
    ("gpu-gang", "4-GPU Gang Unschedulable"),
];

const MAX_LOG_CHARS: usize = 3072;

/// Pure-Rust interactive state controller for the Living Rack browser stage.
#[derive(Clone, Debug)]
pub struct K8sApp {
    pub cluster: K8sCluster,
    pub playing: bool,
    pub steps: u64,
    pub scenario_idx: usize,
    pub event_log: String,
    pub damped_gauges: [[f64; 3]; 3],
}

impl K8sApp {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut cluster = K8sCluster::new_default(seed);
        cluster.upsert_hpa(Hpa {
            name: "api-hpa".into(),
            target_deployment: "api".into(),
            min_replicas: 2,
            max_replicas: 9,
            target_cpu_pct: 60,
            stabilization_window_s: 30.0,
            last_scale_up_s: -100.0,
            last_scale_down_s: -100.0,
        });
        cluster.step_tick(0.5);
        cluster.dropped_requests = 0;
        let snap = cluster.snapshot();
        let mut damped_gauges = [[0.0; 3]; 3];
        for (i, n) in snap.nodes.iter().take(3).enumerate() {
            damped_gauges[i] = [n.cpu_ratio, n.mem_ratio, n.gpu_ratio];
        }
        Self {
            cluster,
            playing: true,
            steps: 1,
            scenario_idx: 0,
            event_log: "Living Rack control loop booted: 3 nodes, api deployment rev=1 ready.\n"
                .into(),
            damped_gauges,
        }
    }

    fn damp_gauges(&mut self, alpha: f64) {
        let snap = self.cluster.snapshot();
        let a = alpha.clamp(0.05, 1.0);
        for (i, n) in snap.nodes.iter().take(3).enumerate() {
            let target = [n.cpu_ratio, n.mem_ratio, n.gpu_ratio];
            for c in 0..3 {
                self.damped_gauges[i][c] += (target[c] - self.damped_gauges[i][c]) * a;
            }
        }
    }

    fn log(&mut self, msg: &str) {
        self.event_log.push_str(msg);
        self.event_log.push('\n');
        if self.event_log.len() > MAX_LOG_CHARS {
            let cut = self.event_log.len() - MAX_LOG_CHARS;
            let split = self.event_log[cut..]
                .find('\n')
                .map_or(cut, |o| cut + o + 1);
            self.event_log.drain(..split);
        }
    }

    /// Trigger one of the 5 curated Kubernetes scenarios.
    pub fn trigger_scenario(&mut self, idx: usize) {
        self.scenario_idx = idx % K8S_SCENARIOS.len();
        match self.scenario_idx {
            0 => self.run_hpa_surge(),
            1 => self.run_rollout(),
            2 => self.run_oom_spike(),
            3 => self.run_pdb_eviction(),
            _ => self.run_gang_pod(),
        }
    }

    fn step_once(&mut self, dt_s: f64) {
        self.cluster.step_tick(dt_s);
        self.steps += 1;
    }

    /// Running and ready pods, at least 1.
    fn ready_pods(&self) -> usize {
        self.cluster
            .pods
            .values()
            .filter(|p| p.phase == PodPhase::Running && p.probes.ready)
            .count()
            .max(1)
    }

    fn run_hpa_surge(&mut self) {
        self.cluster.mem_per_rps_mib = 1.0;
        self.cluster.traffic_rps = 360.0;
        for _ in 0..3 {
            self.step_once(1.0);
        }
        let reps = self.cluster.deployments["api"].replicas;
        self.log(&format!(
            "[HPA] 3x surge (360 rps): scaled api deployment to {reps} replicas"
        ));
    }

    fn run_rollout(&mut self) {
        let next_rev = self.cluster.deployments["api"].image_rev + 1;
        let reps = self.cluster.deployments["api"].replicas;
        let manifest = format!("deployment api {reps} {next_rev}\n");
        let _ = self.cluster.apply_manifest(&manifest);
        self.step_once(1.0);
        self.log(&format!(
            "[Rollout] api -> rev {next_rev} (maxSurge=1, maxUnavailable=0, dropped={})",
            self.cluster.dropped_requests
        ));
    }

    fn run_oom_spike(&mut self) {
        let ready = self.ready_pods() as f64;
        self.cluster.traffic_rps = (ready * 300.0).max(900.0);
        self.cluster.mem_per_rps_mib = 6.0;
        self.step_once(1.0);
        self.log("[OOMKill] memory spike exceeded 1024 MiB cgroup limit -> CrashLoopBackOff");
    }

    fn run_pdb_eviction(&mut self) {
        let ready = self.ready_pods() as u32;
        self.cluster.upsert_pdb(PodDisruptionBudget {
            name: "api-pdb".into(),
            label_key: "app".into(),
            label_val: "api".into(),
            min_available: ready,
            blocked_evictions: 0,
        });
        let pod_name = self.cluster.pods.keys().next().cloned().unwrap_or_default();
        let res = self.cluster.try_evict_pod(&pod_name);
        self.log(&format!(
            "[PDB] evict {pod_name} (minAvailable={ready}): {res:?}"
        ));
    }

    fn run_gang_pod(&mut self) {
        let mut labels = BTreeMap::new();
        labels.insert("app".into(), "llm-train".into());
        self.cluster.submit_standalone_pod(Pod {
            name: format!("train-gang-4gpu-{}", self.steps),
            owner_deployment: None,
            image_rev: 1,
            labels,
            tolerations: Vec::new(),
            requests: Resources {
                cpu_milli: 2000,
                mem_mib: 4096,
                gpus: 4,
            },
            limits: Resources {
                cpu_milli: 4000,
                mem_mib: 8192,
                gpus: 4,
            },
            actual_cpu_milli: 0,
            actual_mem_mib: 0,
            node: None,
            phase: PodPhase::Pending,
            probes: ProbeState::default(),
            restarts: 0,
            backoff_remaining_s: 0.0,
            last_backoff_s: 0.0,
            drain_remaining_s: 0.0,
            unschedulable_reason: None,
        });
        self.step_once(0.5);
        self.log("[Scheduler] 4-GPU gang pod held Pending: insufficient nvidia.com/gpu");
    }

    pub fn cycle_scenario(&mut self) {
        self.trigger_scenario(self.scenario_idx + 1);
    }

    #[must_use]
    pub fn scenario_label(&self) -> String {
        let (slug, _) = K8S_SCENARIOS[self.scenario_idx % K8S_SCENARIOS.len()];
        format!("Scenario: {slug}")
    }

    pub fn reset(&mut self) {
        let seed = self.cluster.seed;
        *self = Self::new(seed);
    }

    pub fn step_deterministic(&mut self, dt_s: f64) {
        let dt = dt_s.clamp(0.0, 1.0);
        self.cluster.step_tick(dt);
        self.damp_gauges(1.0 - (-8.0 * dt).exp());
        self.steps += 1;
    }

    pub fn step_to(&mut self, t_s: f64) {
        self.reset();
        let ticks = (t_s.max(0.0) * 10.0).round() as usize;
        for _ in 0..ticks.min(1200) {
            self.step_deterministic(0.1);
        }
    }

    pub fn apply_params(&mut self, spec: &str) {
        for part in spec.split([';', '&', '\n']) {
            if let Some((k, v)) = part.split_once('=') {
                self.apply_param(k.trim(), v.trim());
            }
        }
    }

    fn apply_param(&mut self, key: &str, val: &str) {
        match key {
            "scenario" | "preset" => self.apply_scenario_param(val),
            "traffic_rps" => self.apply_traffic_param(val),
            "seed" => {
                if let Ok(seed) = val.parse::<u64>() {
                    *self = Self::new(seed);
                }
            }
            _ => {}
        }
    }

    fn apply_traffic_param(&mut self, val: &str) {
        if let Ok(rps) = val.parse::<f64>() {
            self.cluster.traffic_rps = rps.clamp(0.0, 2000.0);
        }
    }

    /// Run a scenario named by index or by slug.
    fn apply_scenario_param(&mut self, val: &str) {
        let named = K8S_SCENARIOS.iter().position(|(s, _)| *s == val);
        if let Some(i) = val.parse::<usize>().ok().or(named) {
            self.trigger_scenario(i);
        }
    }

    #[must_use]
    pub fn export_url_hash(&self) -> String {
        encoded_to_hash(encode_url_or_file(&self.cluster.export_state()).expect("canonical state"))
    }

    pub fn import_url_hash(&mut self, hash: &str) -> Result<(), sim_contract_core::ContractError> {
        let state = decode_url(hash)?;
        self.cluster.import_state(&state)
    }

    #[must_use]
    pub fn state_hash_hex(&self) -> String {
        digest_hex(&self.cluster.state_hash())
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        let ready = self
            .cluster
            .pods
            .values()
            .filter(|p| p.phase == PodPhase::Running && p.probes.ready)
            .count();
        let oom = self
            .cluster
            .pods
            .values()
            .filter(|p| p.phase == PodPhase::CrashLoopBackOff)
            .count();
        if oom > 0 {
            format!(
                "ALERT: crashloop={oom} ready={ready} dropped={}",
                self.cluster.dropped_requests
            )
        } else {
            format!(
                "OK: ready={ready} dropped={} rev={} sha={}",
                self.cluster.dropped_requests,
                self.cluster.etcd.revision,
                &self.state_hash_hex()[..10]
            )
        }
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        format!(
            "rps={:.0} pods={} served={} shocks={}",
            self.cluster.traffic_rps,
            self.cluster.pods.len(),
            self.cluster.served_requests,
            self.cluster.shockwaves.len()
        )
    }

    #[must_use]
    pub fn scene(&self) -> Vec<DrawOp> {
        let snap = self.cluster.snapshot();
        build_k8s_scene(&snap, self.cluster.traffic_rps, &self.damped_gauges)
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

/// Compute deterministic TF-1 `(behavior_state_hash, behavior_frame_hash)` for a Kubernetes scenario.
#[must_use]
pub fn behavioral_hashes(
    seed: u64,
    scenario_idx: usize,
    beat_times: &[f64],
    duration_s: f64,
) -> (String, String) {
    let mut beats = Vec::with_capacity(beat_times.len());
    for &t in beat_times {
        let mut app = K8sApp::new(seed);
        app.trigger_scenario(scenario_idx);
        let ticks = (t.max(0.0) * 5.0).round() as usize;
        for _ in 0..ticks {
            app.step_deterministic(0.2);
        }
        beats.push(app.state_hash_hex());
    }
    let mut frames = Vec::with_capacity(5);
    for frac in [0.1, 0.3, 0.5, 0.7, 0.9] {
        let mut app = K8sApp::new(seed);
        app.trigger_scenario(scenario_idx);
        let ticks = (duration_s * frac * 5.0).round() as usize;
        for _ in 0..ticks {
            app.step_deterministic(0.2);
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
    fn k8s_scenarios_scene_and_url_round_trip() {
        let mut app = K8sApp::new(7002);
        assert!(app.invariant_readout().starts_with("OK:"));
        assert!(app.invariant_readout().is_ascii());
        assert!(app.metric_readout().is_ascii());
        assert_eq!(app.scenario_label(), "Scenario: surge-3x");
        assert!(!app.scene().is_empty());

        for i in 0..K8S_SCENARIOS.len() {
            app.trigger_scenario(i);
            let ops = app.scene();
            assert!(!ops.is_empty());
        }
        app.trigger_scenario(2);
        assert!(app.invariant_readout().starts_with("ALERT:"));
        app.cycle_scenario();

        // Force event log trimming + memory_pressure & dropped_requests visual branches
        app.cluster.dropped_requests = 5;
        for node in app.cluster.nodes.values_mut() {
            node.memory_pressure = true;
        }
        assert!(!app.scene().is_empty());
        for i in 0..50 {
            app.log(&format!(
                "event {i}: 0123456789abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopqrstuvwxyz"
            ));
        }
        assert!(app.event_log.len() <= MAX_LOG_CHARS + 256);

        // Deterministic step_to
        app.step_to(1.0);
        let h1 = app.state_hash_hex();
        app.step_to(1.0);
        assert_eq!(h1, app.state_hash_hex());

        // URL hash round-trip + bad hash
        let frag = app.export_url_hash();
        assert!(frag.starts_with("#s="));
        assert!(encoded_to_hash(EncodedState::File(vec![1])).is_empty());
        app.import_url_hash(&frag).expect("imports hash");
        assert!(app.import_url_hash("#s=bad!!!").is_err());

        // Param dispatch + invalid param values + all PodPhase colors
        app.apply_params(
            "scenario=rolling-update;scenario=nonexistent;traffic_rps=220;traffic_rps=bad;seed=7009;seed=bad;unknown=1;bare",
        );
        app.apply_params("preset=1");
        assert_eq!(app.cluster.seed, 7009);
        let mut snap = app.cluster.snapshot();
        snap.dropped_requests = 0;
        snap.nodes[0].mem_ratio = 0.92;
        snap.pods.insert(
            0,
            k8s_core::PodBrickTelemetry {
                name: "drain-pod".into(),
                node: Some(snap.nodes[0].name.clone()),
                phase: PodPhase::Terminating,
                ready: false,
                image_rev: 1,
                cpu_milli: 200,
                mem_mib: 256,
                restarts: 0,
            },
        );
        snap.pods.insert(
            0,
            k8s_core::PodBrickTelemetry {
                name: "starting-pod".into(),
                node: Some(snap.nodes[0].name.clone()),
                phase: PodPhase::Running,
                ready: false,
                image_rev: 2,
                cpu_milli: 100,
                mem_mib: 128,
                restarts: 0,
            },
        );
        assert!(!build_k8s_scene(&snap, 120.0, &[]).is_empty());

        // TF-1 behavioral fingerprint determinism & scenario isolation
        let (bs1, bf1) = behavioral_hashes(7002, 0, &[0.0, 6.0, 12.0], 12.0);
        let (bs2, bf2) = behavioral_hashes(7002, 0, &[0.0, 6.0, 12.0], 12.0);
        let (fs1, ff1) = behavioral_hashes(7002, 2, &[0.0, 5.0, 10.0], 10.0);
        assert_eq!((&bs1, &bf1), (&bs2, &bf2));
        assert_ne!(bs1, fs1);
        assert_ne!(bf1, ff1);
        eprintln!("FP k8s baseline={bs1}:{bf1} probe={fs1}:{ff1}");
    }
}

#[cfg(test)]
mod traffic_rps_clamp_edges {
    use super::*;

    fn rps_after(val: &str) -> f64 {
        let mut app = K8sApp::new(7002);
        app.apply_params(&format!("traffic_rps={val}"));
        app.cluster.traffic_rps
    }

    fn near(actual: f64, expected: f64) -> bool {
        (actual - expected).abs() < 1e-9
    }

    #[test]
    fn rps_ceiling_2000_at_over_under() {
        assert!(near(rps_after("2000"), 2000.0));
        assert!(near(rps_after("2000.5"), 2000.0));
        assert!(near(rps_after("1999.5"), 1999.5));
    }

    #[test]
    fn rps_floor_zero_and_minus_five() {
        assert!(near(rps_after("0"), 0.0));
        assert!(near(rps_after("-5"), 0.0));
    }
}
