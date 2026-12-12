//! Deterministic Kubernetes control plane (`kube-scheduler`, `controller-manager`,
//! Deployment rolling update, HPA, PDB deadlock, probes, OOMKill -> CrashLoopBackOff,
//! node pressure eviction, NetworkPolicy) + Pixar Living Rack telemetry & `SimProduct`.

use std::collections::BTreeMap;

use sim_contract_core::{
    sha256, Camera3dCap, CameraState, CheckResult, ContractError, ControlSpec, ManifestCap,
    ManifestDiff, ProductMeta, SimProduct, SimStateV1,
};

use crate::etcd::EtcdStore;

/// Compute / memory / GPU resource vector.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Resources {
    pub cpu_milli: u32,
    pub mem_mib: u32,
    pub gpus: u32,
}

/// Node taint effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaintEffect {
    NoSchedule,
    NoExecute,
}

/// Node scheduling taint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taint {
    pub key: String,
    pub value: String,
    pub effect: TaintEffect,
}

/// Pod toleration matching a node taint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toleration {
    pub key: String,
    pub value: String,
}

/// Cluster worker node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    pub labels: BTreeMap<String, String>,
    pub taints: Vec<Taint>,
    pub capacity: Resources,
    pub allocatable: Resources,
    pub memory_pressure: bool,
    pub cordoned: bool,
}

/// Pod lifecycle phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PodPhase {
    Pending,
    Running,
    Terminating,
    CrashLoopBackOff,
    OomKilled,
    Evicted,
}

/// Container readiness & liveness probe state machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProbeState {
    pub ready: bool,
    pub live: bool,
    pub startup_ticks_left: u32,
    pub consecutive_liveness_failures: u32,
    pub liveness_threshold: u32,
}

impl Default for ProbeState {
    fn default() -> Self {
        Self {
            ready: false,
            live: true,
            startup_ticks_left: 2,
            consecutive_liveness_failures: 0,
            liveness_threshold: 3,
        }
    }
}

/// Scheduled or pending Pod instance.
#[derive(Clone, Debug, PartialEq)]
pub struct Pod {
    pub name: String,
    pub owner_deployment: Option<String>,
    pub image_rev: u32,
    pub labels: BTreeMap<String, String>,
    pub tolerations: Vec<Toleration>,
    pub requests: Resources,
    pub limits: Resources,
    pub actual_cpu_milli: u32,
    pub actual_mem_mib: u32,
    pub node: Option<String>,
    pub phase: PodPhase,
    pub probes: ProbeState,
    pub restarts: u32,
    pub backoff_remaining_s: f64,
    pub last_backoff_s: f64,
    pub drain_remaining_s: f64,
    pub unschedulable_reason: Option<String>,
}

/// Declarative Deployment spec with rolling update parameters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deployment {
    pub name: String,
    pub replicas: u32,
    pub image_rev: u32,
    pub max_surge: u32,
    pub max_unavailable: u32,
    pub requests: Resources,
    pub limits: Resources,
    pub labels: BTreeMap<String, String>,
    pub tolerations: Vec<Toleration>,
}

/// HorizontalPodAutoscaler with stabilization window.
#[derive(Clone, Debug, PartialEq)]
pub struct Hpa {
    pub name: String,
    pub target_deployment: String,
    pub min_replicas: u32,
    pub max_replicas: u32,
    pub target_cpu_pct: u32,
    pub stabilization_window_s: f64,
    pub last_scale_up_s: f64,
    pub last_scale_down_s: f64,
}

/// PodDisruptionBudget guarding minimum available replicas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PodDisruptionBudget {
    pub name: String,
    pub label_key: String,
    pub label_val: String,
    pub min_available: u32,
    pub blocked_evictions: u32,
}

/// NetworkPolicy controlling traffic between labeled pods.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkPolicy {
    pub name: String,
    pub from_label: (String, String),
    pub to_label: (String, String),
    pub allow: bool,
}

/// Visual shockwave event for Pixar Living Rack rendering.
#[derive(Clone, Debug, PartialEq)]
pub struct ShockwaveEvent {
    pub at_s: f64,
    pub kind: &'static str,
    pub subject: String,
    pub detail: String,
}

/// Telemetry for a 3D server rack node.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeRackTelemetry {
    pub name: String,
    pub cpu_ratio: f64,
    pub mem_ratio: f64,
    pub gpu_ratio: f64,
    pub memory_pressure: bool,
}

/// Telemetry for a 3D Pod Tetris brick.
#[derive(Clone, Debug, PartialEq)]
pub struct PodBrickTelemetry {
    pub name: String,
    pub node: Option<String>,
    pub phase: PodPhase,
    pub ready: bool,
    pub image_rev: u32,
    pub cpu_milli: u32,
    pub mem_mib: u32,
    pub restarts: u32,
}

/// Active blue traffic ribbon flowing into a ready pod.
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficFlow {
    pub target_pod: String,
    pub rps: f64,
}

/// Pixar Living Rack telemetry snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct ClusterSnapshot {
    pub sim_time_s: f64,
    pub etcd_revision: u64,
    pub heartbeat_phase_rad: f64,
    pub nodes: Vec<NodeRackTelemetry>,
    pub pods: Vec<PodBrickTelemetry>,
    pub traffic_flows: Vec<TrafficFlow>,
    pub served_requests: u64,
    pub dropped_requests: u64,
    pub recent_shockwaves: Vec<ShockwaveEvent>,
}

/// Deterministic Kubernetes cluster simulation engine (`BTreeMap`-only).
#[derive(Clone, Debug)]
pub struct K8sCluster {
    pub seed: u64,
    pub sim_time_s: f64,
    pub traffic_rps: f64,
    pub mem_per_rps_mib: f64,
    pub cpu_per_rps_milli: f64,
    pub etcd: EtcdStore,
    pub nodes: BTreeMap<String, Node>,
    pub pods: BTreeMap<String, Pod>,
    pub deployments: BTreeMap<String, Deployment>,
    pub hpas: BTreeMap<String, Hpa>,
    pub pdbs: BTreeMap<String, PodDisruptionBudget>,
    pub netpols: BTreeMap<String, NetworkPolicy>,
    pub next_pod_seq: u32,
    pub served_requests: u64,
    pub dropped_requests: u64,
    pub shockwaves: Vec<ShockwaveEvent>,
    pub camera: CameraState,
}

