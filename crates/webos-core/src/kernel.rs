//! Deterministic Glass Kernel micro-kernel, cooperative micro-tick pipeline scheduler,
//! cgroup/reaper watchdog, POSIX-subset builtins, and `SimProduct` + `CommandCap`.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;

use sim_contract_core::{
    sha256, CheckResult, CommandCap, CommandOutput, ContractError, ControlSpec, ProductMeta,
    SimProduct, SimStateV1,
};

use crate::parser::{parse_line, push_char, ChainOp, Pipeline, SimpleCommand, Stmt, BACKGROUND};
use crate::vfs::{PageCache, Vfs, VfsError, ZramSlab, MAX_INODES, MAX_VFS_BYTES};

pub const MAX_GAS_PER_CMD: u32 = 200_000;
pub const MAX_PROCS: usize = 64;
pub const MAX_CALL_DEPTH: usize = 32;
pub const MAX_OPEN_FDS: usize = 128;
pub const PIPE_CAP: usize = 4096;
pub const MAX_ENV_BYTES: usize = 64 * 1024;
pub const MAX_STDOUT_BYTES: usize = 256 * 1024;

/// Deterministic VM fault emitted when any hard resource ceiling or deadlock triggers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VmFault {
    GasExhausted,
    DeadlockDetected,
    ProcLimitExceeded,
    CallDepthExceeded,
    FdLimitExceeded,
    OutOfMemory,
    OutOfSpace,
    StdoutLimitExceeded,
    SigPipe,
}

impl fmt::Display for VmFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "VmFault::{self:?}")
    }
}

/// Process lifecycle state inside the Glass Kernel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcState {
    Running,
    BlockedRead(u32),
    BlockedWrite(u32),
    Zombie(i32),
    Killed,
    Exited(i32),
}

/// Deterministic process control block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub state: ProcState,
    pub open_fds: usize,
    pub signal: Option<String>,
}

/// Bounded 4 KB pipe ring-buffer connecting cooperative pipeline stages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PipeRing {
    pub id: u32,
    pub buf: VecDeque<u8>,
    pub cap: usize,
    pub readers: u32,
    pub writers: u32,
    pub total_bytes_passed: u64,
    pub sigpipe_delivered: bool,
}

impl PipeRing {
    #[must_use]
    pub fn new(id: u32) -> Self {
        Self {
            id,
            buf: VecDeque::with_capacity(256),
            cap: PIPE_CAP,
            readers: 1,
            writers: 1,
            total_bytes_passed: 0,
            sigpipe_delivered: false,
        }
    }

    #[must_use]
    pub fn fill_ratio(&self) -> f64 {
        self.buf.len() as f64 / self.cap as f64
    }
}

/// Deterministic cgroup v2 resource controller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CgroupLimits {
    pub pids_max: usize,
    pub mem_max_bytes: usize,
    pub mem_current_bytes: usize,
    pub oom_kills: u32,
    pub pids_rejections: u32,
}

impl Default for CgroupLimits {
    fn default() -> Self {
        Self {
            pids_max: MAX_PROCS,
            mem_max_bytes: MAX_VFS_BYTES,
            mem_current_bytes: 0,
            oom_kills: 0,
            pids_rejections: 0,
        }
    }
}

/// Reaper watchdog tracking zombie harvesting & fork-storm interventions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReaperWatchdog {
    pub reaped_zombies: u32,
    pub watchdog_triggers: u32,
    pub last_event: Option<String>,
}

/// Telemetry for a single active process in the Pixar Glass Kernel cutaway.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PidTelemetry {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub state: ProcState,
}

/// Telemetry for a glass pipe ring-buffer.
#[derive(Clone, Debug, PartialEq)]
pub struct PipeTelemetry {
    pub id: u32,
    pub fill_ratio: f64,
    pub total_bytes_passed: u64,
    pub sigpipe_delivered: bool,
}

/// Pixar Glass Kernel telemetry snapshot rendered at 60 fps.
#[derive(Clone, Debug, PartialEq)]
pub struct KernelSnapshot {
    pub sim_tick: u64,
    pub active_pids: Vec<PidTelemetry>,
    pub pipe_fills: Vec<PipeTelemetry>,
    pub page_cache_hit_ratio: f64,
    pub zram_compression_ratio: f64,
    pub cgroup_mem_ratio: f64,
    pub oom_kills: u32,
    pub reaped_zombies: u32,
    pub last_signal: Option<String>,
    pub last_fault: Option<VmFault>,
}

/// Complete deterministic Glass Kernel micro-kernel (`BTreeMap`-only, zero OS deps).
#[derive(Clone, Debug)]
pub struct GlassKernel {
    pub seed: u64,
    pub sim_tick: u64,
    pub cwd: String,
    pub vfs: Vfs,
    pub procs: BTreeMap<u32, Process>,
    pub next_pid: u32,
    pub pipes: BTreeMap<u32, PipeRing>,
    pub next_pipe_id: u32,
    pub cgroup: CgroupLimits,
    pub page_cache: PageCache,
    pub zram: ZramSlab,
    pub env: BTreeMap<String, String>,
    pub env_bytes: usize,
    pub functions: BTreeMap<String, String>,
    pub reaper: ReaperWatchdog,
    pub last_signal: Option<String>,
    pub last_fault: Option<VmFault>,
    pub last_exit_code: i32,
    pub terminal_log: Vec<String>,
    pub max_gas: u32,
}

impl Default for GlassKernel {
    fn default() -> Self {
        Self::new(42)
    }
}

struct ExecCtx {
    gas: u32,
    max_gas: u32,
    depth: usize,
    stdout: String,
    stderr: String,
    fault: Option<VmFault>,
    /// What the running function reads, until a command in it takes it.
    stdin: Option<Vec<u8>>,
}

impl ExecCtx {
    fn new(max_gas: u32) -> Self {
        Self {
            gas: 0,
            max_gas,
            depth: 0,
            stdout: String::new(),
            stderr: String::new(),
            fault: None,
            stdin: None,
        }
    }

    fn charge_gas(&mut self, amount: u32) -> Result<(), VmFault> {
        self.gas = self.gas.saturating_add(amount);
        if self.gas > self.max_gas {
            self.fault = Some(VmFault::GasExhausted);
            Err(VmFault::GasExhausted)
        } else {
            Ok(())
        }
    }

    fn push_stdout(&mut self, s: &str) -> Result<(), VmFault> {
        if self.stdout.len().saturating_add(s.len()) > MAX_STDOUT_BYTES {
            self.fault = Some(VmFault::StdoutLimitExceeded);
            return Err(VmFault::StdoutLimitExceeded);
        }
        self.stdout.push_str(s);
        Ok(())
    }

    /// Report why a command cannot run as typed.
    /// Make `input`, when there is one, what commands read, and give back what they read before.
    fn swap_stdin(&mut self, input: Option<Vec<u8>>) -> Option<Option<Vec<u8>>> {
        input.map(|input| self.stdin.replace(input))
    }

    fn restore_stdin(&mut self, outer: Option<Option<Vec<u8>>>) {
        if let Some(outer) = outer {
            self.stdin = outer;
        }
    }

    /// Say why a built-in failed.
    fn fail(&mut self, cmd: &str, arg: &str, why: &str) -> (Vec<u8>, i32) {
        self.stderr.push_str(&format!("{cmd}: {arg}: {why}\n"));
        (Vec::new(), 1)
    }

    fn refuse(&mut self, why: &str) -> i32 {
        self.stderr.push_str(why);
        self.stderr.push('\n');
        2
    }
}

enum FilterKind {
    Cat,
    Grep { pattern: String, line_buf: Vec<u8> },
    Head { limit: usize, line_buf: Vec<u8> },
    Tail { limit: usize, line_buf: Vec<u8> },
    Wc(WordCount),
}

#[derive(Default)]
struct WordCount {
    lines_only: bool,
    lines: usize,
    words: usize,
    bytes: usize,
    in_word: bool,
}

enum StageKind {
    Yes {
        text: String,
    },
    Buffer {
        data: Vec<u8>,
        offset: usize,
        exit_code: i32,
    },
    Filter(FilterKind),
    DeadlockWait,
}

impl StageKind {
    fn buffer((data, exit_code): (Vec<u8>, i32)) -> Self {
        Self::Buffer {
            data,
            offset: 0,
            exit_code,
        }
    }
}

struct CoopStage {
    pid: u32,
    in_pipe: Option<u32>,
    out_pipe: Option<u32>,
    stdin_buf: VecDeque<u8>,
    kind: StageKind,
    /// Filter output the pipe has had no room for yet.
    pending: Vec<u8>,
    /// Whether the filter ends once `pending` is out.
    closing: bool,
    done: bool,
    exit_code: i32,
}

/// The expanded words of a pipeline's commands, with the commands.
type Stages<'a> = [(Vec<String>, &'a SimpleCommand)];

impl GlassKernel {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut procs = BTreeMap::new();
        procs.insert(
            1,
            Process {
                pid: 1,
                ppid: 0,
                name: "init".to_string(),
                state: ProcState::Running,
                open_fds: 3,
                signal: None,
            },
        );
        let mut env = BTreeMap::new();
        env.insert("HOME".to_string(), "/home/user".to_string());
        env.insert("PATH".to_string(), "/bin:/usr/bin".to_string());
        env.insert("USER".to_string(), "sovereign".to_string());
        let env_bytes: usize = env.iter().map(|(k, v)| k.len() + v.len()).sum();

