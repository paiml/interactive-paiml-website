//! `webos-core`: "The Glass Kernel" — pure-Rust metered POSIX-subset tiny shell and micro-kernel.

#![forbid(unsafe_code)]

pub mod kernel;
pub mod parser;
pub mod vfs;

pub use kernel::{
    CgroupLimits, GlassKernel, KernelSnapshot, PidTelemetry, PipeRing, PipeTelemetry, ProcState,
    Process, ReaperWatchdog, VmFault, MAX_CALL_DEPTH, MAX_ENV_BYTES, MAX_GAS_PER_CMD, MAX_OPEN_FDS,
    MAX_PROCS, MAX_STDOUT_BYTES, PIPE_CAP,
};
pub use parser::{parse_line, ChainOp, Pipeline, Redir, SimpleCommand, Stmt};
pub use vfs::{Inode, InodeKind, PageCache, Vfs, VfsError, ZramSlab, MAX_INODES, MAX_VFS_BYTES};

/// Build the Track E Coursera Lab Pack for `glass-kernel-os` (starved cgroup & gas
/// limits starter state -> properly provisioned metered kernel solution state).
#[must_use]
pub fn flagship_lab_pack() -> sim_contract_core::LabPackV1 {
    use sim_contract_core::{
        CommandCap, LabPackV1, LabTask, SeededQuizItem, SimProduct, SimStateV1,
    };

    let mut starter = SimStateV1::new("webos-glass-kernel", "starved-cgroup", 4203);
    starter.params.insert("pids_max".into(), 4.0);
    starter.params.insert("max_gas".into(), 500.0);
    starter.params.insert("mem_max_bytes".into(), 256.0);

    let mut solution = SimStateV1::new("webos-glass-kernel", "healthy-sandbox", 4203);
    solution.params.insert("pids_max".into(), 64.0);
    solution.params.insert("max_gas".into(), 200_000.0);
    solution
        .params
        .insert("mem_max_bytes".into(), MAX_VFS_BYTES as f64);

    let mut probe = GlassKernel::new(4203);
    probe
        .import_state(&solution)
        .expect("webos solution state valid");
    let hook_out = probe.exec_command("cat /var/log/access.log | grep 500 | wc -l");
    let err_count = hook_out.stdout.trim().parse::<f64>().unwrap_or(0.0);
    let sigpipe_out = probe.exec_command("yes | head -n 5");
    let sigpipe_gas = f64::from(sigpipe_out.gas_used);

    LabPackV1 {
        id: "lab-webos-cgroup-hardening".into(),
        page_id: "webos-glass-kernel".into(),
        route_slug: "glass-kernel-os".into(),
        title: "Provision cgroup Limits & Gas Metering on the Glass Kernel".into(),
        learning_objective: "Fix starved pids.max, memory.max, and command gas limits so POSIX pipelines execute cleanly without fork/OOM/gas faults.".into(),
        starter_state: starter,
        solution_state: solution,
        tasks: vec![
            LabTask {
                id: "raise-pids-max".into(),
                prompt: "Increase cgroup pids.max to at least 16 so multi-stage shell pipelines can spawn without EAGAIN.".into(),
                hint: "Set pids_max=64 (the sandbox ceiling).".into(),
                check_id: "pids-budget-adequate".into(),
            },
            LabTask {
                id: "restore-cgroup-memory-headroom".into(),
                prompt: "Configure cgroup memory.max with at least 2x headroom over seeded VFS storage.".into(),
                hint: "Set mem_max_bytes=4194304 (4 MiB).".into(),
                check_id: "cgroup-mem-headroom".into(),
            },
            LabTask {
                id: "restore-gas-budget".into(),
                prompt: "Raise command gas limit to at least 10,000 ticks so legitimate pipelines finish while infinite loops still halt.".into(),
                hint: "Set max_gas=200000.".into(),
                check_id: "gas-budget-adequate".into(),
            },
        ],
        quiz_bank: vec![
            SeededQuizItem {
                id: "webos-q1-http-500-count".into(),
                seed: 4203,
                question: "After restoring kernel budgets under seed 4203, what integer does `cat /var/log/access.log | grep 500 | wc -l` print?".into(),
                expected_value: err_count,
                tolerance: 0.0,
                unit: "lines".into(),
                explanation: "The seeded access log contains exactly 3 HTTP 500 error lines.".into(),
            },
            SeededQuizItem {
                id: "webos-q2-sigpipe-gas".into(),
                seed: 4213,
                question: "Under seed 4213, how many deterministic gas ticks does `yes | head -n 5` consume before SIGPIPE terminates `yes`?".into(),
                expected_value: sigpipe_gas,
                tolerance: 1.0,
                unit: "gas".into(),
                explanation: "Cooperative 4 KiB pipe backpressure delivers SIGPIPE in well under 50 gas ticks.".into(),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_contract_core::{CommandCap, SimProduct};

    /// Falsifier 1: Infinite loop (`while true; do echo x; done`) -> `VmFault::GasExhausted`.
    #[test]
    fn falsifier_1_infinite_loop_hits_gas_exhausted() {
        let mut k = GlassKernel::new(1);
        k.max_gas = 500;
        let out = k.exec_command("while true; do echo x; done");
        assert_eq!(out.fault.as_deref(), Some("VmFault::GasExhausted"));
        assert_eq!(k.last_fault, Some(VmFault::GasExhausted));
        assert!(out.gas_used > 500);
    }

    /// Falsifier 2: Fork bomb / subshell storm -> `EAGAIN` + cgroup `pids.max` + `reaper` trigger.
    #[test]
    fn falsifier_2_fork_bomb_and_subshell_storm_trigger_cgroup_and_reaper() {
        let mut k = GlassKernel::new(2);
        k.cgroup.pids_max = 8;
        let out = k.exec_command(":(){ :|:& };: ");
        assert!(out.stderr.contains("EAGAIN") || out.fault.is_some());
        assert!(k.cgroup.pids_rejections > 0);
        assert!(k.reaper.watchdog_triggers > 0);

        // Also verify nested subshell storm hits pids.max / call depth cleanly
        let mut k2 = GlassKernel::new(2);
        k2.cgroup.pids_max = 6;
        let out2 = k2.exec_command("f() { (f) }; f");
        assert!(out2.fault.is_some());
        assert!(k2.reaper.watchdog_triggers > 0);
    }

    /// Falsifier 3: `yes | head -n 5` -> 4 KB pipe delivers `SIGPIPE`, exits cleanly in < 50 gas with 5 lines.
    #[test]
    fn falsifier_3_yes_pipe_head_delivers_sigpipe_under_50_gas() {
        let mut k = GlassKernel::new(3);
        let out = k.exec_command("yes | head -n 5");
        assert_eq!(out.exit_code, 0);
        assert_eq!(out.stdout, "y\ny\ny\ny\ny\n");
        assert!(
            out.gas_used < 50,
            "expected < 50 gas ticks, got {}",
            out.gas_used
        );
        assert_eq!(k.last_signal.as_deref(), Some("SIGPIPE"));
        assert!(k.pipes.values().any(|p| p.sigpipe_delivered));
    }

    /// Falsifier 4: Pipe deadlock -> cooperative scheduler detects `VmFault::DeadlockDetected`.
    #[test]
    fn falsifier_4_pipe_deadlock_detected_deterministically() {
        let mut k = GlassKernel::new(4);
        let out = k.simulate_pipe_deadlock();
        assert_eq!(out.fault.as_deref(), Some("VmFault::DeadlockDetected"));
        assert_eq!(k.last_fault, Some(VmFault::DeadlockDetected));
    }

    /// Falsifier 5: 512 MB VFS/env bomb refused BEFORE allocation with ENOSPC/ENOMEM + OOMKill.
    #[test]
    fn falsifier_5_vfs_and_env_bombs_refused_before_allocation() {
        let mut k = GlassKernel::new(5);
        // 512 MB dd bomb (bs=1024 count=524288)
        let dd_out = k.exec_command("dd bs=1024 count=524288 of=/tmp/bomb.img");
        assert_eq!(dd_out.exit_code, 137);
        assert_eq!(dd_out.fault.as_deref(), Some("VmFault::OutOfSpace"));
        assert!(k.cgroup.oom_kills >= 1);
        assert!(k.vfs.used_bytes < MAX_VFS_BYTES);

        // Exponential env doubling bomb (`a=$a$a`)
        let _ = k.exec_command("a=0123456789abcdef0123456789abcdef");
        let mut tripped = false;
        for _ in 0..20 {
            let res = k.exec_command("a=$a$a");
            if res.fault.as_deref() == Some("VmFault::OutOfMemory") {
                tripped = true;
                break;
            }
        }
        assert!(tripped, "env doubling bomb must trigger OutOfMemory");
        assert!(k.env_bytes <= MAX_ENV_BYTES);
        assert!(k.cgroup.oom_kills >= 2);
    }

    /// Falsifier 6: Pixar 3-second viral hook `cat /var/log/access.log | grep 500 | wc -l`
    /// + byte-exact deterministic `state_hash()` across two independent runs!
    #[test]
    fn falsifier_6_pixar_hook_and_byte_exact_determinism() {
        let mut a = GlassKernel::new(99);
        let mut b = GlassKernel::new(99);
        let out_a = a.exec_command("cat /var/log/access.log | grep 500 | wc -l");
        let out_b = b.exec_command("cat /var/log/access.log | grep 500 | wc -l");
        assert_eq!(out_a.exit_code, 0);
        assert_eq!(out_a.stdout, "3\n");
        assert_eq!(out_a, out_b);
        assert_eq!(a.state_hash(), b.state_hash());

        let snap = a.snapshot();
        assert_eq!(snap.sim_tick, 1);
        assert!(snap.zram_compression_ratio >= 1.0);
        assert!(!snap.pipe_fills.is_empty());
    }

    #[test]
    fn builtins_redirections_chaining_and_sim_product_contract() {
        let mut k = GlassKernel::default();
        assert_eq!(k.meta().domain, "webos");
        assert_eq!(k.exec_command("pwd").stdout, "/home/user\n");
        assert_eq!(
            k.exec_command("mkdir /tmp/work && cd /tmp/work && pwd")
                .stdout,
            "/tmp/work\n"
        );
        assert_eq!(k.exec_command("echo 'hello $USER' > note.txt").exit_code, 0);
        assert_eq!(k.exec_command("cat note.txt").stdout, "hello $USER\n");
        assert_eq!(
            k.exec_command("echo \"hi ${USER}\" >> note.txt").exit_code,
            0
        );
        assert_eq!(
            k.exec_command("tail -n 1 < note.txt").stdout,
            "hi sovereign\n"
        );
        assert_eq!(k.exec_command("grep hi note.txt").stdout, "hi sovereign\n");
        assert_eq!(k.exec_command("cat note.txt | wc").exit_code, 0);
        assert_eq!(
            k.exec_command("touch empty.txt && ls /tmp/work").exit_code,
            0
        );
        assert_eq!(
            k.exec_command("dd bs=16 count=4 of=/tmp/small.bin")
                .exit_code,
            0
        );
        assert_eq!(k.exec_command("ps").exit_code, 0);
        assert_eq!(k.exec_command("free").exit_code, 0);
        assert_eq!(k.exec_command("cgroup").exit_code, 0);
        assert_eq!(k.exec_command("reaper").exit_code, 0);
        assert_eq!(k.exec_command("help").exit_code, 0);
        assert_eq!(k.exec_command("rm empty.txt").exit_code, 0);
        assert_eq!(
            k.exec_command("false_cmd || echo fallback").stdout,
            "fallback\n"
        );
        assert!(!k.terminal_cells().is_empty());

        let st = k.export_state();
        k.import_state(&st).expect("import state");
        k.step_tick(0.016);
        assert!(k.checks().iter().all(|c| c.passed));
    }

    #[test]
    fn complete_webos_branch_coverage() {
        // VmFault Display for all variants
        for f in [
            VmFault::GasExhausted,
            VmFault::DeadlockDetected,
            VmFault::ProcLimitExceeded,
            VmFault::CallDepthExceeded,
            VmFault::FdLimitExceeded,
            VmFault::OutOfMemory,
            VmFault::OutOfSpace,
            VmFault::StdoutLimitExceeded,
            VmFault::SigPipe,
        ] {
            assert!(f.to_string().starts_with("VmFault::"));
        }

        // VFS edge cases: root relative, .., NotDir, IsDir, NoSpace (bytes & inodes), overwrite, list_dir("/")
        let mut vfs = Vfs::default();
        assert_eq!(Vfs::resolve_path("/", "etc/../tmp"), "/tmp");
        assert_eq!(Vfs::resolve_path("/tmp", ".."), "/");
        assert!(vfs.write_file("/top.txt", b"ab", false).is_ok());
        assert!(vfs.write_file("/top.txt", b"cd", false).is_ok());
        assert!(vfs.mkdir_all("/top.txt/sub").is_err());
        assert!(vfs.write_file("/", b"x", false).is_err());
        assert!(vfs.read_file("/").is_err());
        assert!(vfs.list_dir("/top.txt").is_err());
        assert!(!vfs.list_dir("/").unwrap().is_empty());
        assert!(vfs.remove("/").is_err());
        assert!(vfs.remove("/top.txt").is_ok());
        vfs.max_bytes = vfs.used_bytes + 80;
        assert!(vfs.write_file("/tmp/a.txt", &[b'x'; 50], false).is_ok());
        assert!(vfs.write_file("/tmp/a.txt", &[b'x'; 200], true).is_err());
        assert!(vfs.write_file("/tmp/a.txt", &[b'x'; 250], false).is_err());
        assert!(vfs.write_file("/tmp/b.txt", &[b'x'; 250], false).is_err());
        vfs.max_inodes = vfs.inodes.len();
        assert!(vfs.write_file("/tmp/c.txt", b"1", false).is_err());
        assert!(vfs.mkdir_all("/tmp/d").is_err());
    }

    #[test]
    fn page_cache_zram_and_parser_edges() {
        // PageCache hit_ratio when empty and hit + ZramSlab empty & same-fill
        let mut pc = PageCache::default();
        assert_eq!(pc.hit_ratio(), 0.0);
        pc.record_read("/a", 10);
        pc.record_read("/a", 10);
        assert!((pc.hit_ratio() - 0.5).abs() < 1e-6);
        let mut zr = ZramSlab::default();
        assert_eq!(zr.compression_ratio(), 1.0);
        zr.ingest_page(&[]);
        zr.ingest_page(&[0u8; 64]);
        assert!(zr.compression_ratio() > 1.0);

        // Parser edge cases: comments, quotes, errors, chains, standalone func def
        assert!(parse_line("").unwrap().is_none());
        assert!(parse_line("# comment").unwrap().is_none());
        assert!(parse_line("echo a # inline comment").unwrap().is_some());
        assert!(parse_line("echo \"a\\\"b\" ; echo 'x=1'")
            .unwrap()
            .is_some());
        assert!(parse_line("hello() { echo hi }").unwrap().is_some());
        assert!(parse_line("bad name() { echo hi }").is_err());
        for bad in [
            "&& echo a",
            "|| echo a",
            "&",
            "| echo a",
            "echo a |",
            "echo >",
            "cat <",
            "echo a & b",
        ] {
            assert!(parse_line(bad).is_err(), "expected parse error for {bad}");
        }
    }

    #[test]
    fn kernel_builtin_error_paths() {
        // Kernel shell builtins, error paths, kill, subshell errors, pipe backpressure, stdout/fd/gas limits
        let mut k = GlassKernel::new(11);
        assert_eq!(k.exec_command("").exit_code, 0);
        assert_eq!(k.exec_command("&& bad").exit_code, 2);
        assert_eq!(k.exec_command("echo a ; echo b").stdout, "a\nb\n");
        assert_eq!(k.exec_command("yes hi | head -n2").stdout, "hi\nhi\n");
        assert_eq!(k.exec_command("echo 'no_nl' | grep no").stdout, "no_nl\n");
        assert_eq!(
            k.exec_command("cat < /var/log/access.log | head -n 1")
                .exit_code,
            0
        );
        assert_eq!(k.exec_command("cat < /missing.txt").exit_code, 1);
        assert_eq!(k.exec_command("cat /missing.txt").exit_code, 1);
        assert_eq!(k.exec_command("grep foo /missing.txt").exit_code, 1);
        assert_eq!(k.exec_command("cd /missing").exit_code, 1);
        assert_eq!(k.exec_command("ls /missing").exit_code, 1);
        assert_eq!(k.exec_command("mkdir /var/log/access.log/sub").exit_code, 1);
        assert_eq!(k.exec_command("touch /").exit_code, 1);
        assert_eq!(k.exec_command("rm /missing").exit_code, 1);
        assert_eq!(k.exec_command("echo hi > /").exit_code, 1);
        assert_eq!(k.exec_command("kill 1").exit_code, 1);
        assert_eq!(k.exec_command("kill 9999").exit_code, 1);
    }

    #[test]
    fn subshells_pipes_and_gas_limits() {
        let mut k = GlassKernel::new(11);
        // Spawn a subshell zombie & kill it + test empty subshell + syntax error subshell
        let _ = k.exec_command("()");
        let _ = k.exec_command("(&&)");
        let pid_to_kill = k.next_pid;
        let _ = k.exec_command("(echo ok)");
        assert_eq!(k.exec_command(&format!("kill {pid_to_kill}")).exit_code, 0);

        // Function definition returning syntax error & empty body
        let _ = k.exec_command("emptyfn() {  }; emptyfn");
        let _ = k.exec_command("badfn() { && }; badfn");
        let _ = k.exec_command("okfn() { echo z }; okfn | okfn");

        // Pipe backpressure (write > 4096 B across pipe)
        let big_file = vec![b'a'; 5000];
        let _ = k.vfs.write_file("/tmp/big5k.txt", &big_file, false);
        assert_eq!(k.exec_command("cat /tmp/big5k.txt | wc -l").exit_code, 0);

        // Redirect OutOfSpace
        k.vfs.max_bytes = k.vfs.used_bytes + 2;
        let oos = k.exec_command("echo toolong > /tmp/oos.txt");
        assert_eq!(oos.fault.as_deref(), Some("VmFault::OutOfSpace"));
        k.vfs.max_bytes = MAX_VFS_BYTES;

        // Gas exhaustion in pipeline & top-level
        k.max_gas = 2;
        let _ = k.exec_command("cat /tmp/big5k.txt | grep a | wc -l");
        k.max_gas = 0;
        let _ = k.exec_command("echo nope");
        k.max_gas = MAX_GAS_PER_CMD;
    }

    #[test]
    fn fd_and_proc_limits() {
        // FD limit & pids_max in simulate_pipe_deadlock and pipeline
        let mut kfd = GlassKernel::new(12);
        for i in 0..63 {
            kfd.procs.insert(
                100 + i,
                Process {
                    pid: 100 + i,
                    ppid: 1,
                    name: "busy".into(),
                    state: ProcState::Running,
                    open_fds: 2,
                    signal: None,
                },
            );
        }
        assert_eq!(
            kfd.simulate_pipe_deadlock().fault.as_deref(),
            Some("VmFault::ProcLimitExceeded")
        );
        // 1 free proc slot -> second proc fails in simulate_pipe_deadlock
        kfd.procs.remove(&162);
        assert_eq!(
            kfd.simulate_pipe_deadlock().fault.as_deref(),
            Some("VmFault::FdLimitExceeded")
        );
        // Pipeline spawn_proc failure & subshell spawn_proc failure
        assert!(kfd.exec_command("echo hi").fault.is_some());
        assert!(kfd.exec_command("(echo hi)").fault.is_some());
    }

    #[test]
    fn terminal_trim_call_depth_and_parser_edges() {
        // Terminal log trimming > 64 lines
        let mut klog = GlassKernel::new(13);
        for _ in 0..70 {
            let _ = klog.exec_command("pwd");
        }
        assert_eq!(klog.terminal_cells().len(), 64);

        // Call depth exhaustion via recursive subshell with large pids_max
        let mut kdep = GlassKernel::new(14);
        let mut nested = "echo ok".to_string();
        for _ in 0..34 {
            nested = format!("({nested})");
        }
        let d_out = kdep.exec_command(&nested);
        assert_eq!(d_out.fault.as_deref(), Some("VmFault::CallDepthExceeded"));

        // Additional branch coverage: parser unclosed quotes, empty while, leading/trailing ;, single-quoted assign
        assert!(parse_line("echo 'unclosed").is_err());
        assert!(parse_line("echo \"unclosed").is_err());
        assert!(parse_line("f() { echo 1 }; # comment").unwrap().is_some());
        assert!(parse_line("while true; do ; done").unwrap().is_some());
        assert!(parse_line("; echo a ;").unwrap().is_some());
        assert!(parse_line("'x=1'").unwrap().is_some());

        // Vfs remove directory
        let mut vdir = Vfs::default();
        assert!(vdir.remove("/tmp").is_ok());
    }

    #[test]
    fn empty_while_and_recursive_functions() {
        // Kernel extra paths: empty while gas exhaustion, chain fault short-circuit, env expansion OOM,
        // recursive fn CallDepthExceeded, yes stdout cap, Buffer SIGPIPE & BlockedWrite, grep/head/tail/wc multi-chunk
        let mut kx = GlassKernel::new(15);
        kx.max_gas = 5;
        assert_eq!(
            kx.exec_command("while true; do ; done").fault.as_deref(),
            Some("VmFault::GasExhausted")
        );
        assert_eq!(
            kx.exec_command("while true; do ; done && echo never")
                .fault
                .as_deref(),
            Some("VmFault::GasExhausted")
        );
        kx.max_gas = MAX_GAS_PER_CMD;

        // Recursive function CallDepthExceeded (with high pids_max)
        kx.cgroup.pids_max = MAX_PROCS;
        let _ = kx.exec_command("rec() { rec }; rec");
        assert_eq!(kx.last_fault, Some(VmFault::CallDepthExceeded));
        let _ = kx.exec_command("rf() { rf }; rf | rf");
        assert!(kx.last_fault.is_some());
    }

    #[test]
    fn env_expansion_out_of_memory() {
        // Env expansion OOM in assignment, single command, pipeline, and literal overflow
        let mut ke = GlassKernel::new(16);
        let big33k = "A".repeat(33_000);
        let _ = ke.exec_command(&format!("B={big33k}"));
        assert_eq!(
            ke.exec_command("C=$B$B").fault.as_deref(),
            Some("VmFault::OutOfMemory")
        );
        assert_eq!(
            ke.exec_command("$B$B").fault.as_deref(),
            Some("VmFault::OutOfMemory")
        );
        assert_eq!(
            ke.exec_command("echo $B$B | wc -l").fault.as_deref(),
            Some("VmFault::OutOfMemory")
        );
        let lit65k = "Z".repeat(MAX_ENV_BYTES + 10);
        assert_eq!(
            ke.exec_command(&format!("echo {lit65k}")).fault.as_deref(),
            Some("VmFault::OutOfMemory")
        );
        // Unclosed ${VAR and missing $NOPE
        assert_eq!(ke.exec_command("echo ${USER $NOPE").exit_code, 2);
        assert_eq!(ke.exec_command("echo $NOPE").stdout, "\n");
    }

    #[test]
    fn stdout_limit_paths() {
        // Yes hitting MAX_STDOUT_BYTES directly (no pipe) & ExecCtx::push_stdout overflow
        let mut ky = GlassKernel::new(17);
        let big_yes = format!("yes {}", "X".repeat(4096));
        assert_eq!(
            ky.exec_command(&big_yes).fault.as_deref(),
            Some("VmFault::StdoutLimitExceeded")
        );
        // Chained commands pushing past MAX_STDOUT_BYTES in ctx.push_stdout
        let chunk150k = "Y".repeat(150_000);
        let _ = ky.vfs.write_file("/tmp/c150k", chunk150k.as_bytes(), false);
        let ovf = ky.exec_command("cat /tmp/c150k ; cat /tmp/c150k");
        assert_eq!(ovf.fault.as_deref(), Some("VmFault::StdoutLimitExceeded"));
    }

    /// Kernel with a file larger than one pipe buffer.
    fn lines6k_kernel() -> GlassKernel {
        let mut kb = GlassKernel::new(18);
        let mut lines_6k = String::new();
        for i in 0..300 {
            lines_6k.push_str(&format!("line-{i:03}-padding-0123456789\n"));
        }
        lines_6k.push_str("tail-no-newline");
        let _ = kb
            .vfs
            .write_file("/tmp/lines6k.txt", lines_6k.as_bytes(), false);
        kb
    }

    #[test]
    fn pipe_buffer_sigpipe_and_blocked_write() {
        // Buffer hitting SIGPIPE & BlockedWrite (> 4096 B piped into head -n 1 / tail -n 1 / grep / head default)
        let mut kb = lines6k_kernel();
        assert_eq!(
            kb.exec_command("cat /tmp/lines6k.txt | head -n 1")
                .exit_code,
            0
        );
        assert_eq!(kb.exec_command("cat /tmp/lines6k.txt | head").exit_code, 0);
        assert_eq!(
            kb.exec_command("cat /tmp/lines6k.txt | grep tail-no-newline")
                .stdout,
            "tail-no-newline\n"
        );
        assert_eq!(
            kb.exec_command("cat /tmp/lines6k.txt | tail -n 2")
                .exit_code,
            0
        );
        assert_eq!(
            kb.exec_command("cat /tmp/lines6k.txt | head -n bad")
                .exit_code,
            2
        );
        assert_eq!(
            kb.exec_command("cat /tmp/lines6k.txt | head -nbad")
                .exit_code,
            2
        );
    }

    #[test]
    fn pipe_backpressure_and_non_matching_eof() {
        let mut kb = lines6k_kernel();
        // Backpressure (10 KB cat into 4 KB pipe with 256 B/tick reader) + blocked-read waits + non-matching EOF
        let big10k = "a\n".repeat(5200);
        let _ = kb
            .vfs
            .write_file("/tmp/big10k.txt", big10k.as_bytes(), false);
        assert_eq!(
            kb.exec_command("cat /tmp/big10k.txt | wc -l").stdout,
            "5200\n"
        );
        assert_eq!(
            kb.exec_command("cat /tmp/lines6k.txt | grep nope | grep nope")
                .stdout,
            ""
        );
        assert_eq!(
            kb.exec_command("cat /tmp/lines6k.txt | grep nope | head -n 1")
                .stdout,
            ""
        );
        assert_eq!(
            kb.exec_command("cat /tmp/lines6k.txt | grep nope | tail -n 1")
                .stdout,
            ""
        );
    }

    #[test]
    fn zombies_kill_dd_and_write_budget() {
        let mut kb = lines6k_kernel();
        // Zombie reaping, skipped chain branch, mixed non-fn|fn pipeline, kill non-numeric, dd if=...
        let _ = kb.exec_command("(echo zombie_child)");
        assert!(kb.exec_command("reaper").stdout.contains("reaped="));
        assert_eq!(kb.exec_command("missing_cmd && echo skipped").stdout, "");
        let _ = kb.exec_command("fn2() { echo f }; echo a | fn2");
        assert_eq!(kb.exec_command("kill notnum").exit_code, 1);
        assert_eq!(
            kb.exec_command("dd if=/dev/zero bs=8 count=2 of=/tmp/d2")
                .exit_code,
            0
        );
        assert_eq!(kb.exec_command("dd bs=8 count=1").exit_code, 0);
        assert!(kb.vfs.check_write_budget("/", 1, false).is_err());
        assert!(kb.vfs.check_write_budget("/tmp/d2", 1, true).is_ok());
        assert!(kb
            .vfs
            .check_write_budget("/tmp/d2", MAX_VFS_BYTES + 1, false)
            .is_err());
        // Empty import_state params
        let empty_st = sim_contract_core::SimStateV1::new("webos-glass-kernel", "base", 1);
        kb.import_state(&empty_st).expect("empty import");
    }

    #[test]
    fn track_e_webos_lab_pack_verifies_and_exports_coursera() {
        let pack = flagship_lab_pack();
        let mut starter = GlassKernel::new(4203);
        let mut solution = GlassKernel::new(4203);
        let rep = sim_contract_core::verify_lab_pack(&pack, &mut starter, &mut solution)
            .expect("webos lab pack must verify starter-fail and solution-pass");
        assert!(rep.passed);
        assert_eq!(rep.starter_failed_checks.len(), 3);
        assert_eq!(rep.solution_passed_checks.len(), 3);
        let md =
            sim_contract_core::export_coursera_markdown(&pack, "https://interactive.paiml.com")
                .expect("coursera export");
        assert!(md.contains("lab-webos-cgroup-hardening"));
        assert!(md.contains("https://interactive.paiml.com/simulations/glass-kernel-os/#s="));
        assert!(md.contains("webos-q1-http-500-count"));
    }

    #[test]
    fn utf8_survives_parsing_and_expansion() {
        let mut k = GlassKernel::new(21);
        for (cmd, want) in [
            ("echo café", "café\n"),
            ("echo 'naïve 日本'", "naïve 日本\n"),
            ("echo \"é \\é $USER ü\"", "é \\é sovereign ü\n"),
            ("X=ñandú; echo ${X}é", "ñandúé\n"),
            ("echo café | grep fé", "café\n"),
        ] {
            assert_eq!(k.exec_command(cmd).stdout, want, "{cmd}");
        }
    }

    #[test]
    fn redirects_after_subshells_and_functions_take_effect() {
        let mut k = GlassKernel::new(22);
        let out = k.exec_command("(echo one; echo two) > /tmp/sub.txt");
        assert_eq!((out.stdout.as_str(), out.exit_code), ("", 0));
        assert_eq!(k.exec_command("cat /tmp/sub.txt").stdout, "one\ntwo\n");
        let _ = k.exec_command("echo kept; (echo three) >> /tmp/sub.txt");
        assert_eq!(
            k.exec_command("cat /tmp/sub.txt").stdout,
            "one\ntwo\nthree\n"
        );
        let out = k.exec_command("echo kept; (echo x) > /tmp/y.txt; echo after");
        assert_eq!(out.stdout, "kept\nafter\n");
        let out = k.exec_command("f() { echo fn }; f > /tmp/f.txt");
        assert_eq!(out.stdout, "");
        assert_eq!(k.exec_command("cat /tmp/f.txt").stdout, "fn\n");
        assert_eq!(k.exec_command("(cat /missing) > /tmp/z.txt").exit_code, 1);
    }

    #[test]
    fn unsupported_subshell_syntax_is_an_error() {
        let mut k = GlassKernel::new(23);
        for (cmd, msg) in [
            ("(echo a) b", "unexpected word after ')'"),
            ("(echo a) (echo b)", "unexpected word after ')'"),
            ("(wc -l) < /var/log/access.log", "not supported with ( )"),
            ("(echo a) | wc -l", "not supported with ( )"),
        ] {
            let out = k.exec_command(cmd);
            assert_eq!(out.exit_code, 2, "{cmd}");
            assert!(out.stderr.contains(msg), "{cmd}: {}", out.stderr);
        }
    }

    /// Redirect targets are expanded and unquoted like any other word.
    #[test]
    fn redirect_targets_are_expanded_and_unquoted() {
        let mut k = GlassKernel::new(23);
        for (cmd, file) in [
            ("echo hi > 'out 1.txt'", "'out 1.txt'"),
            ("f=out2; echo hi > $f", "out2"),
            ("echo hi > \"${f}.q\"", "out2.q"),
            ("g() { f=late; echo hi }; g > $f", "out2"),
            ("(echo hi) > '$f'", "'$f'"),
        ] {
            assert_eq!(k.exec_command(cmd).exit_code, 0, "{cmd}");
            assert_eq!(
                k.exec_command(&format!("cat {file}")).stdout,
                "hi\n",
                "{cmd}"
            );
        }
        let _ = k.exec_command("f=log; echo a > 'log'; echo b >> $f; echo c >> 'log'");
        assert_eq!(k.exec_command("cat < $f").stdout, "a\nb\nc\n");
        assert_eq!(k.exec_command("cat < 'log'").stdout, "a\nb\nc\n");
        for cmd in ["echo hi > $unset", "cat < ''"] {
            let out = k.exec_command(cmd);
            assert_eq!((out.exit_code, out.stdout.as_str()), (1, ""), "{cmd}");
            assert!(out.stderr.contains("empty redirect target"), "{cmd}");
        }
    }

    #[test]
    fn redirect_target_over_the_env_limit_is_an_oom() {
        let mut k = GlassKernel::new(25);
        let _ = k.exec_command(&format!("X={}", "A".repeat(40_000)));
        assert_eq!(k.exec_command("echo hi > $X$X").exit_code, 137);
    }

    /// A redirect is applied or refused, never dropped or misread as an argument.
    #[test]
    fn unsupported_redirects_are_errors() {
        let mut k = GlassKernel::new(24);
        for cmd in [
            "echo hi 2>e.txt",
            "echo hi 1>>e.txt",
            "cat 0<e.txt",
            "echo hi 2> e.txt",
        ] {
            let out = k.exec_command(cmd);
            assert_eq!((out.exit_code, out.stdout.as_str()), (2, ""), "{cmd}");
            assert!(
                out.stderr.contains("file descriptor"),
                "{cmd}: {}",
                out.stderr
            );
            assert_eq!(k.exec_command("cat e.txt").exit_code, 1, "{cmd}");
        }
        let out = k.exec_command("echo hi > m.txt | cat");
        assert_eq!(out.exit_code, 2);
        assert!(out.stderr.contains("last command"), "{}", out.stderr);
        // Digits that are not a file descriptor stay arguments.
        for (cmd, want) in [
            ("echo 2 >n.txt", "2\n"),
            ("echo a2>n.txt", "a2\n"),
            ("echo \"2\">n.txt", "2\n"),
            ("> n.txt", ""),
        ] {
            assert_eq!(k.exec_command(cmd).exit_code, 0, "{cmd}");
            assert_eq!(k.exec_command("cat n.txt").stdout, want, "{cmd}");
        }
    }

    /// What each command prints in a fresh kernel is what its case says.
    fn check(cases: &[(&str, &str)]) {
        for &(cmd, want) in cases {
            let mut k = GlassKernel::new(30);
            let _ = k
                .vfs
                .write_file("/home/user/d", b"one\ntwo\nthree\n", false);
            let _ = k.vfs.write_file("/home/user/raw", b"x\ny", false);
            let out = k.exec_command(cmd);
            assert_eq!(
                (out.stdout.as_str(), out.stderr.as_str()),
                (want, ""),
                "{cmd}"
            );
        }
    }

    #[test]
    fn functions_take_part_in_pipelines_and_redirects() {
        check(&[
            ("f() { echo hi; }; f | cat > out; cat out", "hi\n"),
            ("f() { cat /home/user/d; }; f | wc -l", "3\n"),
            ("f() { cat; }; f < d", "one\ntwo\nthree\n"),
            ("f() { head -n 1; }; f < d > out; cat out", "one\n"),
            ("f() { grep t; }; cat d | f | wc -l", "2\n"),
            ("f() { grep t; }; g() { wc -l; }; cat d | f | g", "2\n"),
            ("f() { echo x; }; echo a | f", "x\n"),
            (
                "g() { echo in | f; cat; }; f() { cat; }; g < d",
                "in\none\ntwo\nthree\n",
            ),
            ("f() { echo ${USER}; }; f", "sovereign\n"),
        ]);
    }

    #[test]
    fn filters_read_stdin_pipes_and_files() {
        let mut cases = Vec::new();
        let filters = [
            ("cat", "one\ntwo\nthree\n"),
            ("grep t", "two\nthree\n"),
            ("head -n 2", "one\ntwo\n"),
            ("tail -n1", "three\n"),
            ("wc", "3 3 14\n"),
            ("wc -l", "3\n"),
        ];
        for (filter, want) in filters {
            cases.push((format!("{filter} < d"), want));
            cases.push((format!("cat d | {filter}"), want));
            cases.push((format!("{filter} d"), want));
            cases.push((format!("cat < d | {filter}"), want));
        }
        for (cmd, want) in [
            ("cat raw | head", "x\ny"),
            ("tail -n 1 raw", "y"),
            ("cat d raw", "one\ntwo\nthree\nx\ny"),
        ] {
            cases.push((cmd.to_string(), want));
        }
        let cases: Vec<_> = cases.iter().map(|(c, w)| (c.as_str(), *w)).collect();
        check(&cases);
    }

    /// A filter whose output is larger than a pipe waits for room instead of dropping it.
    #[test]
    fn filter_output_larger_than_a_pipe_is_kept() {
        let mut k = lines6k_kernel();
        for (cmd, want) in [
            ("cat /tmp/lines6k.txt | tail -n 300 | wc -l", "299\n"),
            ("cat /tmp/lines6k.txt | cat | grep line | wc -l", "301\n"),
            (
                "cat /tmp/lines6k.txt | tail -n 300 | head -n 1 | wc -l",
                "1\n",
            ),
        ] {
            assert_eq!(k.exec_command(cmd).stdout, want, "{cmd}");
        }
        let long = "z".repeat(9000);
        let _ = k.vfs.write_file("/tmp/long", long.as_bytes(), false);
        assert_eq!(
            k.exec_command("cat /tmp/long | grep z | wc").stdout,
            "1 1 9001\n"
        );
        let huge = "y".repeat(300_000);
        let _ = k.vfs.write_file("/tmp/huge", huge.as_bytes(), false);
        let out = k.exec_command("cat /tmp/huge");
        assert_eq!(out.fault.as_deref(), Some("VmFault::StdoutLimitExceeded"));
        assert!(out.stderr.contains("StdoutLimitExceeded"));
    }

    #[test]
    fn quotes_and_backslashes_mean_what_they_do_in_posix() {
        check(&[
            ("echo hi > a\\ b; cat 'a b'", "hi\n"),
            (r"echo a\;b \$USER \\", "a;b $USER \\\n"),
            ("echo \"\\$USER \\\"q\\\" a\\nb\"", "$USER \"q\" a\\nb\n"),
            ("x=1; echo \"$x\"2 ${x}3", "12 13\n"),
            ("x='a b'; echo $x", "a b\n"),
            ("echo \"(hi)\" 'a*b?' \"~{}\"", "(hi) a*b? ~{}\n"),
            ("echo a\necho b # c\n# d\necho e", "a\nb\ne\n"),
            ("# c\necho a", "a\n"),
        ]);
        let mut k = GlassKernel::new(31);
        assert_eq!(k.exec_command("\"x=1\"").exit_code, 127);
        assert_eq!(k.exec_command("\"(echo hi)\"").exit_code, 127);
    }

    /// Whatever the shell cannot do is an error that says so; nothing runs half-understood.
    #[test]
    fn unsupported_input_is_refused() {
        for cmd in [
            "cat d | wc -l < d",
            "echo a > b > c",
            "cat < d < d",
            "X=1 echo hi",
            "echo hi &",
            "(echo hi) &",
            "f() { echo x; }; f arg",
            "f() { echo x; } > out",
            "f() { echo x; } | cat",
            "a;f() { echo x; }",
            "echo 'open",
            "echo \"open",
            "echo open\\",
            "(echo open",
            "echo (hi)",
            "echo hi)",
            "echo a(b",
            "echo $(pwd)",
            "echo `pwd`",
            "echo \"`pwd`\"",
            "echo $",
            "echo $?",
            "echo $1",
            "echo \"$@\"",
            "echo ${x:-y}",
            "echo ${x",
            "echo *",
            "ls d?",
            "echo [ab]",
            "echo {a,b}",
            "echo ~",
            "echo a\u{1}b",
            "echo a &&",
            "echo a ||",
            "echo a && ; echo b",
            "head -n bad d",
            "head -n",
            "tail -nx d",
            "head -5 d",
            "wc -w d",
            "wc d d",
            "cat -n d",
            "grep",
            "grep -v one d",
            "grep one d d",
            "grep '^one' d",
            "head missing",
            "ls -l",
            "ls / /tmp",
            "cd / /tmp",
            "pwd x",
            "ps aux",
            "free -h",
            "help me",
            "mkdir",
            "mkdir -p a/b",
            "touch -c x",
            "rm -rf d",
            "kill",
            "kill 2 3",
            "kill -STOP 2",
            "dd bs=1M",
            "dd count=x",
            "dd if=d",
            "dd of=d/x",
            "dd conv=sync",
            "echo a | dd of=x",
            "dd < d",
            "echo -n hi",
            "f() { cat; }; f < missing",
            "x=1 < missing",
            "cat < missing | wc",
        ] {
            let mut k = GlassKernel::new(32);
            let _ = k.vfs.write_file("/home/user/d", b"one\n", false);
            let out = k.exec_command(cmd);
            assert_ne!(out.exit_code, 0, "{cmd}");
            assert_eq!(
                (out.stdout.as_str(), out.stderr.is_empty()),
                ("", false),
                "{cmd}"
            );
        }
        // What looks like a loop but is not one does not run forever.
        for cmd in ["while true; do echo done", "while true; dofoo; done"] {
            assert!(parse_line(cmd).is_ok_and(|s| !matches!(s, Some(Stmt::WhileTrue(_)))));
        }
        let mut k = GlassKernel::new(33);
        let pid = k.next_pid;
        let _ = k.exec_command("(echo x)");
        assert_eq!(k.exec_command(&format!("kill -9 {pid}")).exit_code, 0);
    }
}