impl Default for K8sCluster {
    fn default() -> Self {
        Self::new_default(42)
    }
}

impl K8sCluster {
    #[must_use]
    pub fn default_camera() -> CameraState {
        CameraState {
            pos: [7.5, 5.2, 9.0],
            target: [0.0, 1.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov: 45.0,
        }
    }

    #[must_use]
    pub fn new_default(seed: u64) -> Self {
        let mut cluster = Self {
            seed,
            sim_time_s: 0.0,
            traffic_rps: 120.0,
            mem_per_rps_mib: 3.0,
            cpu_per_rps_milli: 6.0,
            etcd: EtcdStore::default(),
            nodes: BTreeMap::new(),
            pods: BTreeMap::new(),
            deployments: BTreeMap::new(),
            hpas: BTreeMap::new(),
            pdbs: BTreeMap::new(),
            netpols: BTreeMap::new(),
            next_pod_seq: 1,
            served_requests: 0,
            dropped_requests: 0,
            shockwaves: Vec::new(),
            camera: Self::default_camera(),
        };

        for (name, gpus) in [("rack-a", 1), ("rack-b", 1), ("rack-c", 2)] {
            let cap = Resources {
                cpu_milli: 4000,
                mem_mib: 8192,
                gpus,
            };
            cluster.add_node(Node {
                name: name.to_string(),
                labels: BTreeMap::from([("zone".to_string(), name.to_string())]),
                taints: Vec::new(),
                capacity: cap,
                allocatable: cap,
                memory_pressure: false,
                cordoned: false,
            });
        }

        cluster.upsert_deployment(Deployment {
            name: "api".to_string(),
            replicas: 3,
            image_rev: 1,
            max_surge: 1,
            max_unavailable: 0,
            requests: Resources {
                cpu_milli: 500,
                mem_mib: 512,
                gpus: 0,
            },
            limits: Resources {
                cpu_milli: 1000,
                mem_mib: 1024,
                gpus: 0,
            },
            labels: BTreeMap::from([("app".to_string(), "api".to_string())]),
            tolerations: Vec::new(),
        });

        // Settle initial replicas into Ready state
        for _ in 0..3 {
            cluster.step_tick(1.0);
        }
        cluster
    }

    pub fn add_node(&mut self, node: Node) {
        let key = format!("/registry/nodes/{}", node.name);
        let val = format!(
            "cpu={} mem={} gpu={}",
            node.allocatable.cpu_milli, node.allocatable.mem_mib, node.allocatable.gpus
        );
        self.etcd.put(key, val);
        self.nodes.insert(node.name.clone(), node);
    }

    pub fn upsert_deployment(&mut self, dep: Deployment) {
        let key = format!("/registry/deployments/{}", dep.name);
        let val = format!("replicas={} rev={}", dep.replicas, dep.image_rev);
        self.etcd.put(key, val);
        self.deployments.insert(dep.name.clone(), dep);
    }

    pub fn upsert_hpa(&mut self, hpa: Hpa) {
        let key = format!("/registry/hpas/{}", hpa.name);
        self.etcd.put(
            key,
            format!(
                "target={} min={} max={} cpu={}%",
                hpa.target_deployment, hpa.min_replicas, hpa.max_replicas, hpa.target_cpu_pct
            ),
        );
        self.hpas.insert(hpa.name.clone(), hpa);
    }

    pub fn upsert_pdb(&mut self, pdb: PodDisruptionBudget) {
        let key = format!("/registry/pdbs/{}", pdb.name);
        self.etcd
            .put(key, format!("minAvailable={}", pdb.min_available));
        self.pdbs.insert(pdb.name.clone(), pdb);
    }

    pub fn upsert_netpol(&mut self, np: NetworkPolicy) {
        let key = format!("/registry/netpols/{}", np.name);
        self.etcd.put(key, format!("allow={}", np.allow));
        self.netpols.insert(np.name.clone(), np);
    }

    pub fn submit_standalone_pod(&mut self, pod: Pod) {
        let key = format!("/registry/pods/{}", pod.name);
        self.etcd.put(key, format!("{:?}", pod.phase));
        self.pods.insert(pod.name.clone(), pod);
    }

    /// Evaluate NetworkPolicy allow/deny matrix between two pods.
    #[must_use]
    pub fn can_communicate(&self, src_pod: &str, dst_pod: &str) -> bool {
        let (Some(src), Some(dst)) = (self.pods.get(src_pod), self.pods.get(dst_pod)) else {
            return false;
        };
        let matching_dst: Vec<&NetworkPolicy> = self
            .netpols
            .values()
            .filter(|np| dst.labels.get(&np.to_label.0) == Some(&np.to_label.1))
            .collect();
        if matching_dst.is_empty() {
            return true;
        }
        let mut allowed = false;
        for np in matching_dst {
            if src.labels.get(&np.from_label.0) == Some(&np.from_label.1) {
                if !np.allow {
                    return false;
                }
                allowed = true;
            }
        }
        allowed
    }

    /// Attempt to evict a pod while enforcing PodDisruptionBudget `minAvailable`.
    pub fn try_evict_pod(&mut self, pod_name: &str) -> Result<(), String> {
        let labels = self
            .pods
            .get(pod_name)
            .map(|p| p.labels.clone())
            .ok_or_else(|| format!("pod {pod_name} not found"))?;

        let pdb_names: Vec<String> = self.pdbs.keys().cloned().collect();
        for pname in pdb_names {
            let (k, v, min_av) = {
                let pdb = &self.pdbs[&pname];
                (
                    pdb.label_key.clone(),
                    pdb.label_val.clone(),
                    pdb.min_available,
                )
            };
            if labels.get(&k) == Some(&v) {
                let ready_count = self
                    .pods
                    .values()
                    .filter(|p| {
                        p.phase == PodPhase::Running
                            && p.probes.ready
                            && p.labels.get(&k) == Some(&v)
                    })
                    .count() as u32;
                if ready_count <= min_av {
                    self.pdbs.get_mut(&pname).expect("pdb").blocked_evictions += 1;
                    self.record_shockwave(
                        "PdbDeadlock",
                        pod_name,
                        format!("PDB {pname} minAvailable={min_av} blocked eviction"),
                    );
                    return Err(format!(
                        "Cannot evict pod {pod_name}: PDB {pname} deadlock (ready={ready_count} <= minAvailable={min_av})"
                    ));
                }
            }
        }

        let p = self.pods.get_mut(pod_name).expect("pod");
        p.phase = PodPhase::Evicted;
        p.probes.ready = false;
        p.node = None;
        self.etcd
            .put(format!("/registry/pods/{pod_name}"), "Evicted");
        self.record_shockwave("Evicted", pod_name, "pod evicted".to_string());
        Ok(())
    }

    fn record_shockwave(&mut self, kind: &'static str, subject: &str, detail: String) {
        self.shockwaves.push(ShockwaveEvent {
            at_s: self.sim_time_s,
            kind,
            subject: subject.to_string(),
            detail,
        });
        if self.shockwaves.len() > 32 {
            let drain = self.shockwaves.len() - 32;
            self.shockwaves.drain(0..drain);
        }
    }

    fn node_used_resources(&self, node_name: &str) -> Resources {
        let mut used = Resources::default();
        for pod in self.pods.values() {
            if pod.node.as_deref() == Some(node_name)
                && matches!(
                    pod.phase,
                    PodPhase::Running | PodPhase::Terminating | PodPhase::CrashLoopBackOff
                )
            {
                used.cpu_milli = used.cpu_milli.saturating_add(pod.requests.cpu_milli);
                used.mem_mib = used.mem_mib.saturating_add(pod.requests.mem_mib);
                used.gpus = used.gpus.saturating_add(pod.requests.gpus);
            }
        }
        used
    }

    fn score_node_for_pod(
        &self,
        node: &Node,
        req: Resources,
        tols: &[Toleration],
    ) -> Result<f64, &'static str> {
        if node.cordoned || node.memory_pressure {
            return Err("Node cordoned or memory pressure");
        }
        if node.taints.iter().any(|t| blocks_scheduling(t, tols)) {
            return Err("Untolerated node taint");
        }
        let free = self.node_free_resources(node);
        check_resource_fit(req, free)?;
        let cpu_score =
            (free.cpu_milli - req.cpu_milli) as f64 / node.allocatable.cpu_milli.max(1) as f64;
        let mem_score =
            (free.mem_mib - req.mem_mib) as f64 / node.allocatable.mem_mib.max(1) as f64;
        let gpu_score = if node.allocatable.gpus > 0 {
            (free.gpus - req.gpus) as f64 / node.allocatable.gpus as f64
        } else {
            1.0
        };
        Ok((cpu_score + mem_score + gpu_score) * 100.0)
    }