        let vfs = Vfs::new_seeded();
        let mem_current = vfs.used_bytes + env_bytes;

        Self {
            seed,
            sim_tick: 0,
            cwd: "/home/user".to_string(),
            vfs,
            procs,
            next_pid: 2,
            pipes: BTreeMap::new(),
            next_pipe_id: 1,
            cgroup: CgroupLimits {
                mem_current_bytes: mem_current,
                ..CgroupLimits::default()
            },
            page_cache: PageCache::default(),
            zram: ZramSlab::default(),
            env,
            env_bytes,
            functions: BTreeMap::new(),
            reaper: ReaperWatchdog::default(),
            last_signal: None,
            last_fault: None,
            last_exit_code: 0,
            terminal_log: vec!["Glass Kernel ready. Type `help`.".to_string()],
            max_gas: MAX_GAS_PER_CMD,
        }
    }

    #[must_use]
    pub fn snapshot(&self) -> KernelSnapshot {
        let active_pids = self
            .procs
            .values()
            .map(|p| PidTelemetry {
                pid: p.pid,
                ppid: p.ppid,
                name: p.name.clone(),
                state: p.state,
            })
            .collect();
        let pipe_fills = self
            .pipes
            .values()
            .map(|p| PipeTelemetry {
                id: p.id,
                fill_ratio: p.fill_ratio(),
                total_bytes_passed: p.total_bytes_passed,
                sigpipe_delivered: p.sigpipe_delivered,
            })
            .collect();
        KernelSnapshot {
            sim_tick: self.sim_tick,
            active_pids,
            pipe_fills,
            page_cache_hit_ratio: self.page_cache.hit_ratio(),
            zram_compression_ratio: self.zram.compression_ratio(),
            cgroup_mem_ratio: self.cgroup.mem_current_bytes as f64
                / self.cgroup.mem_max_bytes.max(1) as f64,
            oom_kills: self.cgroup.oom_kills,
            reaped_zombies: self.reaper.reaped_zombies,
            last_signal: self.last_signal.clone(),
            last_fault: self.last_fault,
        }
    }

    /// Execute a POSIX-subset command line inside the metered Glass Kernel sandbox.
    pub fn run_command(&mut self, line: &str) -> CommandOutput {
        self.sim_tick += 1;
        self.last_fault = None;
        let mut ctx = ExecCtx::new(self.max_gas);

        let exit_code = match parse_line(line) {
            Ok(None) => 0,
            Ok(Some(stmt)) => self.eval_stmt(&stmt, &mut ctx),
            Err(msg) => {
                ctx.stderr.push_str(&msg);
                ctx.stderr.push('\n');
                2
            }
        };

        self.last_exit_code = exit_code;
        self.last_fault = ctx.fault;
        self.cgroup.mem_current_bytes = self.vfs.used_bytes + self.env_bytes;

        let out = CommandOutput {
            exit_code,
            stdout: ctx.stdout,
            stderr: ctx.stderr,
            gas_used: ctx.gas,
            fault: ctx.fault.map(|f| f.to_string()),
        };
        self.log_command(line, &out);
        out
    }

    /// Append a command and its output to the 64-line terminal log.
    fn log_command(&mut self, line: &str, out: &CommandOutput) {
        self.terminal_log.push(format!("$ {line}"));
        for l in out.stdout.lines().take(16) {
            self.terminal_log.push(l.to_string());
        }
        if !out.stderr.is_empty() {
            self.terminal_log.push(out.stderr.trim_end().to_string());
        }
        let drain = self.terminal_log.len().saturating_sub(64);
        self.terminal_log.drain(0..drain);
    }

    /// Explicitly construct a cyclic two-process blocked pipe pair and prove
    /// the cooperative scheduler detects `VmFault::DeadlockDetected`.
    pub fn simulate_pipe_deadlock(&mut self) -> CommandOutput {
        let mut ctx = ExecCtx::new(self.max_gas);
        let p1 = self.alloc_pipe();
        let p2 = self.alloc_pipe();
        let (pid_a, pid_b) = match (
            self.spawn_proc(1, "deadlock_a", 2),
            self.spawn_proc(1, "deadlock_b", 2),
        ) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(f), _) | (_, Err(f)) => {
                ctx.fault = Some(f);
                return CommandOutput {
                    exit_code: 124,
                    stdout: String::new(),
                    stderr: format!("{f}\n"),
                    gas_used: ctx.gas,
                    fault: Some(f.to_string()),
                };
            }
        };
        let mut stages = vec![
            CoopStage {
                pid: pid_a,
                in_pipe: Some(p1),
                out_pipe: Some(p2),
                stdin_buf: VecDeque::new(),
                kind: StageKind::DeadlockWait,
                pending: Vec::new(),
                closing: false,
                done: false,
                exit_code: 0,
            },
            CoopStage {
                pid: pid_b,
                in_pipe: Some(p2),
                out_pipe: Some(p1),
                stdin_buf: VecDeque::new(),
                kind: StageKind::DeadlockWait,
                pending: Vec::new(),
                closing: false,
                done: false,
                exit_code: 0,
            },
        ];
        let mut final_out = Vec::new();
        let code = self.run_coop_stages(&mut stages, &mut final_out, &mut ctx);
        self.last_fault = ctx.fault;
        CommandOutput {
            exit_code: code,
            stdout: ctx.stdout,
            stderr: ctx.stderr,
            gas_used: ctx.gas,
            fault: ctx.fault.map(|f| f.to_string()),
        }
    }

    fn open_fd_count(&self) -> usize {
        self.procs
            .values()
            .filter(|p| !matches!(p.state, ProcState::Exited(_) | ProcState::Killed))
            .map(|p| p.open_fds)
            .sum()
    }

    fn active_proc_count(&self) -> usize {
        self.procs
            .values()
            .filter(|p| !matches!(p.state, ProcState::Exited(_) | ProcState::Killed))
            .count()
    }

    fn spawn_proc(&mut self, ppid: u32, name: &str, fds: usize) -> Result<u32, VmFault> {
        let active = self.active_proc_count();
        if active >= MAX_PROCS || active >= self.cgroup.pids_max {
            self.cgroup.pids_rejections += 1;
            self.trigger_reaper("EAGAIN: cgroup pids.max reached");
            return Err(VmFault::ProcLimitExceeded);
        }
        if self.open_fd_count() + fds > MAX_OPEN_FDS {
            return Err(VmFault::FdLimitExceeded);
        }
        let pid = self.next_pid;
        self.next_pid += 1;
        self.procs.insert(
            pid,
            Process {
                pid,
                ppid,
                name: name.to_string(),
                state: ProcState::Running,
                open_fds: fds,
                signal: None,
            },
        );
        Ok(pid)
    }

    fn alloc_pipe(&mut self) -> u32 {
        let id = self.next_pipe_id;
        self.next_pipe_id += 1;
        self.pipes.insert(id, PipeRing::new(id));
        id
    }

    fn trigger_reaper(&mut self, reason: &str) {
        self.reaper.watchdog_triggers += 1;
        self.reaper.last_event = Some(reason.to_string());
        let zombie_pids: Vec<u32> = self
            .procs
            .iter()
            .filter_map(|(&pid, p)| matches!(p.state, ProcState::Zombie(_)).then_some(pid))
            .collect();
        for pid in zombie_pids {
            let p = self.procs.get_mut(&pid).expect("zombie pid");
            p.state = ProcState::Exited(0);
            p.open_fds = 0;
            self.reaper.reaped_zombies += 1;
        }
    }

    fn eval_while_true(&mut self, body: &[Stmt], ctx: &mut ExecCtx) -> i32 {
        loop {
            if ctx.charge_gas(1).is_err() {
                ctx.stderr.push_str("VmFault::GasExhausted\n");
                return 124;
            }
            for s in body {
                let _ = self.eval_stmt(s, ctx);
                if ctx.fault.is_some() {
                    return 124;
                }
            }
        }
    }

    fn eval_chain(&mut self, items: &[(Option<ChainOp>, Stmt)], ctx: &mut ExecCtx) -> i32 {
        let mut status = 0;
        for (op, s) in items {
            let should_run = match op {
                None | Some(ChainOp::Seq) => true,
                Some(ChainOp::And) => status == 0,
                Some(ChainOp::Or) => status != 0,
            };
            if should_run {
                status = self.eval_stmt(s, ctx);
                if ctx.fault.is_some() {
                    return status;
                }
            }
        }
        status
    }

    fn eval_stmt(&mut self, stmt: &Stmt, ctx: &mut ExecCtx) -> i32 {
        if ctx.charge_gas(1).is_err() {
            ctx.stderr.push_str("VmFault::GasExhausted\n");
            return 124;
        }
        match stmt {
            Stmt::FuncDef { name, body } => {
                self.functions.insert(name.clone(), body.clone());
                0
            }
            Stmt::WhileTrue(body) => self.eval_while_true(body, ctx),
            Stmt::Chain(items) => self.eval_chain(items, ctx),
            Stmt::Pipeline(pipe) => self.eval_pipeline(pipe, ctx),
        }
    }

    fn append_env_var(&mut self, out: &mut String, var_name: &str) -> Result<(), VmFault> {
        if let Some(val) = self.env.get(var_name) {
            if out.len().saturating_add(val.len()) > MAX_ENV_BYTES {
                self.cgroup.oom_kills += 1;
                self.last_signal = Some("SIGKILL (OOMKill: env expansion)".to_string());
                return Err(VmFault::OutOfMemory);
            }
            out.push_str(val);
        }
        Ok(())
    }

    fn expand_word(&mut self, raw: &str) -> Result<String, VmFault> {
        let mut out = String::new();
        let bytes = raw.as_bytes();
        let mut i = 0;
        let mut single_quoted = false;
        while i < bytes.len() {
            if bytes[i] == 1 {
                single_quoted = !single_quoted;
                i += 1;
            } else if !single_quoted && bytes[i] == b'$' {
                // The parser writes every variable as `${NAME}`.
                let end = raw[i..].find('}').map_or(raw.len(), |len| i + len);
                self.append_env_var(&mut out, &raw[(i + 2).min(end)..end])?;
                i = end + 1;
            } else {
                if out.len() + 1 > MAX_ENV_BYTES {
                    self.cgroup.oom_kills += 1;
                    return Err(VmFault::OutOfMemory);
                }
                push_char(raw, &mut i, &mut out);
            }
        }
        Ok(out)
    }

    fn set_env(&mut self, key: String, val: String) -> Result<(), VmFault> {
        let old_len = self.env.get(&key).map_or(0, |v| key.len() + v.len());
        let new_len = key.len() + val.len();
        let next_total = self
            .env_bytes
            .saturating_sub(old_len)
            .saturating_add(new_len);
        if next_total > MAX_ENV_BYTES {
            self.cgroup.oom_kills += 1;
            self.last_signal = Some("SIGKILL (OOMKill: env quota)".to_string());
            return Err(VmFault::OutOfMemory);
        }
        self.env.insert(key, val);
        self.env_bytes = next_total;
        Ok(())
    }

    fn eval_assignments(&mut self, assigns: &[(String, String)], ctx: &mut ExecCtx) -> i32 {
        for (k, raw_v) in assigns {
            let val = match self.expand_word(raw_v) {
                Ok(v) => v,
                Err(f) => {
                    ctx.fault = Some(f);
                    ctx.stderr
                        .push_str("ENOMEM: env expansion exceeded (OOMKill)\n");
                    return 137;
                }
            };
            if let Err(f) = self.set_env(k.clone(), val) {
                ctx.fault = Some(f);
                ctx.stderr
                    .push_str("ENOMEM: env limit exceeded (OOMKill)\n");
                return 137;
            }
        }
        0
    }

    fn expand_pipeline_stages<'a>(
        &mut self,
        stages: &'a [SimpleCommand],
    ) -> Result<Vec<(Vec<String>, &'a SimpleCommand)>, VmFault> {
        let mut expanded = Vec::with_capacity(stages.len());
        for stage in stages {
            let mut words = Vec::with_capacity(stage.words.len());
            for raw in &stage.words {
                words.push(self.expand_word(raw)?);
            }
            expanded.push((words, stage));
        }
        Ok(expanded)
    }

    /// Run a subshell, assignments, or redirections on their own.
    fn eval_wordless(&mut self, cmd: &SimpleCommand, ctx: &mut ExecCtx) -> i32 {
        let mark = ctx.stdout.len();
        let rc = match (&cmd.subshell_body, self.load_stdin_redir(cmd, ctx)) {
            (_, Err(rc)) => return rc,
            (Some(body), _) => self.eval_subshell(body, ctx),
            _ => self.eval_assignments(&cmd.assigns, ctx),
        };
        self.redirect_since(mark, cmd, rc, ctx)
    }

    fn is_function(&self, words: &[String]) -> bool {
        words
            .first()
            .is_some_and(|name| self.functions.contains_key(name))
    }

    fn ignores_background(&self, pipe: &Pipeline, stages: &Stages) -> bool {
        pipe.background && !stages.iter().any(|(words, _)| self.is_function(words))
    }

    fn eval_function_stage(
        &mut self,
        words: &[String],
        cmd: &SimpleCommand,
        background: bool,
        ctx: &mut ExecCtx,
    ) -> i32 {
        let name = &words[0];
        if words.len() > 1 {
            return ctx.refuse(&format!("{name}: functions take no arguments"));
        }
        let input = match self.load_stdin_redir(cmd, ctx) {
            Ok(input) => input,
            Err(rc) => return rc,
        };
        let body = self.functions[name].clone();
        let mark = ctx.stdout.len();
        let outer = ctx.swap_stdin(input);
        let rc = self.eval_function_call(name, &body, background, ctx);
        ctx.restore_stdin(outer);
        self.redirect_since(mark, cmd, rc, ctx)
    }

    /// Send what a subshell or function printed after `mark` to the file `cmd` redirects to.
    fn redirect_since(
        &mut self,
        mark: usize,
        cmd: &SimpleCommand,
        rc: i32,
        ctx: &mut ExecCtx,
    ) -> i32 {
        if cmd.redir.stdout_file.is_none() {
            return rc;
        }
        let out = ctx.stdout.split_off(mark);
        self.flush_pipeline_output(cmd.redir.stdout_file.as_ref(), out.as_bytes(), rc, ctx)
    }

    /// Run a pipeline in parts, each a function or the commands up to the next one: a part
    /// reads what the one before it printed.
    fn eval_stages(&mut self, stages: &Stages, background: bool, ctx: &mut ExecCtx) -> i32 {
        let mut rest = stages;
        let mut input = None;
        loop {
            let mark = ctx.stdout.len();
            let (part, after) = rest.split_at(self.part_len(rest));
            let outer = ctx.swap_stdin(input.take());
            let rc = match part {
                [(words, cmd)] if self.is_function(words) => {
                    self.eval_function_stage(words, cmd, background, ctx)
                }
                _ => self.run_cooperative_pipeline(part, ctx),
            };
            ctx.restore_stdin(outer);
            if after.is_empty() || ctx.fault.is_some() {
                return rc;
            }
            input = Some(ctx.stdout.split_off(mark).into_bytes());
            rest = after;
        }
    }

    fn part_len(&self, stages: &Stages) -> usize {
        let commands = stages
            .iter()
            .take_while(|(words, _)| !self.is_function(words));
        commands.count().max(1)
    }

    /// Expand every redirect target of `pipe`, before any of its commands run.
    fn expand_redirects(&mut self, pipe: &mut Pipeline, ctx: &mut ExecCtx) -> Result<(), i32> {
        for stage in &mut pipe.stages {
            let out = stage.redir.stdout_file.as_mut().map(|(target, _)| target);
            for target in stage.redir.stdin_file.iter_mut().chain(out) {
                *target = self.expand_redirect(target, ctx)?;
            }
        }
        Ok(())
    }

    fn expand_redirect(&mut self, raw: &str, ctx: &mut ExecCtx) -> Result<String, i32> {
        match self.expand_word(raw) {
            Ok(target) if target.is_empty() => {
                ctx.stderr.push_str("empty redirect target\n");
                Err(1)
            }
            Ok(target) => Ok(target),
            Err(f) => {
                ctx.fault = Some(f);
                ctx.stderr.push_str("ENOMEM\n");
                Err(137)
            }
        }
    }

    fn eval_pipeline(&mut self, pipe: &Pipeline, ctx: &mut ExecCtx) -> i32 {
        let mut pipe = pipe.clone();
        match self.expand_redirects(&mut pipe, ctx) {
            Ok(()) => self.eval_expanded_pipeline(&pipe, ctx),
            Err(rc) => rc,
        }
    }

    fn eval_expanded_pipeline(&mut self, pipe: &Pipeline, ctx: &mut ExecCtx) -> i32 {
        let stages = match self.expand_pipeline_stages(&pipe.stages) {
            Ok(v) => v,
            Err(f) => {
                ctx.fault = Some(f);
                ctx.stderr.push_str("ENOMEM\n");
                return 137;
            }
        };
        if self.ignores_background(pipe, &stages) {
            return ctx.refuse(BACKGROUND);
        }
        self.eval_commands(&stages, pipe.background, ctx)
    }

    fn eval_commands(&mut self, stages: &Stages, background: bool, ctx: &mut ExecCtx) -> i32 {
        match stages {
            [(words, cmd)] if words.is_empty() => self.eval_wordless(cmd, ctx),
            _ => self.eval_stages(stages, background, ctx),
        }
    }

    fn eval_subshell(&mut self, body: &str, ctx: &mut ExecCtx) -> i32 {
        if ctx.depth >= MAX_CALL_DEPTH {
            ctx.fault = Some(VmFault::CallDepthExceeded);
            self.trigger_reaper("call depth exceeded");
            ctx.stderr.push_str("EAGAIN: max call depth reached\n");
            return 126;
        }
        let pid = match self.spawn_proc(1, "subshell", 2) {
            Ok(p) => p,
            Err(f) => {
                ctx.fault = Some(f);
                ctx.stderr.push_str("EAGAIN: cgroup pids.max exceeded\n");
                return 126;
            }
        };
        ctx.depth += 1;
        let rc = match parse_line(body) {
            Ok(Some(stmt)) => self.eval_stmt(&stmt, ctx),
            Ok(None) => 0,
            Err(e) => {
                ctx.stderr.push_str(&e);
                2
            }
        };
        ctx.depth -= 1;
        self.procs.get_mut(&pid).expect("subshell pid").state = ProcState::Zombie(rc);
        rc
    }

    fn eval_function_call(
        &mut self,
        name: &str,
        body: &str,
        background: bool,
        ctx: &mut ExecCtx,
    ) -> i32 {
        if ctx.depth >= MAX_CALL_DEPTH {
            ctx.fault = Some(VmFault::CallDepthExceeded);
            self.cgroup.pids_rejections += 1;
            self.trigger_reaper("fork-bomb call depth tripped reaper watchdog");
            ctx.stderr.push_str("EAGAIN: fork depth limit exceeded\n");
            return 126;
        }
        let pid = match self.spawn_proc(1, name, 2) {
            Ok(p) => p,
            Err(f) => {
                ctx.fault = Some(f);
                ctx.stderr.push_str("EAGAIN: cgroup pids.max reached\n");
                return 126;
            }
        };
        ctx.depth += 1;
        let rc = self.eval_function_body(body, ctx);
        ctx.depth -= 1;
        let p = self.procs.get_mut(&pid).expect("fn pid");
        p.state = if background {
            ProcState::Zombie(rc)
        } else {
            p.open_fds = 0;
            ProcState::Exited(rc)
        };
        rc
    }

    fn eval_function_body(&mut self, body: &str, ctx: &mut ExecCtx) -> i32 {
        match parse_line(body) {
            Ok(Some(stmt)) => self.eval_stmt(&stmt, ctx),
            Ok(None) => 0,
            Err(e) => {
                ctx.stderr.push_str(&e);
                2
            }
        }
    }

    /// Read the file `cmd` takes its input from, if it names one.
    fn load_stdin_redir(
        &mut self,
        cmd: &SimpleCommand,
        ctx: &mut ExecCtx,
    ) -> Result<Option<Vec<u8>>, i32> {
        let Some(in_file) = &cmd.redir.stdin_file else {
            return Ok(None);
        };
        let abs = Vfs::resolve_path(&self.cwd, in_file);
        match self.vfs.read_file(&abs) {
            Ok(bytes) => {
                let copy = bytes.to_vec();
                self.page_cache.record_read(&abs, copy.len());
                Ok(Some(copy))
            }
            Err(_) => {
                ctx.stderr.push_str(&format!("no such file: {in_file}\n"));
                Err(1)
            }
        }
    }

    fn flush_pipeline_output(
        &mut self,
        stdout_redir: Option<&(String, bool)>,
        final_out: &[u8],
        exit_code: i32,
        ctx: &mut ExecCtx,
    ) -> i32 {
        if let Some((target, append)) = stdout_redir {
            let abs = Vfs::resolve_path(&self.cwd, target);
            return match self.vfs.write_file(&abs, final_out, *append) {
                Ok(()) => {
                    self.zram.ingest_page(final_out);
                    exit_code
                }
                Err(VfsError::NoSpace) => {
                    self.cgroup.oom_kills += 1;
                    ctx.fault = Some(VmFault::OutOfSpace);
                    ctx.stderr
                        .push_str("ENOSPC: VFS byte/inode limit exceeded\n");
                    1
                }
                Err(_) => {
                    ctx.stderr.push_str(&format!("cannot write: {target}\n"));
                    1
                }
            };
        }
        if !final_out.is_empty() {
            let s = String::from_utf8_lossy(final_out);
            if ctx.push_stdout(&s).is_err() {
                ctx.stderr.push_str("VmFault::StdoutLimitExceeded\n");
                return 1;
            }
        }
        exit_code
    }

    fn run_cooperative_pipeline(&mut self, stages_in: &Stages, ctx: &mut ExecCtx) -> i32 {
        let mut input = match self.load_stdin_redir(stages_in[0].1, ctx) {
            Ok(input) => input,
            Err(rc) => return rc,
        };
        let n = stages_in.len();
        let pipe_ids: Vec<u32> = (0..n.saturating_sub(1))
            .map(|_| self.alloc_pipe())
            .collect();

        let mut stages = Vec::with_capacity(n);
        for (idx, (words, _)) in stages_in.iter().enumerate() {
            let cmd_name = words.first().map_or("empty", String::as_str);
            let pid = match self.spawn_proc(1, cmd_name, 2) {
                Ok(p) => p,
                Err(f) => {
                    ctx.fault = Some(f);
                    ctx.stderr.push_str("EAGAIN: process/fd limit exceeded\n");
                    return 126;
                }
            };
            let kind = self.build_stage_kind(words, ctx);
            let stdin = if idx == 0 {
                first_stdin(&kind, input.take(), ctx)
            } else {
                None
            };
            stages.push(CoopStage {
                pid,
                in_pipe: (idx > 0).then(|| pipe_ids[idx - 1]),
                out_pipe: (idx + 1 < n).then(|| pipe_ids[idx]),
                stdin_buf: stdin.unwrap_or_default().into(),
                kind,
                pending: Vec::new(),
                closing: false,
                done: false,
                exit_code: 0,
            });
        }

        let mut final_out = Vec::new();
        let exit_code = self.run_coop_stages(&mut stages, &mut final_out, ctx);
        self.flush_pipeline_output(
            stages_in[n - 1].1.redir.stdout_file.as_ref(),
            &final_out,
            exit_code,
            ctx,
        )
    }

    fn build_cat_stage(&mut self, files: &[&str], ctx: &mut ExecCtx) -> StageKind {
        if files.is_empty() {
            return StageKind::Filter(FilterKind::Cat);
        }
        let mut buf = Vec::new();
        for a in files {
            let abs = Vfs::resolve_path(&self.cwd, a);
            match self.vfs.read_file(&abs) {
                Ok(bytes) => {
                    let len = bytes.len();
                    buf.extend_from_slice(bytes);
                    self.page_cache.record_read(&abs, len);
                    self.zram.ingest_page(bytes);
                }
                Err(_) => {
                    return StageKind::buffer(ctx.fail("cat", a, "No such file"));
                }
            }
        }
        StageKind::buffer((buf, 0))
    }

    /// Run `filter` over `file`, or leave it to read its input.
    fn build_filter_stage(
        &self,
        cmd: &str,
        mut filter: FilterKind,
        file: Option<&&str>,
        ctx: &mut ExecCtx,
    ) -> StageKind {
        let Some(file) = file else {
            return StageKind::Filter(filter);
        };
        match self.vfs.read_file(&Vfs::resolve_path(&self.cwd, file)) {
            Ok(bytes) => StageKind::buffer((apply_filter_kind(&mut filter, bytes, true).0, 0)),
            Err(_) => StageKind::buffer(ctx.fail(cmd, file, "No such file")),
        }
    }

    fn build_stage_kind(&mut self, words: &[String], ctx: &mut ExecCtx) -> StageKind {
        let cmd = words.first().map_or("", String::as_str);
        let args = words.get(1..).unwrap_or_default();

        if cmd == "yes" {
            return StageKind::Yes {
                text: yes_line(args),
            };
        }
        match Args::parse(cmd, args) {
            Ok(args) => self.build_parsed_stage(cmd, &args, ctx),
            Err(why) => {
                let rc = ctx.refuse(&format!("{cmd}: {why}"));
                StageKind::buffer((Vec::new(), rc))
            }
        }
    }

    fn build_parsed_stage(&mut self, cmd: &str, args: &Args, ctx: &mut ExecCtx) -> StageKind {
        let operands = args.operands.as_slice();
        if cmd == "cat" {
            return self.build_cat_stage(operands, ctx);
        }
        match build_filter_kind(cmd, args) {
            Some(filter) => {
                let file = operands.get(usize::from(cmd == "grep"));
                self.build_filter_stage(cmd, filter, file, ctx)
            }
            None => StageKind::buffer(self.exec_builtin(cmd, operands, ctx)),
        }
    }

    fn exec_fs_one(&mut self, cmd: &str, arg: &str, ctx: &mut ExecCtx) -> bool {
        let abs = Vfs::resolve_path(&self.cwd, arg);
        let ok = match cmd {
            "mkdir" => self.vfs.mkdir_all(&abs).is_ok(),
            "touch" => {
                self.vfs.read_file(&abs).is_ok() || self.vfs.write_file(&abs, &[], false).is_ok()
            }
            _ => self.vfs.remove(&abs).is_ok(),
        };
        if !ok {
            ctx.fail(cmd, arg, "failed");
        }
        ok
    }

    fn exec_fs_builtin(&mut self, cmd: &str, args: &[&str], ctx: &mut ExecCtx) -> (Vec<u8>, i32) {
        for a in args {
            if !self.exec_fs_one(cmd, a, ctx) {
                return (Vec::new(), 1);
            }
        }
        (Vec::new(), 0)
    }

    fn exec_kill(&mut self, args: &[&str], ctx: &mut ExecCtx) -> (Vec<u8>, i32) {
        if let Ok(pid) = args[0].parse::<u32>() {
            if pid > 1 {
                if let Some(p) = self.procs.get_mut(&pid) {
                    p.state = ProcState::Killed;
                    p.open_fds = 0;
                    p.signal = Some("SIGKILL".to_string());
                    self.last_signal = Some(format!("SIGKILL -> pid {pid}"));
                    return (Vec::new(), 0);
                }
            }
        }
        ctx.stderr.push_str("kill: invalid pid\n");
        (Vec::new(), 1)
    }

    fn exec_builtin(&mut self, cmd: &str, args: &[&str], ctx: &mut ExecCtx) -> (Vec<u8>, i32) {
        match cmd {
            "pwd" => (format!("{}\n", self.cwd).into_bytes(), 0),
            "cd" => self.exec_cd(args, ctx),
            "ls" => self.exec_ls(args, ctx),
            "ps" => self.exec_ps(),
            _ => self.exec_arg_builtin(cmd, args, ctx),
        }
    }

    fn exec_arg_builtin(&mut self, cmd: &str, args: &[&str], ctx: &mut ExecCtx) -> (Vec<u8>, i32) {
        match cmd {
            "echo" => (echo_line(args).into_bytes(), 0),
            "kill" => self.exec_kill(args, ctx),
            _ => self.exec_storage_builtin(cmd, args, ctx),
        }
    }

    fn exec_storage_builtin(
        &mut self,
        cmd: &str,
        args: &[&str],
        ctx: &mut ExecCtx,
    ) -> (Vec<u8>, i32) {
        match cmd {
            "dd" => self.exec_dd(args, ctx),
            "mkdir" | "touch" | "rm" => self.exec_fs_builtin(cmd, args, ctx),
            _ => self.exec_status_builtin(cmd, ctx),
        }
    }

    fn exec_status_builtin(&mut self, cmd: &str, ctx: &mut ExecCtx) -> (Vec<u8>, i32) {
        let text = match cmd {
            "free" => format!(
                "mem_used={}B mem_max={}B inodes={}/{} zram_ratio={:.2}x\n",
                self.vfs.used_bytes + self.env_bytes,
                self.cgroup.mem_max_bytes,
                self.vfs.inodes.len(),
                MAX_INODES,
                self.zram.compression_ratio()
            ),
            "reaper" => {
                self.trigger_reaper("manual reaper sweep");
                format!(
                    "reaper: reaped={} triggers={}\n",
                    self.reaper.reaped_zombies, self.reaper.watchdog_triggers
                )
            }
            "cgroup" => format!(
                "pids.max={} pids.rejected={} memory.current={} memory.max={} oom_kills={}\n",
                self.cgroup.pids_max,
                self.cgroup.pids_rejections,
                self.cgroup.mem_current_bytes,
                self.cgroup.mem_max_bytes,
                self.cgroup.oom_kills
            ),
            "help" => HELP_TEXT.to_string(),
            other => {
                ctx.stderr
                    .push_str(&format!("{other}: command not found\n"));
                return (Vec::new(), 127);
            }
        };
        (text.into_bytes(), 0)
    }

    fn exec_cd(&mut self, args: &[&str], ctx: &mut ExecCtx) -> (Vec<u8>, i32) {
        let home = self.env.get("HOME").map_or("/", String::as_str);
        let target = args.first().copied().unwrap_or(home);
        let abs = Vfs::resolve_path(&self.cwd, target);
        if self.vfs.is_dir(&abs) {
            self.cwd = abs;
            (Vec::new(), 0)
        } else {
            ctx.fail("cd", target, "Not a directory")
        }
    }

    fn exec_ls(&self, args: &[&str], ctx: &mut ExecCtx) -> (Vec<u8>, i32) {
        let target = args.first().copied().unwrap_or(self.cwd.as_str());
        let abs = Vfs::resolve_path(&self.cwd, target);
        match self.vfs.list_dir(&abs) {
            Ok(entries) => {
                let mut out = String::new();
                for entry in entries {
                    out += &(entry + "\n");
                }
                (out.into_bytes(), 0)
            }
            Err(_) => ctx.fail("ls", target, "No such directory"),
        }
    }

    fn exec_ps(&self) -> (Vec<u8>, i32) {
        let mut out = String::from("PID PPID STATE CMD\n");
        for p in self.procs.values() {
            out.push_str(&format!("{} {} {:?} {}\n", p.pid, p.ppid, p.state, p.name));
        }
        (out.into_bytes(), 0)
    }

    fn exec_dd(&mut self, args: &[&str], ctx: &mut ExecCtx) -> (Vec<u8>, i32) {
        if let Some(bad) = args.iter().find(|arg| !is_dd_operand(arg)) {
            let rc = ctx.refuse(&format!("dd: {bad}: not supported"));
            return (Vec::new(), rc);
        }
        let number = |key| dd_value(args, key).and_then(whole_number);
        let (bs, count) = (number("bs=").unwrap_or(512), number("count=").unwrap_or(1));
        let dest = dd_value(args, "of=").unwrap_or("/tmp/dd.out");
        // Pre-allocation accounting check BEFORE allocating a single byte!
        let total = bs.saturating_mul(count);
        let abs = Vfs::resolve_path(&self.cwd, dest);
        if total > self.cgroup.mem_max_bytes
            || self.vfs.check_write_budget(&abs, total, false).is_err()
        {
            self.cgroup.oom_kills += 1;
            self.last_signal = Some("SIGKILL (OOMKill: dd ENOSPC/ENOMEM)".to_string());
            ctx.fault = Some(VmFault::OutOfSpace);
            ctx.stderr
                .push_str("dd: ENOSPC/ENOMEM refused before allocation (cgroup OOMKill)\n");
            return (Vec::new(), 137);
        }
        let buf = vec![0u8; total];
        self.zram.ingest_page(&buf);
        if self.vfs.write_file(&abs, &buf, false).is_err() {
            return ctx.fail("dd", dest, "cannot write");
        }
        (
            format!("dd: wrote {total} bytes to {abs}\n").into_bytes(),
            0,
        )
    }

    fn abort_deadlocked(&mut self, stages: &mut [CoopStage], ctx: &mut ExecCtx) -> i32 {
        ctx.fault = Some(VmFault::DeadlockDetected);
        self.last_signal = Some("SIGABRT (DeadlockDetected)".to_string());
        ctx.stderr.push_str("VmFault::DeadlockDetected\n");
        for stage in stages.iter_mut().filter(|s| !s.done) {
            stage.done = true;
            let p = self.procs.get_mut(&stage.pid).expect("proc");
            p.state = ProcState::Killed;
            p.open_fds = 0;
        }
        124
    }

    fn run_coop_stages(
        &mut self,
        stages: &mut [CoopStage],
        final_out: &mut Vec<u8>,
        ctx: &mut ExecCtx,
    ) -> i32 {
        while !stages.iter().all(|s| s.done) {
            if ctx.charge_gas(1).is_err() {
                ctx.stderr.push_str("VmFault::GasExhausted\n");
                return 124;
            }
            let mut any_progress = false;
            for stage in stages.iter_mut().filter(|s| !s.done) {
                any_progress |= self.step_stage(stage, final_out, ctx);
            }
            if !any_progress {
                return self.abort_deadlocked(stages, ctx);
            }
        }
        stages.last().map_or(0, |s| s.exit_code)
    }

    fn write_stage_out(
        &mut self,
        pid: u32,
        out_pipe: Option<u32>,
        bytes: &[u8],
        final_out: &mut Vec<u8>,
    ) -> Result<bool, VmFault> {
        if let Some(pid_out) = out_pipe {
            let pipe = self.pipes.get_mut(&pid_out).expect("pipe");
            if pipe.readers == 0 {
                pipe.sigpipe_delivered = true;
                self.last_signal = Some("SIGPIPE".to_string());
                let p = self.procs.get_mut(&pid).expect("proc");
                p.state = ProcState::Killed;
                p.open_fds = 0;
                p.signal = Some("SIGPIPE".to_string());
                return Err(VmFault::SigPipe);
            }
            if pipe.buf.len() + bytes.len() > pipe.cap {
                self.procs.get_mut(&pid).expect("proc").state = ProcState::BlockedWrite(pid_out);
                return Ok(false);
            }
            pipe.buf.extend(bytes);
            pipe.total_bytes_passed += bytes.len() as u64;
            Ok(true)
        } else {
            if final_out.len().saturating_add(bytes.len()) > MAX_STDOUT_BYTES {
                return Err(VmFault::StdoutLimitExceeded);
            }
            final_out.extend_from_slice(bytes);
            Ok(true)
        }
    }

    fn close_stage(&mut self, stage: &mut CoopStage, exit_code: i32) {
        stage.done = true;
        stage.exit_code = exit_code;
        if let Some(in_id) = stage.in_pipe {
            let p = self.pipes.get_mut(&in_id).expect("in pipe");
            p.readers = p.readers.saturating_sub(1);
        }
        if let Some(out_id) = stage.out_pipe {
            let p = self.pipes.get_mut(&out_id).expect("out pipe");
            p.writers = p.writers.saturating_sub(1);
        }
        let p = self.procs.get_mut(&stage.pid).expect("stage pid");
        if !matches!(p.state, ProcState::Killed) {
            p.state = ProcState::Exited(exit_code);
        }
        p.open_fds = 0;
    }

    fn read_in_chunk(
        &mut self,
        pid: u32,
        in_pipe: Option<u32>,
        stdin_buf: &mut VecDeque<u8>,
        max_n: usize,
    ) -> (Vec<u8>, bool) {
        if let Some(in_id) = in_pipe {
            let pipe = self.pipes.get_mut(&in_id).expect("in pipe");
            let take = pipe.buf.len().min(max_n);
            let out: Vec<u8> = pipe.buf.drain(..take).collect();
            let eof = pipe.buf.is_empty() && pipe.writers == 0;
            if out.is_empty() && !eof {
                self.procs.get_mut(&pid).expect("proc").state = ProcState::BlockedRead(in_id);
            }
            (out, eof)
        } else {
            let take = stdin_buf.len().min(max_n);
            let out: Vec<u8> = stdin_buf.drain(..take).collect();
            (out, stdin_buf.is_empty())
        }
    }

    fn step_stage(
        &mut self,
        stage: &mut CoopStage,
        final_out: &mut Vec<u8>,
        ctx: &mut ExecCtx,
    ) -> bool {
        let pid = stage.pid;
        let in_pipe = stage.in_pipe;
        let out_pipe = stage.out_pipe;
        let outcome = match &mut stage.kind {
            StageKind::DeadlockWait => {
                let in_id = in_pipe.expect("deadlock pipe");
                self.procs.get_mut(&pid).expect("proc").state = ProcState::BlockedRead(in_id);
                (false, None)
            }
            StageKind::Yes { text } => {
                let sent = self.write_stage_out(pid, out_pipe, text.as_bytes(), final_out);
                write_outcome(sent, ctx)
            }
            StageKind::Buffer {
                data,
                offset,
                exit_code,
            } => {
                let end = (*offset + WRITE_SIZE).min(data.len());
                let slice = &data[*offset..end];
                if slice.is_empty() {
                    (true, Some(*exit_code))
                } else {
                    let sent = self.write_stage_out(pid, out_pipe, slice, final_out);
                    if sent == Ok(true) {
                        *offset = end;
                    }
                    write_outcome(sent, ctx)
                }
            }
            StageKind::Filter(_) => self.step_filter(stage, final_out, ctx),
        };
        self.settle_stage(stage, outcome)
    }

    /// Let a filter read more once its last output is out, and write some of what it has.
    fn step_filter(
        &mut self,
        stage: &mut CoopStage,
        final_out: &mut Vec<u8>,
        ctx: &mut ExecCtx,
    ) -> (bool, Option<i32>) {
        let fed = stage.pending.is_empty() && self.feed_filter(stage);
        let end = stage.pending.len().min(WRITE_SIZE);
        if end > 0 {
            let out = &stage.pending[..end];
            let sent = self.write_stage_out(stage.pid, stage.out_pipe, out, final_out);
            if sent != Ok(true) {
                let (progressed, close) = write_outcome(sent, ctx);
                return (fed || progressed, close);
            }
            stage.pending.drain(..end);
        }
        let close = stage.closing && stage.pending.is_empty();
        (fed || end > 0, close.then_some(0))
    }

    /// Read into a filter; false while its pipe is open but empty.
    fn feed_filter(&mut self, stage: &mut CoopStage) -> bool {
        let (chunk, eof) = self.read_in_chunk(stage.pid, stage.in_pipe, &mut stage.stdin_buf, 256);
        match &mut stage.kind {
            StageKind::Filter(filter) if eof || !chunk.is_empty() => {
                (stage.pending, stage.closing) = apply_filter_kind(filter, &chunk, eof);
                true
            }
            _ => false,
        }
    }

    /// Close the stage if its tick ended it; returns whether the tick progressed.
    fn settle_stage(&mut self, stage: &mut CoopStage, outcome: (bool, Option<i32>)) -> bool {
        let (progressed, close) = outcome;
        if let Some(code) = close {
            self.close_stage(stage, code);
        }
        progressed
    }
}

