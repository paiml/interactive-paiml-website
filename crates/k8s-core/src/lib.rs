//! `k8s-core`: "The Living Rack & Control Loop" — pure-Rust deterministic Kubernetes control plane.

#![forbid(unsafe_code)]

pub mod cluster;
pub mod etcd;

pub use cluster::{
    ClusterSnapshot, Deployment, Hpa, K8sCluster, NetworkPolicy, Node, NodeRackTelemetry, Pod,
    PodBrickTelemetry, PodDisruptionBudget, PodPhase, ProbeState, Resources, ShockwaveEvent, Taint,
    TaintEffect, Toleration, TrafficFlow,
};
pub use etcd::{EtcdStore, WatchEvent, WatchKind};

/// Build the Track E Coursera Lab Pack for `k8s-living-rack` (OOMKill cascade starter
/// state -> healthy zero-restart cluster solution state).
#[must_use]
pub fn flagship_lab_pack() -> sim_contract_core::LabPackV1 {
    use sim_contract_core::{LabPackV1, LabTask, SeededQuizItem, SimProduct, SimStateV1};

    let mut starter = SimStateV1::new("k8s-living-rack", "oom-cascade", 4202);
    starter.params.insert("traffic_rps".into(), 1500.0);
    starter.params.insert("mem_per_rps_mib".into(), 10.0);

    let mut solution = SimStateV1::new("k8s-living-rack", "healthy-steady", 4202);
    solution.params.insert("traffic_rps".into(), 180.0);
    solution.params.insert("mem_per_rps_mib".into(), 2.5);

    let mut probe = K8sCluster::new_default(4202);
    probe
        .import_state(&solution)
        .expect("k8s solution state valid");
    probe.step_tick(1.0);
    let snap = probe.snapshot();
    let ready_pods = snap
        .pods
        .iter()
        .filter(|p| p.phase == PodPhase::Running && p.ready)
        .count() as f64;
    let avg_mem_mib = snap.pods.iter().map(|p| f64::from(p.mem_mib)).sum::<f64>()
        / (snap.pods.len().max(1) as f64);

    LabPackV1 {
        id: "lab-k8s-oomkill-recovery".into(),
        page_id: "k8s-living-rack".into(),
        route_slug: "k8s-living-rack".into(),
        title: "Diagnose and Eliminate a Kubernetes cgroup OOMKill Cascade".into(),
        learning_objective: "Bring a CrashLoopBackOff API deployment back to full readiness with zero OOMKill shockwaves.".into(),
        starter_state: starter,
        solution_state: solution,
        tasks: vec![
            LabTask {
                id: "restore-ready-pods".into(),
                prompt: "Eliminate pod crashes so at least one API replica stays Running and Ready.".into(),
                hint: "Lower traffic_rps or mem_per_rps_mib so per-pod memory stays below the 1024 MiB limit.".into(),
                check_id: "ready-pods".into(),
            },
            LabTask {
                id: "eliminate-oom-restarts".into(),
                prompt: "Stabilize per-pod memory demand so container restart count remains 0.".into(),
                hint: "Keep (traffic_rps / 3) * mem_per_rps_mib <= 1024 MiB.".into(),
                check_id: "zero-oom-restarts".into(),
            },
            LabTask {
                id: "clear-oom-shockwaves".into(),
                prompt: "Prevent any cgroup OOMKill shockwave events from firing during steady traffic.".into(),
                hint: "With traffic_rps=180 and mem_per_rps_mib=2.5, each pod uses 150 MiB.".into(),
                check_id: "no-oom-shockwaves".into(),
            },
        ],
        quiz_bank: vec![
            SeededQuizItem {
                id: "k8s-q1-ready-count".into(),
                seed: 4202,
                question: "After stabilizing the cluster under seed 4202 (traffic_rps=180, mem_per_rps_mib=2.5), how many pods are Ready?".into(),
                expected_value: ready_pods,
                tolerance: 0.0,
                unit: "pods".into(),
                explanation: "All 3 API replicas remain scheduled and pass readiness probes.".into(),
            },
            SeededQuizItem {
                id: "k8s-q2-avg-mem-mib".into(),
                seed: 4212,
                question: "Under seed 4212, what is the steady-state average memory consumption per API pod in MiB?".into(),
                expected_value: avg_mem_mib,
                tolerance: 1.0,
                unit: "MiB".into(),
                explanation: "180 RPS split evenly across 3 pods at 2.5 MiB/RPS yields 150 MiB per pod.".into(),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_contract_core::{Camera3dCap, ManifestCap, SimProduct};
    use std::collections::BTreeMap;

    #[test]
    fn falsifier_1_oomkill_cascade_and_exponential_crashloop_backoff() {
        let mut c = K8sCluster::new_default(10);
        // Push memory well past 1024 MiB limit
        c.traffic_rps = 900.0;
        c.mem_per_rps_mib = 6.0;
        c.step_tick(1.0);

        let first_backoffs: Vec<f64> = c
            .pods
            .values()
            .filter(|p| p.phase == PodPhase::CrashLoopBackOff)
            .map(|p| p.last_backoff_s)
            .collect();
        assert!(
            !first_backoffs.is_empty(),
            "expected OOMKill CrashLoopBackOff"
        );
        assert!(first_backoffs.iter().all(|&b| (b - 10.0).abs() < 1e-6));

        // Advance past 10s backoff + startup -> second OOMKill hits 20s!
        for _ in 0..13 {
            c.step_tick(1.0);
        }
        assert!(
            c.pods
                .values()
                .any(|p| (p.last_backoff_s - 20.0).abs() < 1e-6),
            "second OOMKill must double backoff to 20s"
        );

        // Advance past 20s backoff + startup -> third OOMKill hits 40s!
        for _ in 0..23 {
            c.step_tick(1.0);
        }
        assert!(
            c.pods
                .values()
                .any(|p| (p.last_backoff_s - 40.0).abs() < 1e-6),
            "third OOMKill must double backoff to 40s"
        );
    }

    #[test]
    fn falsifier_2_hpa_3x_surge_recovery_and_stabilization_window() {
        let mut c = K8sCluster::new_default(20);
        c.mem_per_rps_mib = 1.0; // avoid OOM so HPA handles CPU surge
        c.upsert_hpa(Hpa {
            name: "api-hpa".into(),
            target_deployment: "api".into(),
            min_replicas: 2,
            max_replicas: 10,
            target_cpu_pct: 60,
            stabilization_window_s: 30.0,
            last_scale_up_s: -100.0,
            last_scale_down_s: -100.0,
        });
        // 3x traffic surge (120 -> 360 rps)
        c.traffic_rps = 360.0;
        for _ in 0..5 {
            c.step_tick(1.0);
        }
        let peak_replicas = c.deployments["api"].replicas;
        assert!(
            peak_replicas > 3,
            "HPA must scale up past 3 replicas under 3x surge, got {peak_replicas}"
        );

        // Drop traffic sharply: stabilization window prevents immediate scale-down thrash
        c.traffic_rps = 30.0;
        c.step_tick(5.0);
        assert_eq!(
            c.deployments["api"].replicas, peak_replicas,
            "stabilization window must prevent immediate scale-down"
        );

        // After 30s stabilization window elapses, HPA scales down cleanly
        for _ in 0..7 {
            c.step_tick(5.0);
        }
        assert!(c.deployments["api"].replicas < peak_replicas);
    }

    #[test]
    fn falsifier_3_pdb_eviction_deadlock_detection() {
        let mut c = K8sCluster::new_default(30);
        c.upsert_pdb(PodDisruptionBudget {
            name: "api-pdb".into(),
            label_key: "app".into(),
            label_val: "api".into(),
            min_available: 3,
            blocked_evictions: 0,
        });
        let pod_name = c.pods.keys().next().unwrap().clone();
        let res = c.try_evict_pod(&pod_name);
        assert!(
            res.is_err(),
            "PDB minAvailable=3 must block eviction when ready=3"
        );
        assert_eq!(c.pdbs["api-pdb"].blocked_evictions, 1);
        assert!(c.shockwaves.iter().any(|s| s.kind == "PdbDeadlock"));

        // Lowering minAvailable allows eviction
        c.pdbs.get_mut("api-pdb").unwrap().min_available = 2;
        assert!(c.try_evict_pod(&pod_name).is_ok());
    }

    #[test]
    fn falsifier_4_zero_drop_rolling_update_drainage() {
        let mut c = K8sCluster::new_default(40);
        c.dropped_requests = 0;
        // Bump image_rev 1 -> 2 with maxSurge=1, maxUnavailable=0
        let diff = c.apply_manifest("deployment api 3 2\n").expect("apply");
        assert_eq!(diff.applied.len(), 1);

        for _ in 0..18 {
            c.step_tick(1.0);
            let ready = c
                .pods
                .values()
                .filter(|p| p.phase == PodPhase::Running && p.probes.ready)
                .count();
            assert!(
                ready >= 3,
                "maxUnavailable=0 rolling update must maintain >= 3 ready pods, got {ready}"
            );
        }
        assert_eq!(
            c.dropped_requests, 0,
            "zero requests dropped during rolling update"
        );
        assert!(c.pods.values().all(|p| p.image_rev == 2));
    }

    #[test]
    fn falsifier_5_gpu_gang_scheduling_unschedulable_pending_pod() {
        let mut c = K8sCluster::new_default(50);
        // No node has 4 GPUs (max node has 2 GPUs) -> must stay Pending with nvidia.com/gpu reason
        c.submit_standalone_pod(Pod {
            name: "train-gang-4gpu".into(),
            owner_deployment: None,
            image_rev: 1,
            labels: BTreeMap::from([("app".into(), "trainer".into())]),
            tolerations: Vec::new(),
            requests: Resources {
                cpu_milli: 1000,
                mem_mib: 1024,
                gpus: 4,
            },
            limits: Resources {
                cpu_milli: 2000,
                mem_mib: 2048,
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
        c.step_tick(1.0);
        let p = &c.pods["train-gang-4gpu"];
        assert_eq!(p.phase, PodPhase::Pending);
        assert_eq!(
            p.unschedulable_reason.as_deref(),
            Some("Insufficient nvidia.com/gpu")
        );

        // A 2-GPU pod DOES schedule onto rack-c (which has 2 GPUs)
        c.submit_standalone_pod(Pod {
            name: "infer-2gpu".into(),
            owner_deployment: None,
            image_rev: 1,
            labels: BTreeMap::from([("app".into(), "infer".into())]),
            tolerations: Vec::new(),
            requests: Resources {
                cpu_milli: 500,
                mem_mib: 512,
                gpus: 2,
            },
            limits: Resources {
                cpu_milli: 1000,
                mem_mib: 1024,
                gpus: 2,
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
        c.step_tick(1.0);
        assert_eq!(c.pods["infer-2gpu"].phase, PodPhase::Running);
        assert_eq!(c.pods["infer-2gpu"].node.as_deref(), Some("rack-c"));
    }

    #[test]
    fn falsifier_6_determinism_network_policy_taints_and_facets() {
        let mut a = K8sCluster::default();
        let mut b = K8sCluster::new_default(42);
        for _ in 0..5 {
            a.step_tick(1.0);
            b.step_tick(1.0);
        }
        assert_eq!(a.state_hash(), b.state_hash());
        assert_eq!(a.meta().domain, "k8s");
        assert!(a.checks().iter().all(|ch| ch.passed));

        // NetworkPolicy allow/deny matrix
        let pods: Vec<String> = a.pods.keys().cloned().collect();
        assert!(a.can_communicate(&pods[0], &pods[1]));
        a.upsert_netpol(NetworkPolicy {
            name: "deny-api".into(),
            from_label: ("app".into(), "api".into()),
            to_label: ("app".into(), "api".into()),
            allow: false,
        });
        assert!(!a.can_communicate(&pods[0], &pods[1]));
        a.upsert_netpol(NetworkPolicy {
            name: "deny-api".into(),
            from_label: ("app".into(), "api".into()),
            to_label: ("app".into(), "api".into()),
            allow: true,
        });
        assert!(a.can_communicate(&pods[0], &pods[1]));
        assert!(!a.can_communicate("missing", &pods[0]));

        // Camera3dCap + SimProduct state roundtrip + ManifestCap
        a.orbit(0.2, 0.1);
        a.pan(1.0, -0.5);
        a.dolly(0.1);
        let cam = a.camera();
        a.set_camera(cam);
        a.reset_camera();
        let st = a.export_state();
        a.import_state(&st).expect("import");
        assert!(a.export_manifest().contains("deployment api"));
        let snap = a.snapshot();
        assert_eq!(snap.nodes.len(), 3);
        assert!(!snap.traffic_flows.is_empty());

        // Etcd watch & get/delete checks
        assert!(a.etcd.get("/registry/nodes/rack-a").is_some());
        assert!(!a.etcd.watch_since(0).is_empty());
    }

    #[test]
    fn complete_k8s_branch_coverage() {
        // Etcd watch queue overflow > 256
        let mut etcd = EtcdStore::default();
        for i in 0..270 {
            etcd.put(format!("/k/{i}"), format!("{i}"));
        }
        assert_eq!(etcd.watch_queue.len(), 256);
        assert!(etcd.delete("/k/missing").is_none());

        let mut c = K8sCluster::new_default(77);
        // Step with invalid dt ignored
        let t0 = c.sim_time_s;
        c.step_tick(0.0);
        c.step_tick(-1.0);
        c.step_tick(f64::NAN);
        assert_eq!(c.sim_time_s, t0);

        // Node with 0 GPUs, cordoned node, tainted node (submit a small pod first so cpu-only node is scored!)
        c.add_node(Node {
            name: "cpu-only".into(),
            labels: BTreeMap::new(),
            taints: Vec::new(),
            capacity: Resources {
                cpu_milli: 2000,
                mem_mib: 4096,
                gpus: 0,
            },
            allocatable: Resources {
                cpu_milli: 2000,
                mem_mib: 4096,
                gpus: 0,
            },
            memory_pressure: false,
            cordoned: false,
        });
        c.submit_standalone_pod(Pod {
            name: "tiny-cpu-pod".into(),
            owner_deployment: None,
            image_rev: 1,
            labels: BTreeMap::from([("app".into(), "other".into())]),
            tolerations: Vec::new(),
            requests: Resources {
                cpu_milli: 50,
                mem_mib: 64,
                gpus: 0,
            },
            limits: Resources {
                cpu_milli: 100,
                mem_mib: 128,
                gpus: 0,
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
        c.step_tick(1.0);
        // Also cover PDB non-matching label branch
        c.upsert_pdb(PodDisruptionBudget {
            name: "other-pdb".into(),
            label_key: "app".into(),
            label_val: "unrelated".into(),
            min_available: 1,
            blocked_evictions: 0,
        });
        let _ = c.try_evict_pod("tiny-cpu-pod");
        c.nodes.get_mut("rack-a").unwrap().cordoned = true;
        c.nodes.get_mut("rack-b").unwrap().taints.push(Taint {
            key: "dedicated".into(),
            value: "gpu".into(),
            effect: TaintEffect::NoSchedule,
        });

        // Submit CPU-too-big and mem-too-big pending pods
        for (name, cpu, mem) in [("huge-cpu", 99_000, 128), ("huge-mem", 100, 99_000)] {
            c.submit_standalone_pod(Pod {
                name: name.into(),
                owner_deployment: None,
                image_rev: 1,
                labels: BTreeMap::from([("app".into(), "other".into())]),
                tolerations: vec![Toleration {
                    key: "dedicated".into(),
                    value: "gpu".into(),
                }],
                requests: Resources {
                    cpu_milli: cpu,
                    mem_mib: mem,
                    gpus: 0,
                },
                limits: Resources {
                    cpu_milli: cpu,
                    mem_mib: mem,
                    gpus: 0,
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
        }
        c.step_tick(1.0);
        assert_eq!(
            c.pods["huge-cpu"].unschedulable_reason.as_deref(),
            Some("Insufficient cpu")
        );
        assert_eq!(
            c.pods["huge-mem"].unschedulable_reason.as_deref(),
            Some("Insufficient memory")
        );

        // Untolerated taint when all nodes tainted/cordoned
        c.nodes.get_mut("rack-c").unwrap().cordoned = true;
        c.nodes.get_mut("cpu-only").unwrap().taints.push(Taint {
            key: "gpu".into(),
            value: "only".into(),
            effect: TaintEffect::NoSchedule,
        });
        c.submit_standalone_pod(Pod {
            name: "taint-fail".into(),
            owner_deployment: None,
            image_rev: 1,
            labels: BTreeMap::new(),
            tolerations: Vec::new(),
            requests: Resources {
                cpu_milli: 100,
                mem_mib: 100,
                gpus: 0,
            },
            limits: Resources {
                cpu_milli: 100,
                mem_mib: 100,
                gpus: 0,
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
        c.step_tick(1.0);
        assert!(c.pods["taint-fail"].unschedulable_reason.is_some());

        // NetworkPolicy non-matching src returns false when dst has a policy
        c.upsert_netpol(NetworkPolicy {
            name: "only-api".into(),
            from_label: ("app".into(), "api".into()),
            to_label: ("app".into(), "api".into()),
            allow: true,
        });
        let api_pod = c
            .pods
            .values()
            .find(|p| p.labels.get("app").map(String::as_str) == Some("api"))
            .unwrap()
            .name
            .clone();
        assert!(!c.can_communicate("huge-cpu", &api_pod));

        // Node memory pressure eviction (> 90% allocatable RAM)
        c.nodes.get_mut("rack-a").unwrap().cordoned = false;
        let victim_node = c.pods[&api_pod].node.clone().unwrap();
        c.nodes.get_mut(&victim_node).unwrap().allocatable.mem_mib = 100;
        c.step_tick(1.0);
        assert!(c.nodes[&victim_node].memory_pressure);

        // Evict missing pod error & shockwave ring buffer > 32
        assert!(c.try_evict_pod("does-not-exist").is_err());
        c.upsert_pdb(PodDisruptionBudget {
            name: "lock".into(),
            label_key: "app".into(),
            label_val: "api".into(),
            min_available: 100,
            blocked_evictions: 0,
        });
        for _ in 0..35 {
            let _ = c.try_evict_pod(&api_pod);
        }
        assert_eq!(c.shockwaves.len(), 32);

        // HPA targeting missing deployment & zero ready pods (dropped traffic + snapshot 0 ready)
        c.upsert_hpa(Hpa {
            name: "orphan-hpa".into(),
            target_deployment: "missing-dep".into(),
            min_replicas: 1,
            max_replicas: 5,
            target_cpu_pct: 50,
            stabilization_window_s: 10.0,
            last_scale_up_s: 0.0,
            last_scale_down_s: 0.0,
        });
        c.upsert_hpa(Hpa {
            name: "api-hpa-zero".into(),
            target_deployment: "api".into(),
            min_replicas: 1,
            max_replicas: 5,
            target_cpu_pct: 50,
            stabilization_window_s: 10.0,
            last_scale_up_s: 0.0,
            last_scale_down_s: 0.0,
        });
        for p in c.pods.values_mut() {
            p.probes.ready = false;
            p.probes.startup_ticks_left = 10;
        }
        // Also cover old unready pod during rolling update & scale down
        c.deployments.get_mut("api").unwrap().image_rev = 5;
        c.deployments.get_mut("api").unwrap().max_unavailable = 5;
        c.step_tick(1.0);
        assert!(c.dropped_requests > 0);
        let snap0 = c.snapshot();
        assert!(snap0.traffic_flows.is_empty());

        // ManifestCap: new deployment, comments, blank lines, bad lines, parse errors
        let diff = c
            .apply_manifest("# hdr\n\ndeployment worker 2 1\nunknown line\n")
            .expect("apply new dep");
        assert_eq!(diff.applied.len(), 1);
        assert_eq!(diff.rejected.len(), 1);
        assert!(c.apply_manifest("deployment bad notnum 1").is_err());
        assert!(c.apply_manifest("deployment bad 2 notrev").is_err());
        assert!(c.apply_manifest("only_bad_directive").is_err());

        // Import state with empty params and no camera
        let mut st = c.export_state();
        st.params.clear();
        st.camera = None;
        c.import_state(&st).expect("import empty");
    }

    #[test]
    fn track_e_k8s_lab_pack_verifies_and_exports_coursera() {
        let pack = flagship_lab_pack();
        let mut starter = K8sCluster::new_default(4202);
        let mut solution = K8sCluster::new_default(4202);
        let rep = sim_contract_core::verify_lab_pack(&pack, &mut starter, &mut solution)
            .expect("k8s lab pack must verify starter-fail and solution-pass");
        assert!(rep.passed);
        assert_eq!(rep.starter_failed_checks.len(), 3);
        assert_eq!(rep.solution_passed_checks.len(), 3);
        let md =
            sim_contract_core::export_coursera_markdown(&pack, "https://interactive.paiml.com")
                .expect("coursera export");
        assert!(md.contains("lab-k8s-oomkill-recovery"));
        assert!(md.contains("https://interactive.paiml.com/simulations/k8s-living-rack/#s="));
        assert!(md.contains("k8s-q2-avg-mem-mib"));
    }
}