    fn node_free_resources(&self, node: &Node) -> Resources {
        let used = self.node_used_resources(&node.name);
        Resources {
            cpu_milli: node.allocatable.cpu_milli.saturating_sub(used.cpu_milli),
            mem_mib: node.allocatable.mem_mib.saturating_sub(used.mem_mib),
            gpus: node.allocatable.gpus.saturating_sub(used.gpus),
        }
    }

    fn schedule_one_pod(&mut self, pod_name: &str) {
        let placement = self.select_node(&self.pods[pod_name]);
        let pod = self.pods.get_mut(pod_name).expect("pod");
        match placement {
            Ok(chosen) => {
                pod.node = Some(chosen.clone());
                pod.phase = PodPhase::Running;
                pod.unschedulable_reason = None;
                self.etcd.put(
                    format!("/registry/pods/{pod_name}"),
                    format!("Bound:{chosen}"),
                );
            }
            Err(reason) => pod.unschedulable_reason = Some(reason.to_string()),
        }
    }

    /// Highest-scoring node for a pod, or the last reason a node refused it.
    fn select_node(&self, pod: &Pod) -> Result<String, &'static str> {
        let mut best_node: Option<(f64, String)> = None;
        let mut fail_reason = "No nodes available";
        for node in self.nodes.values() {
            match self.score_node_for_pod(node, pod.requests, &pod.tolerations) {
                Ok(score) if best_node.as_ref().is_none_or(|(best_s, _)| score > *best_s) => {
                    best_node = Some((score, node.name.clone()));
                }
                Ok(_) => {}
                Err(reason) => fail_reason = reason,
            }
        }
        best_node.map(|(_, name)| name).ok_or(fail_reason)
    }

    fn run_scheduler(&mut self) {
        let pending_names: Vec<String> = self
            .pods
            .iter()
            .filter_map(|(name, p)| (p.phase == PodPhase::Pending).then_some(name.clone()))
            .collect();
        for pod_name in pending_names {
            self.schedule_one_pod(&pod_name);
        }
    }

    fn spawn_deployment_pod(&mut self, dep: &Deployment) {
        let pname = format!("{}-r{}-{}", dep.name, dep.image_rev, self.next_pod_seq);
        self.next_pod_seq += 1;
        let pod = Pod {
            name: pname.clone(),
            owner_deployment: Some(dep.name.clone()),
            image_rev: dep.image_rev,
            labels: dep.labels.clone(),
            tolerations: dep.tolerations.clone(),
            requests: dep.requests,
            limits: dep.limits,
            actual_cpu_milli: dep.requests.cpu_milli / 2,
            actual_mem_mib: dep.requests.mem_mib / 2,
            node: None,
            phase: PodPhase::Pending,
            probes: ProbeState::default(),
            restarts: 0,
            backoff_remaining_s: 0.0,
            last_backoff_s: 0.0,
            drain_remaining_s: 0.0,
            unschedulable_reason: None,
        };
        self.etcd.put(format!("/registry/pods/{pname}"), "Pending");
        self.pods.insert(pname, pod);
    }

    fn classify_deployment_pods(&self, dep: &Deployment) -> (Vec<String>, u32, Vec<String>, u32) {
        let mut active_new = Vec::new();
        let mut ready_new = 0u32;
        let mut active_old = Vec::new();
        let mut ready_old = 0u32;
        for (name, p) in &self.pods {
            if p.owner_deployment.as_deref() != Some(dep.name.as_str())
                || matches!(p.phase, PodPhase::Evicted | PodPhase::Terminating)
            {
                continue;
            }
            let is_ready = p.phase == PodPhase::Running && p.probes.ready;
            if p.image_rev == dep.image_rev {
                active_new.push(name.clone());
                ready_new += u32::from(is_ready);
            } else {
                active_old.push(name.clone());
                ready_old += u32::from(is_ready);
            }
        }
        (active_new, ready_new, active_old, ready_old)
    }

    fn mark_pod_terminating(&mut self, name: &str) {
        let p = self.pods.get_mut(name).expect("pod");
        p.phase = PodPhase::Terminating;
        p.probes.ready = false;
        p.drain_remaining_s = 2.0;
    }

    fn reconcile_one_deployment(&mut self, dep: &Deployment) {
        let (active_new, ready_new, active_old, ready_old) = self.classify_deployment_pods(dep);
        let total_live = (active_new.len() + active_old.len()) as u32;
        let max_total = dep.replicas + dep.max_surge;
        let min_ready = dep.replicas.saturating_sub(dep.max_unavailable);

        if (active_new.len() as u32) < dep.replicas && total_live < max_total {
            let to_add = (dep.replicas - active_new.len() as u32).min(max_total - total_live);
            for _ in 0..to_add {
                self.spawn_deployment_pod(dep);
            }
        }

        let mut cur_ready_total = ready_new + ready_old;
        for old_name in active_old {
            let old_ready = u32::from(self.pods[&old_name].probes.ready);
            let after_ready = cur_ready_total.saturating_sub(old_ready);
            if after_ready >= min_ready {
                self.mark_pod_terminating(&old_name);
                cur_ready_total = after_ready;
            }
        }

        if (active_new.len() as u32) > dep.replicas {
            let excess = active_new.len() - dep.replicas as usize;
            for name in active_new.into_iter().rev().take(excess) {
                self.mark_pod_terminating(&name);
            }
        }
    }

    fn reconcile_deployments(&mut self) {
        let dep_names: Vec<String> = self.deployments.keys().cloned().collect();
        for dep_name in dep_names {
            let dep = self.deployments[&dep_name].clone();
            self.reconcile_one_deployment(&dep);
        }
    }

    fn deployment_avg_cpu_pct(&self, target_dep: &str) -> Option<f64> {
        let mut sum_pct = 0.0;
        let mut count = 0u32;
        for pod in self.pods.values() {
            if pod.owner_deployment.as_deref() == Some(target_dep)
                && pod.phase == PodPhase::Running
                && pod.probes.ready
            {
                sum_pct +=
                    (pod.actual_cpu_milli as f64 / pod.requests.cpu_milli.max(1) as f64) * 100.0;
                count += 1;
            }
        }
        (count > 0).then(|| sum_pct / f64::from(count))
    }

    fn reconcile_one_hpa(&mut self, hname: &str) {
        let hpa = self.hpas[hname].clone();
        let Some(dep) = self.deployments.get(&hpa.target_deployment) else {
            return;
        };
        let current_replicas = dep.replicas;
        let Some(avg_pct) = self.deployment_avg_cpu_pct(&hpa.target_deployment) else {
            return;
        };
        let desired = ((f64::from(current_replicas) * avg_pct)
            / f64::from(hpa.target_cpu_pct.max(1)))
        .ceil() as u32;
        let clamped = desired.clamp(hpa.min_replicas, hpa.max_replicas);

        if clamped > current_replicas {
            self.deployments
                .get_mut(&hpa.target_deployment)
                .expect("dep")
                .replicas = clamped;
            self.hpas.get_mut(hname).expect("hpa").last_scale_up_s = self.sim_time_s;
            self.etcd.put(
                format!("/registry/deployments/{}", hpa.target_deployment),
                format!("hpa-scale-up={clamped}"),
            );
        } else if clamped < current_replicas
            && (self.sim_time_s - hpa.last_scale_up_s) >= hpa.stabilization_window_s
            && (self.sim_time_s - hpa.last_scale_down_s) >= hpa.stabilization_window_s
        {
            self.deployments
                .get_mut(&hpa.target_deployment)
                .expect("dep")
                .replicas = clamped;
            self.hpas.get_mut(hname).expect("hpa").last_scale_down_s = self.sim_time_s;
            self.etcd.put(
                format!("/registry/deployments/{}", hpa.target_deployment),
                format!("hpa-scale-down={clamped}"),
            );
        }
    }

    fn reconcile_hpas(&mut self) {
        let hpa_names: Vec<String> = self.hpas.keys().cloned().collect();
        for hname in hpa_names {
            self.reconcile_one_hpa(&hname);
        }
    }

    fn update_pods_and_traffic(&mut self, dt_s: f64) {
        let rps_per_pod = self.share_traffic(dt_s);
        let mut to_remove = Vec::new();
        let mut oom_events = Vec::new();
        let cpu_per_rps = self.cpu_per_rps_milli;
        let mem_per_rps = self.mem_per_rps_mib;

        for (name, pod) in &mut self.pods {
            let (removed, oom) = step_single_pod(pod, dt_s, rps_per_pod, cpu_per_rps, mem_per_rps);
            if removed {
                to_remove.push(name.clone());
            }
            if let Some((backoff, used, lim)) = oom {
                oom_events.push((name.clone(), backoff, used, lim));
            }
        }

        for (pname, backoff, used, lim) in oom_events {
            self.record_oom_kill(&pname, backoff, used, lim);
        }

        for name in to_remove {
            self.pods.remove(&name);
            self.etcd.delete(&format!("/registry/pods/{name}"));
        }
    }

    /// Count this tick's requests as served or dropped; returns RPS per ready pod.
    fn share_traffic(&mut self, dt_s: f64) -> f64 {
        let ready_count = self
            .pods
            .values()
            .filter(|p| p.phase == PodPhase::Running && p.probes.ready)
            .count();
        let requests_this_tick = (self.traffic_rps * dt_s).round() as u64;
        if ready_count == 0 {
            self.dropped_requests += requests_this_tick;
            return 0.0;
        }
        self.served_requests += requests_this_tick;
        self.traffic_rps / ready_count as f64
    }

    fn record_oom_kill(&mut self, pname: &str, backoff: f64, used: u32, lim: u32) {
        self.etcd.put(
            format!("/registry/pods/{pname}"),
            format!("OOMKill:backoff={backoff}s"),
        );
        self.record_shockwave(
            "OOMKill",
            pname,
            format!("{used}MiB > {lim}MiB -> CrashLoopBackOff {backoff}s"),
        );
    }

    fn check_node_pressure(&mut self) {
        let node_names: Vec<String> = self.nodes.keys().cloned().collect();
        for nname in node_names {
            let alloc_mem = self.nodes[&nname].allocatable.mem_mib.max(1);
            let actual_mem: u32 = self
                .pods
                .values()
                .filter(|p| {
                    p.node.as_deref() == Some(nname.as_str()) && p.phase == PodPhase::Running
                })
                .map(|p| p.actual_mem_mib)
                .sum();
            let pressure = (actual_mem as f64 / alloc_mem as f64) > 0.90;
            self.nodes.get_mut(&nname).expect("node").memory_pressure = pressure;
            if pressure {
                // Evict highest-memory pod on this node (respecting PDB)
                let victim = self
                    .pods
                    .values()
                    .filter(|p| {
                        p.node.as_deref() == Some(nname.as_str()) && p.phase == PodPhase::Running
                    })
                    .max_by_key(|p| p.actual_mem_mib)
                    .map(|p| p.name.clone())
                    .expect("running pod caused pressure");
                let _ = self.try_evict_pod(&victim);
            }
        }
    }

    #[must_use]
    pub fn snapshot(&self) -> ClusterSnapshot {
        let nodes = self
            .nodes
            .values()
            .map(|n| {
                let used = self.node_used_resources(&n.name);
                NodeRackTelemetry {
                    name: n.name.clone(),
                    cpu_ratio: used.cpu_milli as f64 / n.allocatable.cpu_milli.max(1) as f64,
                    mem_ratio: used.mem_mib as f64 / n.allocatable.mem_mib.max(1) as f64,
                    gpu_ratio: if n.allocatable.gpus > 0 {
                        used.gpus as f64 / n.allocatable.gpus as f64
                    } else {
                        0.0
                    },
                    memory_pressure: n.memory_pressure,
                }
            })
            .collect();

        let ready_count = self
            .pods
            .values()
            .filter(|p| p.phase == PodPhase::Running && p.probes.ready)
            .count();
        let rps_each = if ready_count == 0 {
            0.0
        } else {
            self.traffic_rps / ready_count as f64
        };

        let mut pods = Vec::with_capacity(self.pods.len());
        let mut traffic_flows = Vec::new();
        for p in self.pods.values() {
            pods.push(PodBrickTelemetry {
                name: p.name.clone(),
                node: p.node.clone(),
                phase: p.phase,
                ready: p.probes.ready,
                image_rev: p.image_rev,
                cpu_milli: p.actual_cpu_milli,
                mem_mib: p.actual_mem_mib,
                restarts: p.restarts,
            });
            if p.phase == PodPhase::Running && p.probes.ready {
                traffic_flows.push(TrafficFlow {
                    target_pod: p.name.clone(),
                    rps: rps_each,
                });
            }
        }

        ClusterSnapshot {
            sim_time_s: self.sim_time_s,
            etcd_revision: self.etcd.revision,
            heartbeat_phase_rad: (self.sim_time_s * std::f64::consts::TAU * 0.5)
                % std::f64::consts::TAU,
            nodes,
            pods,
            traffic_flows,
            served_requests: self.served_requests,
            dropped_requests: self.dropped_requests,
            recent_shockwaves: self.shockwaves.clone(),
        }
    }
}