/// The most a stage writes in one tick.
const WRITE_SIZE: usize = 512;

/// What a pipeline's first command reads: its `<` file, or what the function around it reads.
fn first_stdin(kind: &StageKind, file: Option<Vec<u8>>, ctx: &mut ExecCtx) -> Option<Vec<u8>> {
    match kind {
        StageKind::Filter(_) => file.or_else(|| ctx.stdin.take()),
        _ => None,
    }
}

/// What a filter prints for `chunk`, and whether it is done.
fn apply_filter_kind(kind: &mut FilterKind, chunk: &[u8], eof: bool) -> (Vec<u8>, bool) {
    match kind {
        FilterKind::Cat => (chunk.to_vec(), eof),
        FilterKind::Grep { pattern, line_buf } => {
            line_buf.extend_from_slice(chunk);
            (filter_grep_chunk(pattern, line_buf, eof), eof)
        }
        FilterKind::Head { limit, line_buf } => {
            line_buf.extend_from_slice(chunk);
            filter_head_chunk(limit, line_buf, eof)
        }
        FilterKind::Tail { limit, line_buf } => {
            line_buf.extend_from_slice(chunk);
            (filter_tail_chunk(*limit, line_buf, eof), eof)
        }
        FilterKind::Wc(count) => (count.feed(chunk, eof), eof),
    }
}

impl WordCount {
    /// Count `chunk`; at the end, print the counts.
    fn feed(&mut self, chunk: &[u8], eof: bool) -> Vec<u8> {
        for &b in chunk {
            let space = b.is_ascii_whitespace();
            self.lines += usize::from(b == b'\n');
            self.words += usize::from(!space && !self.in_word);
            self.in_word = !space;
        }
        self.bytes += chunk.len();
        let counts = match (eof, self.lines_only) {
            (false, _) => String::new(),
            (_, true) => format!("{}\n", self.lines),
            _ => format!("{} {} {}\n", self.lines, self.words, self.bytes),
        };
        counts.into_bytes()
    }
}

/// Take the next whole line; at the end, also one with no newline.
fn next_line(line_buf: &mut Vec<u8>, eof: bool) -> Option<Vec<u8>> {
    let end = match line_buf.iter().position(|&b| b == b'\n') {
        Some(newline) => newline + 1,
        None if eof && !line_buf.is_empty() => line_buf.len(),
        None => return None,
    };
    Some(line_buf.drain(..end).collect())
}

fn filter_grep_chunk(pattern: &str, line_buf: &mut Vec<u8>, eof: bool) -> Vec<u8> {
    let mut emit = Vec::new();
    while let Some(line) = next_line(line_buf, eof) {
        let mut parts = line.windows(pattern.len().max(1));
        if pattern.is_empty() || parts.any(|part| part == pattern.as_bytes()) {
            emit.extend(line);
            if !emit.ends_with(b"\n") {
                emit.push(b'\n');
            }
        }
    }
    emit
}