impl SimProduct for K8sCluster {
    fn meta(&self) -> ProductMeta {
        ProductMeta {
            page_id: "k8s-living-rack",
            title: "The Living Rack & Control Loop — Deterministic Kubernetes Simulator",
            domain: "k8s",
            default_preset: "surge-hpa",
        }
    }

    fn controls(&self) -> Vec<ControlSpec> {
        vec![
            ControlSpec {
                key: "traffic_rps",
                label: "Ingress Traffic",
                min: 0.0,
                max: 2000.0,
                step: 10.0,
                default: 120.0,
                unit: "rps",
            },
            ControlSpec {
                key: "mem_per_rps_mib",
                label: "Mem per RPS",
                min: 0.5,
                max: 50.0,
                step: 0.5,
                default: 3.0,
                unit: "MiB/rps",
            },
        ]
    }

    fn export_state(&self) -> SimStateV1 {
        let mut s = SimStateV1::new("k8s-living-rack", "surge-hpa", self.seed);
        s.params.insert("traffic_rps".into(), self.traffic_rps);
        s.params
            .insert("mem_per_rps_mib".into(), self.mem_per_rps_mib);
        s.camera = Some(self.camera.clone());
        s
    }

    fn import_state(&mut self, state: &SimStateV1) -> Result<(), ContractError> {
        let mut clamped = state.clone();
        clamped.clamp_params(&self.controls());
        self.seed = clamped.seed;
        if let Some(&v) = clamped.params.get("traffic_rps") {
            self.traffic_rps = v;
        }
        if let Some(&v) = clamped.params.get("mem_per_rps_mib") {
            self.mem_per_rps_mib = v;
        }
        if let Some(cam) = clamped.camera {
            self.camera = cam;
        }
        Ok(())
    }