fn filter_head_chunk(left: &mut usize, line_buf: &mut Vec<u8>, eof: bool) -> (Vec<u8>, bool) {
    let mut emit = Vec::new();
    while *left > 0 {
        let Some(line) = next_line(line_buf, eof) else {
            break;
        };
        emit.extend(line);
        *left -= 1;
    }
    (emit, eof || *left == 0)
}

/// Print the last `limit` lines at the end.
fn filter_tail_chunk(limit: usize, text: &mut Vec<u8>, eof: bool) -> Vec<u8> {
    if !eof {
        return Vec::new();
    }
    let mut start = text.len();
    for _ in 0..limit.min(text.len()) {
        let before = start.saturating_sub(1);
        start = text[..before]
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |newline| newline + 1);
    }
    text.split_off(start)
}

const HELP_TEXT: &str = "Builtins: cd pwd ls cat echo grep head tail wc ps kill mkdir rm touch dd yes free reaper cgroup help\n";

/// What one write means for its stage: (progressed, exit code to close with).
fn write_outcome(sent: Result<bool, VmFault>, ctx: &mut ExecCtx) -> (bool, Option<i32>) {
    match sent {
        Ok(progressed) => (progressed, None),
        Err(VmFault::SigPipe) => (true, Some(141)),
        Err(f) => {
            ctx.fault = Some(f);
            ctx.stderr.push_str(&format!("{f}\n"));
            (true, Some(1))
        }
    }
}

/// The line `yes` repeats.
fn yes_line(args: &[String]) -> String {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    if words.is_empty() {
        "y\n".to_string()
    } else {
        echo_line(&words)
    }
}

fn echo_line(words: &[&str]) -> String {
    words.join(" ") + "\n"
}

/// A command's arguments, with its options applied.
struct Args<'a> {
    operands: Vec<&'a str>,
    line_count: usize,
    lines_only: bool,
}

impl<'a> Args<'a> {
    /// Read `args`, refusing any that `cmd` would not act on.
    fn parse(cmd: &str, args: &'a [String]) -> Result<Self, String> {
        let mut parsed = Self {
            operands: Vec::new(),
            line_count: 10,
            lines_only: false,
        };
        let Some(&(_, least, most)) = OPERANDS.iter().find(|(name, ..)| *name == cmd) else {
            return Ok(parsed);
        };
        let mut rest = args.iter().map(String::as_str);
        while let Some(arg) = rest.next() {
            parsed.add(cmd, arg, &mut rest)?;
        }
        parsed.check_count(least, most)?;
        parsed.check_pattern(cmd)?;
        Ok(parsed)
    }

    /// `grep` looks for plain text, so it refuses what a real one reads as a pattern.
    fn check_pattern(&self, cmd: &str) -> Result<(), String> {
        if cmd == "grep" && self.operands[0].bytes().any(|b| b"*^$[\\".contains(&b)) {
            return Err("patterns are not supported".to_string());
        }
        Ok(())
    }