    fn state_hash(&self) -> [u8; 32] {
        let mut buf = Vec::with_capacity(512);
        buf.extend_from_slice(&self.seed.to_le_bytes());
        buf.extend_from_slice(&self.etcd.revision.to_le_bytes());
        buf.extend_from_slice(&self.served_requests.to_le_bytes());
        buf.extend_from_slice(&self.dropped_requests.to_le_bytes());
        for (k, (rev, v)) in &self.etcd.kv {
            buf.extend_from_slice(k.as_bytes());
            buf.extend_from_slice(&rev.to_le_bytes());
            buf.extend_from_slice(v.as_bytes());
        }
        for (name, p) in &self.pods {
            buf.extend_from_slice(name.as_bytes());
            buf.extend_from_slice(
                format!("{:?}:{}:{}", p.phase, p.probes.ready, p.restarts).as_bytes(),
            );
        }
        sha256(&buf)
    }

    fn step_tick(&mut self, dt_s: f64) {
        if !dt_s.is_finite() || dt_s <= 0.0 {
            return;
        }
        self.sim_time_s += dt_s;
        self.reconcile_hpas();
        self.reconcile_deployments();
        self.run_scheduler();
        self.update_pods_and_traffic(dt_s);
        self.check_node_pressure();
    }

    fn checks(&self) -> Vec<CheckResult> {
        let ready = self
            .pods
            .values()
            .filter(|p| p.phase == PodPhase::Running && p.probes.ready)
            .count();
        let total_restarts: u32 = self.pods.values().map(|p| p.restarts).sum();
        let oom_events = self
            .shockwaves
            .iter()
            .filter(|ev| ev.kind == "OOMKill")
            .count();
        vec![
            CheckResult {
                id: "etcd-monotonic".into(),
                passed: self.etcd.revision > 0,
                detail: format!("rev={}", self.etcd.revision),
            },
            CheckResult {
                id: "ready-pods".into(),
                passed: ready > 0,
                detail: format!("ready={ready}"),
            },
            CheckResult {
                id: "zero-oom-restarts".into(),
                passed: total_restarts == 0,
                detail: format!("restarts={total_restarts}"),
            },
            CheckResult {
                id: "no-oom-shockwaves".into(),
                passed: oom_events == 0,
                detail: format!("oom_events={oom_events}"),
            },
        ]
    }
}