    fn check_count(&self, least: usize, most: usize) -> Result<(), String> {
        match self.operands.len() {
            n if n < least => Err("missing operand".to_string()),
            n if n > most => Err("too many operands".to_string()),
            _ => Ok(()),
        }
    }

    fn add(
        &mut self,
        cmd: &str,
        arg: &'a str,
        rest: &mut dyn Iterator<Item = &'a str>,
    ) -> Result<(), String> {
        match (cmd, arg.strip_prefix('-')) {
            (_, None) => self.operands.push(arg),
            ("echo", Some(text)) if text != "n" && text != "e" => self.operands.push(arg),
            (_, Some(option)) => return self.apply_option(cmd, option, rest),
        }
        Ok(())
    }

    fn apply_option(
        &mut self,
        cmd: &str,
        option: &'a str,
        rest: &mut dyn Iterator<Item = &'a str>,
    ) -> Result<(), String> {
        match (cmd, option.strip_prefix('n')) {
            ("head" | "tail", Some("")) => self.set_line_count(rest.next().unwrap_or("")),
            ("head" | "tail", Some(count)) => self.set_line_count(count),
            _ if [("wc", "l"), ("kill", "9"), ("kill", "KILL")].contains(&(cmd, option)) => {
                self.lines_only = true;
                Ok(())
            }
            _ => Err(format!("option '-{option}' is not supported")),
        }
    }

    fn set_line_count(&mut self, count: &str) -> Result<(), String> {
        self.line_count = whole_number(count).ok_or_else(|| format!("bad line count '{count}'"))?;
        Ok(())
    }
}

/// The fewest and most operands each built-in takes.
const OPERANDS: [(&str, usize, usize); 19] = [
    ("pwd", 0, 0),
    ("ps", 0, 0),
    ("free", 0, 0),
    ("reaper", 0, 0),
    ("cgroup", 0, 0),
    ("help", 0, 0),
    ("cd", 0, 1),
    ("ls", 0, 1),
    ("head", 0, 1),
    ("tail", 0, 1),
    ("wc", 0, 1),
    ("kill", 1, 1),
    ("grep", 1, 2),
    ("mkdir", 1, usize::MAX),
    ("touch", 1, usize::MAX),
    ("rm", 1, usize::MAX),
    ("cat", 0, usize::MAX),
    ("dd", 0, usize::MAX),
    ("echo", 0, usize::MAX),
];

fn whole_number(text: &str) -> Option<usize> {
    let digits = text.bytes().all(|b| b.is_ascii_digit());
    text.parse().ok().filter(|_| digits)
}

/// Whether `dd` acts on `operand`.
fn is_dd_operand(operand: &str) -> bool {
    match operand.split_once('=') {
        Some(("bs" | "count", n)) => whole_number(n).is_some(),
        Some(("of", _)) | Some(("if", "/dev/zero")) => true,
        _ => false,
    }
}

/// What the last `key` operand gives.
fn dd_value<'a>(args: &[&'a str], key: &str) -> Option<&'a str> {
    args.iter().rev().find_map(|arg| arg.strip_prefix(key))
}

fn build_filter_kind(cmd: &str, args: &Args) -> Option<FilterKind> {
    match cmd {
        "grep" => Some(FilterKind::Grep {
            pattern: args.operands[0].to_string(),
            line_buf: Vec::new(),
        }),
        "head" => Some(FilterKind::Head {
            limit: args.line_count,
            line_buf: Vec::new(),
        }),
        "tail" => Some(FilterKind::Tail {
            limit: args.line_count,
            line_buf: Vec::new(),
        }),
        "wc" => Some(FilterKind::Wc(WordCount {
            lines_only: args.lines_only,
            ..WordCount::default()
        })),
        _ => None,
    }
}

impl SimProduct for GlassKernel {
    fn meta(&self) -> ProductMeta {
        ProductMeta {
            page_id: "webos-glass-kernel",
            title: "The Glass Kernel — POSIX Shell & Metered Micro-Kernel",
            domain: "webos",
            default_preset: "access-log-pipe",
        }
    }

    fn controls(&self) -> Vec<ControlSpec> {
        vec![
            ControlSpec {
                key: "pids_max",
                label: "cgroup pids.max",
                min: 4.0,
                max: MAX_PROCS as f64,
                step: 4.0,
                default: MAX_PROCS as f64,
                unit: "procs",
            },
            ControlSpec {
                key: "max_gas",
                label: "Command Gas Cap",
                min: 100.0,
                max: MAX_GAS_PER_CMD as f64,
                step: 1000.0,
                default: MAX_GAS_PER_CMD as f64,
                unit: "gas",
            },
            ControlSpec {
                key: "mem_max_bytes",
                label: "cgroup memory.max",
                min: 256.0,
                max: MAX_VFS_BYTES as f64,
                step: 1024.0,
                default: MAX_VFS_BYTES as f64,
                unit: "B",
            },
        ]
    }

    fn export_state(&self) -> SimStateV1 {
        let mut s = SimStateV1::new("webos-glass-kernel", "access-log-pipe", self.seed);
        s.params
            .insert("pids_max".into(), self.cgroup.pids_max as f64);
        s.params.insert("max_gas".into(), f64::from(self.max_gas));
        s.params
            .insert("mem_max_bytes".into(), self.cgroup.mem_max_bytes as f64);
        s
    }

    fn import_state(&mut self, state: &SimStateV1) -> Result<(), ContractError> {
        let mut clamped = state.clone();
        clamped.clamp_params(&self.controls());
        self.seed = clamped.seed;
        if let Some(&v) = clamped.params.get("pids_max") {
            self.cgroup.pids_max = (v.round() as usize).clamp(4, MAX_PROCS);
        }
        if let Some(&v) = clamped.params.get("max_gas") {
            self.max_gas = (v.round() as u32).clamp(100, MAX_GAS_PER_CMD);
        }
        if let Some(&v) = clamped.params.get("mem_max_bytes") {
            self.cgroup.mem_max_bytes = (v.round() as usize).clamp(256, MAX_VFS_BYTES);
            let _ = self.set_env(
                "CGROUP_MEM_MAX".to_string(),
                self.cgroup.mem_max_bytes.to_string(),
            );
        }
        Ok(())
    }

    fn state_hash(&self) -> [u8; 32] {
        let mut buf = Vec::with_capacity(512);
        buf.extend_from_slice(&self.seed.to_le_bytes());
        buf.extend_from_slice(&self.sim_tick.to_le_bytes());
        buf.extend_from_slice(self.cwd.as_bytes());
        for (path, id) in &self.vfs.path_to_inode {
            buf.extend_from_slice(path.as_bytes());
            buf.extend_from_slice(&id.to_le_bytes());
            if let crate::vfs::InodeKind::File(data) = &self.vfs.inodes[id].kind {
                buf.extend_from_slice(data);
            }
        }
        for (pid, proc_entry) in &self.procs {
            buf.extend_from_slice(&pid.to_le_bytes());
            buf.extend_from_slice(proc_entry.name.as_bytes());
            buf.extend_from_slice(format!("{:?}", proc_entry.state).as_bytes());
        }
        for (k, v) in &self.env {
            buf.extend_from_slice(k.as_bytes());
            buf.push(b'=');
            buf.extend_from_slice(v.as_bytes());
        }
        buf.extend_from_slice(&(self.cgroup.oom_kills).to_le_bytes());
        buf.extend_from_slice(&(self.reaper.reaped_zombies).to_le_bytes());
        buf.extend_from_slice(&(self.page_cache.hits).to_le_bytes());
        buf.extend_from_slice(&(self.zram.compressed_bytes as u64).to_le_bytes());
        sha256(&buf)
    }

    fn step_tick(&mut self, _dt_s: f64) {
        self.sim_tick += 1;
        self.trigger_reaper("periodic tick sweep");
    }

    fn checks(&self) -> Vec<CheckResult> {
        vec![
            CheckResult {
                id: "vfs-quota".into(),
                passed: self.vfs.used_bytes <= MAX_VFS_BYTES && self.vfs.inodes.len() <= MAX_INODES,
                detail: format!(
                    "{}B / {} inodes",
                    self.vfs.used_bytes,
                    self.vfs.inodes.len()
                ),
            },
            CheckResult {
                id: "env-quota".into(),
                passed: self.env_bytes <= MAX_ENV_BYTES,
                detail: format!("{}B", self.env_bytes),
            },
            CheckResult {
                id: "proc-quota".into(),
                passed: self.active_proc_count() <= MAX_PROCS,
                detail: format!("{} active", self.active_proc_count()),
            },
            CheckResult {
                id: "pids-budget-adequate".into(),
                passed: self.cgroup.pids_max >= 16,
                detail: format!("pids.max={}", self.cgroup.pids_max),
            },
            CheckResult {
                id: "cgroup-mem-headroom".into(),
                passed: self.vfs.used_bytes.saturating_mul(2) <= self.cgroup.mem_max_bytes,
                detail: format!(
                    "vfs={}B mem.max={}B",
                    self.vfs.used_bytes, self.cgroup.mem_max_bytes
                ),
            },
            CheckResult {
                id: "gas-budget-adequate".into(),
                passed: self.max_gas >= 10_000,
                detail: format!("max_gas={}", self.max_gas),
            },
        ]
    }
}