impl ManifestCap for K8sCluster {
    fn apply_manifest(&mut self, manifest: &str) -> Result<ManifestDiff, String> {
        let mut applied = Vec::new();
        let mut rejected = Vec::new();
        for raw_line in manifest.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 4 && parts[0] == "deployment" {
                let name = parts[1].to_string();
                let replicas = parts[2]
                    .parse::<u32>()
                    .map_err(|_| format!("invalid replicas: {}", parts[2]))?;
                let image_rev = parts[3]
                    .parse::<u32>()
                    .map_err(|_| format!("invalid image_rev: {}", parts[3]))?;
                if let Some(existing) = self.deployments.get(&name).cloned() {
                    let mut updated = existing;
                    updated.replicas = replicas;
                    updated.image_rev = image_rev;
                    self.upsert_deployment(updated);
                } else {
                    self.upsert_deployment(Deployment {
                        name: name.clone(),
                        replicas,
                        image_rev,
                        max_surge: 1,
                        max_unavailable: 0,
                        requests: Resources {
                            cpu_milli: 500,
                            mem_mib: 512,
                            gpus: 0,
                        },
                        limits: Resources {
                            cpu_milli: 1000,
                            mem_mib: 1024,
                            gpus: 0,
                        },
                        labels: BTreeMap::from([("app".to_string(), name.clone())]),
                        tolerations: Vec::new(),
                    });
                }
                applied.push(format!(
                    "deployment/{name} replicas={replicas} rev={image_rev}"
                ));
            } else {
                rejected.push(line.to_string());
            }
        }
        if applied.is_empty() && !rejected.is_empty() {
            return Err(format!("no valid manifest directives: {}", rejected[0]));
        }
        Ok(ManifestDiff { applied, rejected })
    }

    fn export_manifest(&self) -> String {
        let mut out = String::new();
        for dep in self.deployments.values() {
            out.push_str(&format!(
                "deployment {} {} {}\n",
                dep.name, dep.replicas, dep.image_rev
            ));
        }
        out
    }
}

impl Camera3dCap for K8sCluster {
    fn camera(&self) -> CameraState {
        self.camera.clone()
    }

    fn set_camera(&mut self, cam: CameraState) {
        self.camera = cam;
    }

    fn orbit(&mut self, dyaw: f64, dpitch: f64) {
        let dx = self.camera.pos[0] - self.camera.target[0];
        let dy = self.camera.pos[1] - self.camera.target[1];
        let dz = self.camera.pos[2] - self.camera.target[2];
        let r = (dx * dx + dy * dy + dz * dz).sqrt().max(1.0);
        let yaw = dz.atan2(dx) + dyaw;
        let pitch = (dy / r).asin().clamp(-1.4, 1.4) + dpitch;
        let pitch = pitch.clamp(-1.4, 1.4);
        self.camera.pos[0] = self.camera.target[0] + r * pitch.cos() * yaw.cos();
        self.camera.pos[1] = self.camera.target[1] + r * pitch.sin();
        self.camera.pos[2] = self.camera.target[2] + r * pitch.cos() * yaw.sin();
    }

    fn pan(&mut self, dx: f64, dy: f64) {
        self.camera.pos[0] += dx;
        self.camera.target[0] += dx;
        self.camera.pos[1] += dy;
        self.camera.target[1] += dy;
    }

    fn dolly(&mut self, delta: f64) {
        let scale = (1.0 + delta).clamp(0.25, 4.0);
        for i in 0..3 {
            self.camera.pos[i] =
                self.camera.target[i] + (self.camera.pos[i] - self.camera.target[i]) * scale;
        }
    }

    fn reset_camera(&mut self) {
        self.camera = Self::default_camera();
    }
}