impl CommandCap for GlassKernel {
    fn exec_command(&mut self, line: &str) -> CommandOutput {
        self.run_command(line)
    }

    fn terminal_cells(&self) -> Vec<String> {
        self.terminal_log.clone()
    }
}

#[cfg(test)]
mod spawn_limit_bounds {
    use super::*;

    fn base_kernel() -> GlassKernel {
        let kernel = GlassKernel::new(1);
        assert_eq!(kernel.active_proc_count(), 1);
        assert_eq!(kernel.open_fd_count(), 3);
        kernel
    }

    fn insert_proc(kernel: &mut GlassKernel, pid: u32, state: ProcState, open_fds: usize) {
        kernel.procs.insert(
            pid,
            Process {
                pid,
                ppid: 1,
                name: "worker".to_string(),
                state,
                open_fds,
                signal: None,
            },
        );
    }

    #[test]
    fn spawn_proc_refuses_at_64_active_accepts_at_63() {
        let mut kernel = base_kernel();
        kernel.cgroup.pids_max = 1000;
        for pid in 100..=161 {
            insert_proc(&mut kernel, pid, ProcState::Running, 0);
        }
        insert_proc(&mut kernel, 162, ProcState::Exited(0), 0);
        insert_proc(&mut kernel, 163, ProcState::Killed, 0);
        assert_eq!(kernel.active_proc_count(), 63);
        assert_eq!(kernel.spawn_proc(1, "a", 2), Ok(2));
        assert_eq!(kernel.active_proc_count(), 64);
        assert_eq!(
            kernel.spawn_proc(1, "b", 2),
            Err(VmFault::ProcLimitExceeded)
        );
        assert_eq!(kernel.active_proc_count(), 64);
        assert_eq!(kernel.cgroup.pids_rejections, 1);
    }

    #[test]
    fn spawn_proc_fd_total_accepts_128_refuses_129() {
        let mut kernel = base_kernel();
        kernel.cgroup.pids_max = 1000;
        insert_proc(&mut kernel, 100, ProcState::Running, 124);
        insert_proc(&mut kernel, 101, ProcState::Exited(0), 50);
        insert_proc(&mut kernel, 102, ProcState::Killed, 50);
        assert_eq!(kernel.open_fd_count(), 127);
        assert_eq!(kernel.spawn_proc(1, "c", 2), Err(VmFault::FdLimitExceeded));
        assert_eq!(kernel.open_fd_count(), 127);
        assert_eq!(kernel.spawn_proc(1, "a", 1), Ok(2));
        assert_eq!(kernel.open_fd_count(), 128);
        assert_eq!(kernel.spawn_proc(1, "b", 1), Err(VmFault::FdLimitExceeded));
        assert_eq!(kernel.open_fd_count(), 128);
    }

    #[test]
    fn spawn_proc_refuses_at_65_active() {
        let mut kernel = base_kernel();
        kernel.cgroup.pids_max = 1000;
        for pid in 100..=163 {
            insert_proc(&mut kernel, pid, ProcState::Running, 0);
        }
        assert_eq!(kernel.active_proc_count(), 65);
        assert_eq!(
            kernel.spawn_proc(1, "a", 1),
            Err(VmFault::ProcLimitExceeded)
        );
        assert_eq!(kernel.active_proc_count(), 65);
    }

    #[test]
    fn spawn_proc_refuses_fd_count_above_128() {
        let mut kernel = base_kernel();
        kernel.cgroup.pids_max = 1000;
        insert_proc(&mut kernel, 100, ProcState::Running, 200);
        assert_eq!(kernel.open_fd_count(), 203);
        assert_eq!(kernel.spawn_proc(1, "a", 1), Err(VmFault::FdLimitExceeded));
        assert_eq!(kernel.open_fd_count(), 203);
    }

    #[test]
    fn spawn_proc_pids_max_clause_refuses_at_3_active() {
        let mut kernel = base_kernel();
        kernel.cgroup.pids_max = 3;
        insert_proc(&mut kernel, 100, ProcState::Running, 0);
        assert_eq!(kernel.active_proc_count(), 2);
        assert_eq!(kernel.spawn_proc(1, "a", 1), Ok(2));
        assert_eq!(kernel.active_proc_count(), 3);
        assert_eq!(
            kernel.spawn_proc(1, "b", 1),
            Err(VmFault::ProcLimitExceeded)
        );
        assert_eq!(kernel.cgroup.pids_rejections, 1);
        insert_proc(&mut kernel, 101, ProcState::Running, 0);
        assert_eq!(kernel.active_proc_count(), 4);
        assert_eq!(
            kernel.spawn_proc(1, "c", 1),
            Err(VmFault::ProcLimitExceeded)
        );
        assert_eq!(kernel.active_proc_count(), 4);
    }
}

#[cfg(test)]
mod call_depth_and_gas_ceilings {
    use super::*;

    #[test]
    fn subshell_accepts_call_depth_31() {
        let mut kernel = GlassKernel::new(1);
        let mut ctx = ExecCtx::new(kernel.max_gas);
        ctx.depth = 31;
        assert_eq!(kernel.eval_subshell("", &mut ctx), 0);
        assert_eq!(ctx.fault, None);
        assert_eq!(ctx.depth, 31);
    }

    #[test]
    fn subshell_refuses_call_depth_32_and_33() {
        let mut kernel = GlassKernel::new(1);
        for depth in [32, 33] {
            let mut ctx = ExecCtx::new(kernel.max_gas);
            ctx.depth = depth;
            assert_eq!(kernel.eval_subshell("", &mut ctx), 126);
            assert_eq!(ctx.fault, Some(VmFault::CallDepthExceeded));
            assert_eq!(ctx.depth, depth);
        }
    }

    #[test]
    fn default_gas_budget_is_200_000() {
        assert_eq!(GlassKernel::new(1).max_gas, 200_000);
    }

    #[test]
    fn charge_gas_accepts_a_charge_below_the_cap() {
        let mut ctx = ExecCtx::new(200_000);
        assert_eq!(ctx.charge_gas(1), Ok(()));
        assert_eq!(ctx.fault, None);
    }

    #[test]
    fn charge_gas_accepts_200_000_and_refuses_one_more() {
        let mut ctx = ExecCtx::new(200_000);
        assert_eq!(ctx.charge_gas(200_000), Ok(()));
        assert_eq!(ctx.fault, None);
        assert_eq!(ctx.charge_gas(1), Err(VmFault::GasExhausted));
        assert_eq!(ctx.fault, Some(VmFault::GasExhausted));
    }
}

#[cfg(test)]
mod webos_edges {
    use super::*;

    #[test]
    fn stdout_push_accepts_262_144_bytes_and_refuses_one_more() {
        let mut ctx = ExecCtx::new(0);
        assert!(ctx.push_stdout(&"x".repeat(262_144)).is_ok());
        assert_eq!(ctx.stdout.len(), 262_144);
        assert_eq!(ctx.push_stdout("x"), Err(VmFault::StdoutLimitExceeded));
        assert_eq!(ctx.stdout.len(), 262_144);
        assert_eq!(ctx.fault, Some(VmFault::StdoutLimitExceeded));
    }

    #[test]
    fn stdout_push_accepts_262_143_bytes() {
        let mut ctx = ExecCtx::new(0);
        assert!(ctx.push_stdout(&"x".repeat(262_143)).is_ok());
        assert_eq!(ctx.stdout.len(), 262_143);
        assert_eq!(ctx.fault, None);
    }

    #[test]
    fn env_set_total_65_536_bytes_accepted_and_one_more_refused() {
        let mut k = GlassKernel::new(1);
        assert_eq!(k.env_bytes, 44);
        assert_eq!(k.set_env("X".into(), "a".repeat(65_491)), Ok(()));
        assert_eq!(k.env_bytes, 65_536);
        assert_eq!(
            k.set_env("Y".into(), String::new()),
            Err(VmFault::OutOfMemory)
        );
        assert_eq!(k.env_bytes, 65_536);
        assert_eq!(k.cgroup.oom_kills, 1);
        assert_eq!(
            k.last_signal.as_deref(),
            Some("SIGKILL (OOMKill: env quota)")
        );
    }

    #[test]
    fn env_set_total_65_535_bytes_accepted() {
        let mut k = GlassKernel::new(1);
        assert_eq!(k.set_env("X".into(), "a".repeat(65_490)), Ok(()));
        assert_eq!(k.env_bytes, 65_535);
        assert_eq!(k.cgroup.oom_kills, 0);
    }
}