/// Does this taint keep a pod with these tolerations off the node?
fn blocks_scheduling(taint: &Taint, tols: &[Toleration]) -> bool {
    matches!(
        taint.effect,
        TaintEffect::NoSchedule | TaintEffect::NoExecute
    ) && !tols
        .iter()
        .any(|tol| tol.key == taint.key && tol.value == taint.value)
}

fn check_resource_fit(req: Resources, free: Resources) -> Result<(), &'static str> {
    if req.gpus > free.gpus {
        return Err("Insufficient nvidia.com/gpu");
    }
    if req.cpu_milli > free.cpu_milli {
        return Err("Insufficient cpu");
    }
    if req.mem_mib > free.mem_mib {
        return Err("Insufficient memory");
    }
    Ok(())
}

fn step_single_pod(
    pod: &mut Pod,
    dt_s: f64,
    rps_per_pod: f64,
    cpu_per_rps: f64,
    mem_per_rps: f64,
) -> (bool, Option<(f64, u32, u32)>) {
    match pod.phase {
        PodPhase::Running => {
            tick_startup_probe(pod);
            if pod.probes.ready {
                pod.actual_cpu_milli = (pod.requests.cpu_milli / 4)
                    .saturating_add((rps_per_pod * cpu_per_rps).round() as u32);
                pod.actual_mem_mib = (pod.requests.mem_mib / 2)
                    .saturating_add((rps_per_pod * mem_per_rps).round() as u32);
            }
            (false, oom_kill_if_over_limit(pod))
        }
        PodPhase::CrashLoopBackOff => {
            step_crash_loop(pod, dt_s);
            (false, None)
        }
        PodPhase::Terminating => {
            pod.drain_remaining_s = (pod.drain_remaining_s - dt_s).max(0.0);
            (pod.drain_remaining_s <= 0.0, None)
        }
        _ => (false, None),
    }
}

fn tick_startup_probe(pod: &mut Pod) {
    if pod.probes.startup_ticks_left > 0 {
        pod.probes.startup_ticks_left -= 1;
        if pod.probes.startup_ticks_left == 0 {
            pod.probes.ready = true;
        }
    }
}

/// Put a running pod over its memory limit into CrashLoopBackOff.
/// Returns `(backoff_s, used_mib, limit_mib)` when it was killed.
fn oom_kill_if_over_limit(pod: &mut Pod) -> Option<(f64, u32, u32)> {
    if pod.limits.mem_mib == 0 || pod.actual_mem_mib <= pod.limits.mem_mib {
        return None;
    }
    let backoff = (10.0 * 2.0_f64.powi(pod.restarts.min(4) as i32)).min(300.0);
    pod.restarts += 1;
    pod.phase = PodPhase::CrashLoopBackOff;
    pod.probes.ready = false;
    pod.backoff_remaining_s = backoff;
    pod.last_backoff_s = backoff;
    Some((backoff, pod.actual_mem_mib, pod.limits.mem_mib))
}

fn step_crash_loop(pod: &mut Pod, dt_s: f64) {
    pod.backoff_remaining_s = (pod.backoff_remaining_s - dt_s).max(0.0);
    if pod.backoff_remaining_s <= 0.0 {
        pod.phase = PodPhase::Running;
        pod.probes.startup_ticks_left = 1;
        pod.actual_mem_mib = pod.requests.mem_mib / 2;
    }
}

#[cfg(test)]
mod oom_backoff_tests {
    use super::*;

    fn oom_pod(restarts: u32) -> Pod {
        Pod {
            name: "api-oom".into(),
            owner_deployment: None,
            image_rev: 1,
            labels: BTreeMap::new(),
            tolerations: Vec::new(),
            requests: Resources {
                cpu_milli: 100,
                mem_mib: 512,
                gpus: 0,
            },
            limits: Resources {
                cpu_milli: 100,
                mem_mib: 1024,
                gpus: 0,
            },
            actual_cpu_milli: 100,
            actual_mem_mib: 2048,
            node: None,
            phase: PodPhase::Running,
            probes: ProbeState::default(),
            restarts,
            backoff_remaining_s: 0.0,
            last_backoff_s: 0.0,
            drain_remaining_s: 0.0,
            unschedulable_reason: None,
        }
    }

    #[test]
    fn oom_backoff_doubles_per_restart_and_holds_after_four() {
        // Expected backoff is 10 * 2^min(restarts, 4) seconds.
        let cases: [(u32, f64); 6] = [
            (0, 10.0),
            (1, 20.0),
            (2, 40.0),
            (3, 80.0),
            (4, 160.0),
            (5, 160.0),
        ];
        for (restarts, expected) in cases {
            let mut pod = oom_pod(restarts);
            pod.probes.ready = true;
            let killed = oom_kill_if_over_limit(&mut pod);
            let (backoff, used, limit) = killed.expect("over-limit pod must be killed");
            assert!((backoff - expected).abs() < 1e-6, "restarts {restarts}");
            assert_eq!((used, limit), (2048, 1024));
            assert!((pod.last_backoff_s - expected).abs() < 1e-6);
            assert!((pod.backoff_remaining_s - expected).abs() < 1e-6);
            assert!(!pod.probes.ready);
            assert_eq!(pod.restarts, restarts + 1);
            assert_eq!(pod.phase, PodPhase::CrashLoopBackOff);
        }
    }

    #[test]
    fn oom_no_kill_when_memory_equals_limit() {
        // The guard is `actual <= limit`, so exactly at the limit nothing changes.
        let mut pod = oom_pod(0);
        pod.actual_mem_mib = 1024;
        pod.probes.ready = true;
        assert_eq!(oom_kill_if_over_limit(&mut pod), None);
        assert_eq!(pod.phase, PodPhase::Running);
        assert_eq!(pod.restarts, 0);
        assert!(pod.probes.ready);
        assert!(pod.backoff_remaining_s.abs() < 1e-6);
    }

    #[test]
    fn oom_no_kill_when_limit_is_zero() {
        // A zero memory limit disables the OOM check, however much memory is used.
        let mut pod = oom_pod(0);
        pod.limits.mem_mib = 0;
        assert_eq!(oom_kill_if_over_limit(&mut pod), None);
        assert_eq!(pod.phase, PodPhase::Running);
        assert_eq!(pod.restarts, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dolly_x(delta: f64) -> f64 {
        let mut c = K8sCluster::new_default(90);
        let mut cam = c.camera();
        cam.pos = [3.0, 0.0, 0.0];
        cam.target = [0.0, 0.0, 0.0];
        c.set_camera(cam);
        c.dolly(delta);
        c.camera().pos[0]
    }

    #[test]
    fn dolly_scale_clamps_to_quarter_and_four() {
        assert_eq!(dolly_x(-0.5), 1.5);
        assert_eq!(dolly_x(-5.0), 0.75);
        assert_eq!(dolly_x(10.0), 12.0);
    }

    #[test]
    fn check_resource_fit_reports_gpu_before_cpu() {
        let req = Resources {
            cpu_milli: 1000,
            mem_mib: 1024,
            gpus: 1,
        };
        assert_eq!(
            check_resource_fit(req, Resources::default()),
            Err("Insufficient nvidia.com/gpu")
        );
    }
}

#[cfg(test)]
mod pressure_and_pdb_boundary_pins {
    use super::*;

    fn pressure_at(used_mib: u32) -> bool {
        let mut cluster = K8sCluster::new_default(42);
        let mut pod = cluster.pods["api-r1-1"].clone();
        pod.node = Some("rack-a".to_string());
        pod.actual_mem_mib = used_mib;
        cluster.pods.clear();
        cluster.submit_standalone_pod(pod);
        let node = cluster.nodes.get_mut("rack-a").expect("rack-a");
        node.allocatable.mem_mib = 1000;
        cluster.check_node_pressure();
        cluster.nodes["rack-a"].memory_pressure
    }

    #[test]
    fn memory_pressure_strictly_above_90_percent() {
        assert!(!pressure_at(899));
        assert!(!pressure_at(900));
        assert!(pressure_at(901));
    }

    #[test]
    fn eviction_blocked_when_ready_equals_min_available() {
        let mut cluster = K8sCluster::new_default(42);
        let api = ["api-r1-1", "api-r1-2", "api-r1-3"];
        cluster.upsert_pdb(PodDisruptionBudget {
            name: "api-pdb".to_string(),
            label_key: "app".to_string(),
            label_val: "api".to_string(),
            min_available: 2,
            blocked_evictions: 0,
        });
        assert!(cluster.try_evict_pod(api[0]).is_ok());
        assert!(cluster.try_evict_pod(api[1]).is_err());
        assert_eq!(cluster.pdbs["api-pdb"].blocked_evictions, 1);
        assert_eq!(cluster.pods[api[1]].phase, PodPhase::Running);
    }
}

#[cfg(test)]
mod resource_fit_bounds {
    use super::*;

    fn bundle(cpu_milli: u32, mem_mib: u32, gpus: u32) -> Resources {
        Resources {
            cpu_milli,
            mem_mib,
            gpus,
        }
    }

    /// Free capacity for every case: 2000 milli-cpu, 4096 MiB, 2 gpus.
    fn free() -> Resources {
        bundle(2000, 4096, 2)
    }

    #[test]
    fn gpu_exactly_free_fits_when_cpu_and_mem_lower() {
        assert_eq!(check_resource_fit(bundle(1000, 2048, 2), free()), Ok(()));
    }

    #[test]
    fn cpu_exactly_free_fits_when_gpu_and_mem_lower() {
        assert_eq!(check_resource_fit(bundle(2000, 2048, 1), free()), Ok(()));
    }

    #[test]
    fn mem_exactly_free_fits_when_cpu_and_gpu_lower() {
        assert_eq!(check_resource_fit(bundle(1000, 4096, 1), free()), Ok(()));
    }

    #[test]
    fn cpu_one_milli_over_free_is_insufficient_cpu() {
        let over = check_resource_fit(bundle(2001, 2048, 1), free());
        assert_eq!(over, Err("Insufficient cpu"));
        assert_eq!(check_resource_fit(bundle(1999, 2048, 1), free()), Ok(()));
    }

    #[test]
    fn mem_one_mib_over_free_is_insufficient_memory() {
        let over = check_resource_fit(bundle(1000, 4097, 1), free());
        assert_eq!(over, Err("Insufficient memory"));
        assert_eq!(check_resource_fit(bundle(1000, 4095, 1), free()), Ok(()));
    }
}

#[cfg(test)]
mod hpa_window_edge {
    use super::*;

    fn idle_api_cluster(last_scale_down_s: f64) -> K8sCluster {
        let mut cluster = K8sCluster::new_default(42);
        cluster.deployments.get_mut("api").unwrap().replicas = 3;
        for pod in cluster.pods.values_mut() {
            pod.phase = PodPhase::Running;
            pod.probes.ready = true;
            pod.actual_cpu_milli = 0;
        }
        cluster.upsert_hpa(Hpa {
            name: "api-hpa".to_string(),
            target_deployment: "api".to_string(),
            min_replicas: 1,
            max_replicas: 10,
            target_cpu_pct: 60,
            stabilization_window_s: 30.0,
            last_scale_up_s: 0.0,
            last_scale_down_s,
        });
        cluster
    }

    #[test]
    fn scale_down_held_half_second_before_window() {
        let mut cluster = idle_api_cluster(0.0);
        cluster.sim_time_s = 29.5;
        cluster.reconcile_one_hpa("api-hpa");
        assert_eq!(cluster.deployments["api"].replicas, 3);
    }

    #[test]
    fn scale_down_allowed_exactly_at_window() {
        let mut cluster = idle_api_cluster(0.0);
        cluster.sim_time_s = 30.0;
        cluster.reconcile_one_hpa("api-hpa");
        assert_eq!(cluster.deployments["api"].replicas, 1);
    }

    #[test]
    fn scale_down_held_by_recent_last_scale_down() {
        let mut cluster = idle_api_cluster(10.0);
        cluster.sim_time_s = 30.0;
        cluster.reconcile_one_hpa("api-hpa");
        assert_eq!(cluster.deployments["api"].replicas, 3);
    }
}
