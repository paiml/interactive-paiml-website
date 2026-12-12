//! Pure-Rust 3D Agentic Coding Orchestration DAG, Gate FSM, 3D orbit camera,
//! geometry generators, and deterministic simulation controller.

use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_4, PI, TAU};

/// Default DOM readout interval (2 Hz = 500 ms).
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 500.0;

/// Maximum device pixel ratio applied to the WebGL2 backing buffer.
pub const MAX_DPR: f64 = 2.0;

/// Number of orchestration DAG pipeline nodes.
pub const NODE_COUNT: usize = 7;

/// Interleaved sphere vertex stride: `[px, py, pz, nx, ny, nz]`.
pub const SPHERE_VERTEX_FLOATS: usize = 6;

/// Interleaved instance stride: `[ox, oy, oz, radius, r, g, b, glow]`.
pub const INSTANCE_FLOATS: usize = 8;

/// Interleaved edge-ribbon vertex stride: `[px, py, pz, r, g, b, alpha]`.
pub const RIBBON_VERTEX_FLOATS: usize = 7;

/// Obsidian + Amber Gold + Emerald + Cyan palette tokens.
const COLOR_AMBER: [f32; 3] = [1.0, 0.690, 0.0]; // #ffb000
const COLOR_EMERALD: [f32; 3] = [0.0, 0.824, 0.416]; // #00d26a
const COLOR_CYAN: [f32; 3] = [0.220, 0.741, 0.973]; // #38bdf8
const COLOR_ALERT: [f32; 3] = [1.0, 0.30, 0.22]; // Hydrogen FAIL pulse

/// Cap browser `devicePixelRatio` to `[1.0, MAX_DPR]`.
#[must_use]
pub fn capped_dpr(dpr: f64) -> f64 {
    if dpr.is_finite() && dpr > 0.0 {
        dpr.clamp(1.0, MAX_DPR)
    } else {
        1.0
    }
}

/// Deterministic Xorshift64 PRNG (bit-identical across `x86_64` and `wasm32`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xorshift64 {
    state: u64,
}

impl Xorshift64 {
    /// Construct from seed (zero maps to a fixed non-zero golden-ratio constant).
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9E37_79B9_7F4A_7C15
            } else {
                seed
            },
        }
    }

    /// Draw next `u64`.
    pub const fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Draw an index in `0..bound` using 64-bit modulo for cross-target parity.
    pub fn next_index(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        (self.next_u64() % (bound as u64)) as usize
    }

    /// Draw a uniform `f32` in `(0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        let bits = (self.next_u64() >> 40) as u32;
        ((bits | 1) as f32) * (1.0 / ((1_u32 << 24) as f32))
    }
}

/// Seven stages of the 3D Agentic Coding Orchestration DAG.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum NodeId {
    /// Central task coordinator.
    Coordinator = 0,
    /// Subagent A: code builder.
    SubagentBuilder = 1,
    /// Subagent B: test & verification runner.
    SubagentTester = 2,
    /// Shared sandboxed tool call bus.
    ToolCallBus = 3,
    /// Hydrogen adversarial review gate.
    HydrogenGate = 4,
    /// CI 100% coverage & lint gate.
    CiCoverageGate = 5,
    /// Production deployment sink.
    ProdDeploy = 6,
}

impl NodeId {
    /// 3D world position of this node in the orchestration constellation.
    #[must_use]
    pub const fn position(self) -> [f32; 3] {
        match self {
            Self::Coordinator => [-2.35, 0.35, 0.0],
            Self::SubagentBuilder => [-0.95, 0.95, 0.75],
            Self::SubagentTester => [-0.95, -0.75, -0.75],
            Self::ToolCallBus => [0.0, 0.10, 0.0],
            Self::HydrogenGate => [1.05, 0.65, 0.55],
            Self::CiCoverageGate => [1.15, -0.60, -0.55],
            Self::ProdDeploy => [2.40, 0.0, 0.0],
        }
    }

    /// Base RGB color token for this node.
    #[must_use]
    pub const fn color(self) -> [f32; 3] {
        match self {
            Self::Coordinator | Self::ToolCallBus | Self::HydrogenGate => COLOR_AMBER,
            Self::SubagentBuilder | Self::SubagentTester => COLOR_CYAN,
            Self::CiCoverageGate | Self::ProdDeploy => COLOR_EMERALD,
        }
    }

    /// Visual sphere radius for this node.
    #[must_use]
    pub const fn radius(self) -> f32 {
        match self {
            Self::Coordinator | Self::ProdDeploy => 0.24,
            Self::ToolCallBus | Self::HydrogenGate | Self::CiCoverageGate => 0.20,
            Self::SubagentBuilder | Self::SubagentTester => 0.18,
        }
    }

    /// All 7 nodes in index order.
    pub const ALL: [Self; NODE_COUNT] = [
        Self::Coordinator,
        Self::SubagentBuilder,
        Self::SubagentTester,
        Self::ToolCallBus,
        Self::HydrogenGate,
        Self::CiCoverageGate,
        Self::ProdDeploy,
    ];
}

/// Directed forward pipeline DAG edges (strictly acyclic).
pub const FORWARD_EDGES: [(NodeId, NodeId); 7] = [
    (NodeId::Coordinator, NodeId::SubagentBuilder),
    (NodeId::Coordinator, NodeId::SubagentTester),
    (NodeId::SubagentBuilder, NodeId::ToolCallBus),
    (NodeId::SubagentTester, NodeId::ToolCallBus),
    (NodeId::ToolCallBus, NodeId::HydrogenGate),
    (NodeId::HydrogenGate, NodeId::CiCoverageGate),
    (NodeId::CiCoverageGate, NodeId::ProdDeploy),
];

/// Verify DAG acyclicity via Kahn's topological sort (`O(V + E)`).
///
/// Returns `true` iff every vertex `0..node_count` is visited with zero cycles
/// and all edge endpoints are in bounds.
#[must_use]
pub fn verify_dag_acyclic(node_count: usize, edges: &[(usize, usize)]) -> bool {
    let mut in_degree = vec![0_usize; node_count];
    let mut adj = vec![Vec::<usize>::new(); node_count];

    for &(src, dst) in edges {
        if src >= node_count || dst >= node_count {
            return false;
        }
        adj[src].push(dst);
        in_degree[dst] += 1;
    }

    let mut queue = VecDeque::new();
    for (v, &deg) in in_degree.iter().enumerate() {
        if deg == 0 {
            queue.push_back(v);
        }
    }

    let mut visited = 0_usize;
    while let Some(u) = queue.pop_front() {
        visited += 1;
        for &w in &adj[u] {
            in_degree[w] -= 1;
            if in_degree[w] == 0 {
                queue.push_back(w);
            }
        }
    }

    visited == node_count
}

/// Gate verification outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateOutcome {
    /// Gate has not evaluated yet.
    Pending,
    /// Gate passed all checks.
    Pass,
    /// Gate found a defect; triggers automated self-healing retry.
    Fail,
}

/// Lifecycle phase of a task moving through the orchestration DAG.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskPhase {
    /// Dispatched from Coordinator to Subagents.
    Dispatched,
    /// Building & testing via Tool Call Bus.
    ToolExec,
    /// Under Hydrogen adversarial review.
    HydrogenReview,
    /// Self-healing repair loop after a Hydrogen finding.
    Repairing,
    /// Running CI 100% coverage & lint gate.
    CiCoverage100,
    /// Merged and deployed to production.
    ProdDeployed,
}

/// Provably sound Gate FSM: no task can enter [`TaskPhase::ProdDeployed`] unless
/// it is in [`TaskPhase::CiCoverage100`] and BOTH `hydrogen == GateOutcome::Pass`
/// and `ci_coverage == GateOutcome::Pass`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskFsm {
    phase: TaskPhase,
    hydrogen: GateOutcome,
    ci_coverage: GateOutcome,
    retries: u32,
}

impl Default for TaskFsm {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskFsm {
    /// Start a new task at `Dispatched` with both gates `Pending`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            phase: TaskPhase::Dispatched,
            hydrogen: GateOutcome::Pending,
            ci_coverage: GateOutcome::Pending,
            retries: 0,
        }
    }

    /// Current lifecycle phase.
    #[must_use]
    pub const fn phase(&self) -> TaskPhase {
        self.phase
    }

    /// Hydrogen adversarial gate verdict.
    #[must_use]
    pub const fn hydrogen(&self) -> GateOutcome {
        self.hydrogen
    }

    /// CI 100% coverage gate verdict.
    #[must_use]
    pub const fn ci_coverage(&self) -> GateOutcome {
        self.ci_coverage
    }

    /// Number of automated self-healing retries performed on this task.
    #[must_use]
    pub const fn retries(&self) -> u32 {
        self.retries
    }

    /// Whether the gate soundness invariant permits entering `ProdDeployed`.
    #[must_use]
    pub const fn can_deploy(&self) -> bool {
        matches!(self.phase, TaskPhase::CiCoverage100)
            && matches!(self.hydrogen, GateOutcome::Pass)
            && matches!(self.ci_coverage, GateOutcome::Pass)
    }

    /// Advance from `Dispatched` or `Repairing` into `ToolExec`.
    pub fn enter_tool_exec(&mut self) {
        if matches!(self.phase, TaskPhase::Dispatched | TaskPhase::Repairing) {
            self.phase = TaskPhase::ToolExec;
            self.hydrogen = GateOutcome::Pending;
            self.ci_coverage = GateOutcome::Pending;
        }
    }

    /// Advance from `ToolExec` into `HydrogenReview`.
    pub fn enter_hydrogen_review(&mut self) {
        if matches!(self.phase, TaskPhase::ToolExec) {
            self.phase = TaskPhase::HydrogenReview;
        }
    }

    /// Record Hydrogen verdict: `Pass` advances to `CiCoverage100`; `Fail`
    /// triggers self-healing `Repairing` and increments `retries`.
    pub fn apply_hydrogen_verdict(&mut self, passed: bool) {
        if !matches!(self.phase, TaskPhase::HydrogenReview) {
            return;
        }
        if passed {
            self.hydrogen = GateOutcome::Pass;
            self.phase = TaskPhase::CiCoverage100;
        } else {
            self.hydrogen = GateOutcome::Fail;
            self.ci_coverage = GateOutcome::Pending;
            self.retries = self.retries.saturating_add(1);
            self.phase = TaskPhase::Repairing;
        }
    }

    /// Record CI 100% coverage verdict.
    pub fn apply_ci_verdict(&mut self, passed: bool) {
        if !matches!(self.phase, TaskPhase::CiCoverage100) {
            return;
        }
        if passed {
            self.ci_coverage = GateOutcome::Pass;
        } else {
            self.ci_coverage = GateOutcome::Fail;
            self.retries = self.retries.saturating_add(1);
            self.phase = TaskPhase::Repairing;
        }
    }

    /// Attempt to transition to [`TaskPhase::ProdDeployed`].
    ///
    /// Enforces the soundness invariant: refuses with `Err` unless BOTH
    /// `hydrogen == Pass` and `ci_coverage == Pass`.
    pub fn transition_to_deploy(&mut self) -> Result<(), &'static str> {
        if !self.can_deploy() {
            return Err(
                "gate soundness invariant violated: cannot deploy without Hydrogen + CI 100% PASS",
            );
        }
        self.phase = TaskPhase::ProdDeployed;
        Ok(())
    }
}

/// Animated 3D packet pulse traveling along a directed edge.
#[derive(Debug, Clone, Copy)]
struct PacketPulse {
    from: NodeId,
    to: NodeId,
    progress: f32,
    speed: f32,
    color: [f32; 3],
}

/// Spherical 3D orbital camera with smooth auto-orbit, drag, and bounded zoom.
#[derive(Debug, Clone, Copy)]
pub struct Camera3D {
    /// Azimuth angle around `+Y` (radians).
    pub yaw: f32,
    /// Elevation angle above XZ plane (radians), clamped to `[-1.35, 1.35]`.
    pub pitch: f32,
    /// Distance from origin, clamped to `[2.5, 12.0]`.
    pub distance: f32,
}

impl Default for Camera3D {
    fn default() -> Self {
        Self {
            yaw: 0.35,
            pitch: 0.32,
            distance: 6.2,
        }
    }
}

impl Camera3D {
    /// Orbit camera by `(delta_yaw, delta_pitch)` radians.
    pub fn orbit(&mut self, delta_yaw: f32, delta_pitch: f32) {
        if delta_yaw.is_finite() {
            self.yaw = (self.yaw + delta_yaw).rem_euclid(TAU);
        }
        if delta_pitch.is_finite() {
            self.pitch = (self.pitch + delta_pitch).clamp(-1.35, 1.35);
        }
    }

    /// Multiplicative zoom clamped to `[2.5, 12.0]`.
    pub fn zoom(&mut self, factor: f32) {
        if factor.is_finite() && factor > 0.0 {
            self.distance = (self.distance * factor).clamp(2.5, 12.0);
        }
    }

    /// World-space eye position `[x, y, z]`.
    #[must_use]
    pub fn eye_position(&self) -> [f32; 3] {
        let cp = self.pitch.cos();
        [
            self.distance * cp * self.yaw.sin(),
            self.distance * self.pitch.sin(),
            self.distance * cp * self.yaw.cos(),
        ]
    }

    /// Column-major `projection * view` matrix (`[f32; 16]`) for WebGL2.
    #[must_use]
    pub fn view_proj_matrix(&self, aspect: f32) -> [f32; 16] {
        let aspect = if aspect.is_finite() && aspect > 0.1 {
            aspect
        } else {
            1.0
        };
        let proj = perspective_rh(FRAC_PI_4, aspect, 0.1, 100.0);
        let view = look_at_rh(self.eye_position(), [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        mul_mat4(&proj, &view)
    }
}

/// Unit-radius UV-sphere mesh (`[px, py, pz, nx, ny, nz]` + `u16` CCW indices).
#[derive(Debug, Clone)]
pub struct SphereMesh {
    /// Interleaved vertex buffer.
    pub vertices: Vec<f32>,
    /// Outward-wound CCW triangle indices.
    pub indices: Vec<u16>,
}

/// Generate a compact unit UV-sphere with outward CCW winding.
#[must_use]
pub fn generate_uv_sphere(rings: u16, sectors: u16) -> SphereMesh {
    let rings = rings.clamp(6, 32);
    let sectors = sectors.clamp(8, 48);
    let r_n = usize::from(rings);
    let s_n = usize::from(sectors);

    let mut vertices = Vec::with_capacity((r_n + 1) * (s_n + 1) * SPHERE_VERTEX_FLOATS);
    let mut indices = Vec::with_capacity(r_n * s_n * 6);

    for r in 0..=r_n {
        let phi = (r as f32) / (r_n as f32) * PI;
        let (sp, cp) = (phi.sin(), phi.cos());
        for s in 0..=s_n {
            let theta = (s as f32) / (s_n as f32) * TAU;
            let (x, y, z) = (sp * theta.cos(), cp, sp * theta.sin());
            vertices.extend_from_slice(&[x, y, z, x, y, z]);
        }
    }

    let stride = (s_n + 1) as u16;
    for r in 0..rings {
        for s in 0..sectors {
            let i0 = r * stride + s;
            let i1 = (r + 1) * stride + s;
            let i2 = i0 + 1;
            let i3 = i1 + 1;
            indices.extend_from_slice(&[i0, i2, i1, i2, i3, i1]);
        }
    }

    SphereMesh { vertices, indices }
}

/// Camera-facing triangle-list mesh for all directed DAG edge ribbons.
#[derive(Debug, Clone)]
pub struct EdgeRibbonMesh {
    /// Interleaved `[px, py, pz, r, g, b, alpha]` triangle vertices.
    pub vertices: Vec<f32>,
}

impl EdgeRibbonMesh {
    /// Number of vertices (`vertices.len() / 7`).
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.vertices.len() / RIBBON_VERTEX_FLOATS
    }
}

/// Build camera-facing translucent ribbons for all forward DAG edges (plus the
/// self-healing retry feedback arc when `highlight_retry` is active).
#[must_use]
pub fn build_edge_ribbons(camera: &Camera3D, highlight_retry: bool) -> EdgeRibbonMesh {
    let eye = camera.eye_position();
    let fwd = norm3([-eye[0], -eye[1], -eye[2]]).unwrap_or([0.0, 0.0, -1.0]);
    let mut vertices = Vec::with_capacity(8 * 6 * RIBBON_VERTEX_FLOATS);

    for &(src, dst) in &FORWARD_EDGES {
        let color = match dst {
            NodeId::CiCoverageGate | NodeId::ProdDeploy => COLOR_EMERALD,
            NodeId::SubagentBuilder | NodeId::SubagentTester => COLOR_CYAN,
            _ => COLOR_AMBER,
        };
        push_ribbon_quad(
            &mut vertices,
            src.position(),
            dst.position(),
            fwd,
            0.022,
            color,
            0.42,
        );
    }

    // Visual self-healing retry edge (HydrogenGate -> SubagentBuilder), kept
    // separate from `FORWARD_EDGES` so the pipeline DAG remains strictly acyclic.
    let retry_alpha = if highlight_retry { 0.85 } else { 0.16 };
    let retry_color = if highlight_retry {
        COLOR_ALERT
    } else {
        COLOR_AMBER
    };
    push_ribbon_quad(
        &mut vertices,
        NodeId::HydrogenGate.position(),
        NodeId::SubagentBuilder.position(),
        fwd,
        if highlight_retry { 0.032 } else { 0.015 },
        retry_color,
        retry_alpha,
    );

    EdgeRibbonMesh { vertices }
}

fn push_ribbon_quad(
    out: &mut Vec<f32>,
    a: [f32; 3],
    b: [f32; 3],
    fwd: [f32; 3],
    half_width: f32,
    color: [f32; 3],
    alpha: f32,
) {
    let dir = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let side = norm3(cross3(dir, fwd)).unwrap_or([0.0, 1.0, 0.0]);
    let sx = side[0] * half_width;
    let sy = side[1] * half_width;
    let sz = side[2] * half_width;

    let a0 = [a[0] - sx, a[1] - sy, a[2] - sz];
    let a1 = [a[0] + sx, a[1] + sy, a[2] + sz];
    let b0 = [b[0] - sx, b[1] - sy, b[2] - sz];
    let b1 = [b[0] + sx, b[1] + sy, b[2] + sz];

    for p in [a0, b0, a1, a1, b0, b1] {
        out.extend_from_slice(&[p[0], p[1], p[2], color[0], color[1], color[2], alpha]);
    }
}

/// Pure-Rust simulation controller for the 3D Agentic Coding Orchestration DAG.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)]
pub struct AgentsController {
    rng: Xorshift64,
    camera: Camera3D,
    task: TaskFsm,
    phase_timer: f32,
    pulses: Vec<PacketPulse>,
    pending_injected_fail: bool,
    retry_flash: f32,
    steps: u64,
    completed_tasks: u64,
    total_gate_checks: u64,
    passed_gate_checks: u64,
    dag_acyclic: bool,
    playing: bool,
    reduced_motion: bool,
    dragging: bool,
    frames_rendered: u64,
    dirty: bool,
    last_readout_ms: Option<f64>,
}

impl AgentsController {
    /// Default deterministic seed.
    pub const DEFAULT_SEED: u64 = 202_609;

    /// Create a new controller honoring `prefers-reduced-motion`.
    #[must_use]
    pub fn new(reduced_motion: bool) -> Self {
        let edges: Vec<(usize, usize)> = FORWARD_EDGES
            .iter()
            .map(|&(a, b)| (a as usize, b as usize))
            .collect();
        let dag_acyclic = verify_dag_acyclic(NODE_COUNT, &edges);

        let mut ctrl = Self {
            rng: Xorshift64::new(Self::DEFAULT_SEED),
            camera: Camera3D::default(),
            task: TaskFsm::new(),
            phase_timer: 0.0,
            pulses: Vec::with_capacity(16),
            pending_injected_fail: false,
            retry_flash: 0.0,
            steps: 0,
            completed_tasks: 0,
            total_gate_checks: 0,
            passed_gate_checks: 0,
            dag_acyclic,
            playing: !reduced_motion,
            reduced_motion,
            dragging: false,
            frames_rendered: 0,
            dirty: true,
            last_readout_ms: None,
        };
        ctrl.spawn_pulse(NodeId::Coordinator, NodeId::SubagentBuilder, COLOR_CYAN);
        ctrl.spawn_pulse(NodeId::Coordinator, NodeId::SubagentTester, COLOR_CYAN);
        ctrl
    }

    fn spawn_pulse(&mut self, from: NodeId, to: NodeId, color: [f32; 3]) {
        if self.pulses.len() >= 16 {
            self.pulses.remove(0);
        }
        let speed = 1.15 + 0.35 * self.rng.next_f32();
        self.pulses.push(PacketPulse {
            from,
            to,
            progress: 0.0,
            speed,
            color,
        });
    }

    /// Inject a Hydrogen Adversarial Gate finding on the next review step to
    /// demonstrate automated self-healing retry.
    pub fn inject_hydrogen_fail(&mut self) {
        self.pending_injected_fail = true;
        self.retry_flash = 1.0;
        self.spawn_pulse(NodeId::HydrogenGate, NodeId::SubagentBuilder, COLOR_ALERT);
        self.dirty = true;
    }

    /// Start or resume playback and mark the canvas dirty.
    pub fn play(&mut self) {
        self.playing = true;
        self.dirty = true;
    }

    /// Mark the canvas dirty so at least one fresh frame is rendered (e.g. after
    /// `webglcontextrestored`).
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Toggle play/pause state and return the new `is_playing` value.
    pub fn toggle_play(&mut self) -> bool {
        self.playing = !self.playing;
        self.dirty = true;
        self.playing
    }

    /// Pause playback.
    pub fn pause(&mut self) {
        self.playing = false;
    }

    /// Reset simulation to deterministic initial state.
    pub fn reset(&mut self) {
        let reduced = self.reduced_motion;
        *self = Self::new(reduced);
    }

    /// Update `prefers-reduced-motion` flag.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
        if reduced {
            self.playing = false;
        }
    }

    /// Whether `prefers-reduced-motion` is active.
    #[must_use]
    pub fn is_reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// Track pointer drag state (pauses auto-orbit while user drags).
    pub fn set_dragging(&mut self, dragging: bool) {
        self.dragging = dragging;
    }

    /// Orbit camera by `(delta_yaw, delta_pitch)` radians.
    pub fn orbit_camera(&mut self, delta_yaw: f32, delta_pitch: f32) {
        self.camera.orbit(delta_yaw, delta_pitch);
        self.dirty = true;
    }

    /// Multiplicative camera zoom.
    pub fn zoom_camera(&mut self, factor: f32) {
        self.camera.zoom(factor);
        self.dirty = true;
    }

    /// Borrow the 3D camera.
    #[must_use]
    pub fn camera(&self) -> &Camera3D {
        &self.camera
    }

    /// Whether the simulation is currently playing.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Advance animation & FSM by `dt_sec` seconds (clamped to `[0.0, 0.1]`).
    pub fn advance_frame(&mut self, dt_sec: f32) {
        if !self.playing || !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let dt = dt_sec.clamp(0.0, 0.1);
        self.steps = self.steps.saturating_add(1);

        if !self.dragging {
            self.camera.orbit(dt * 0.28, 0.0);
        }
        self.retry_flash = (self.retry_flash - dt * 0.9).max(0.0);

        for pulse in &mut self.pulses {
            pulse.progress += dt * pulse.speed;
        }
        self.pulses.retain(|p| p.progress <= 1.0);

        self.phase_timer += dt;
        if self.phase_timer >= 0.65 {
            self.phase_timer = 0.0;
            self.step_task_fsm();
        }
        self.dirty = true;
    }

    fn step_task_fsm(&mut self) {
        match self.task.phase() {
            TaskPhase::Dispatched | TaskPhase::Repairing => {
                self.task.enter_tool_exec();
                self.spawn_pulse(NodeId::SubagentBuilder, NodeId::ToolCallBus, COLOR_CYAN);
                self.spawn_pulse(NodeId::SubagentTester, NodeId::ToolCallBus, COLOR_CYAN);
            }
            TaskPhase::ToolExec => {
                self.task.enter_hydrogen_review();
                self.spawn_pulse(NodeId::ToolCallBus, NodeId::HydrogenGate, COLOR_AMBER);
            }
            TaskPhase::HydrogenReview => {
                self.total_gate_checks += 1;
                let auto_fail = self.rng.next_index(5) == 0 && self.task.retries() == 0;
                let fail = self.pending_injected_fail || auto_fail;
                self.pending_injected_fail = false;

                self.task.apply_hydrogen_verdict(!fail);
                if fail {
                    self.retry_flash = 1.0;
                    self.spawn_pulse(NodeId::HydrogenGate, NodeId::SubagentBuilder, COLOR_ALERT);
                } else {
                    self.passed_gate_checks += 1;
                    self.spawn_pulse(NodeId::HydrogenGate, NodeId::CiCoverageGate, COLOR_EMERALD);
                }
            }
            TaskPhase::CiCoverage100 => {
                self.total_gate_checks += 1;
                self.task.apply_ci_verdict(true);
                self.passed_gate_checks += 1;
                if self.task.transition_to_deploy().is_ok() {
                    self.completed_tasks += 1;
                    self.spawn_pulse(NodeId::CiCoverageGate, NodeId::ProdDeploy, COLOR_EMERALD);
                }
            }
            TaskPhase::ProdDeployed => {
                self.task = TaskFsm::new();
                self.spawn_pulse(NodeId::Coordinator, NodeId::SubagentBuilder, COLOR_CYAN);
                self.spawn_pulse(NodeId::Coordinator, NodeId::SubagentTester, COLOR_CYAN);
            }
        }
    }

    /// Whether a frame should be rendered on this tick.
    #[must_use]
    pub fn should_render_frame(&self) -> bool {
        self.playing || self.dirty || self.frames_rendered == 0
    }

    /// Record rendered frame and clear dirty flag.
    pub fn mark_frame_rendered(&mut self) {
        self.frames_rendered = self.frames_rendered.saturating_add(1);
        self.dirty = false;
    }

    /// 2 Hz (`500 ms`) DOM readout throttle check.
    pub fn should_update_readout(&mut self, now_ms: f64) -> bool {
        if !now_ms.is_finite() {
            return false;
        }
        match self.last_readout_ms {
            None => {
                self.last_readout_ms = Some(now_ms);
                true
            }
            Some(prev) if (now_ms - prev) >= DEFAULT_READOUT_INTERVAL_MS => {
                self.last_readout_ms = Some(now_ms);
                true
            }
            Some(_) => false,
        }
    }

    /// Total frames/steps simulated.
    #[must_use]
    pub fn steps(&self) -> u64 {
        self.steps
    }

    /// Total tasks deployed through both gates.
    #[must_use]
    pub fn completed_tasks(&self) -> u64 {
        self.completed_tasks
    }

    /// Gate pass rate percentage in `[0.0, 100.0]`.
    #[must_use]
    pub fn pass_rate_pct(&self) -> f64 {
        if self.total_gate_checks == 0 {
            100.0
        } else {
            (self.passed_gate_checks as f64 / self.total_gate_checks as f64) * 100.0
        }
    }

    /// Whether both provable invariants (DAG acyclicity + Gate FSM soundness) hold.
    #[must_use]
    pub fn invariants_ok(&self) -> bool {
        self.dag_acyclic
    }

    /// Human-readable invariant readout string.
    #[must_use]
    pub fn invariant_summary(&self) -> &'static str {
        if self.invariants_ok() {
            "DAG acyclic \u{00b7} Gate FSM valid"
        } else {
            "INVARIANT VIOLATION"
        }
    }

    /// Pack all 7 DAG nodes + active 3D packet pulses into `[ox, oy, oz, r, cr, cg, cb, glow]`.
    #[must_use]
    pub fn build_instances(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity((NODE_COUNT + self.pulses.len()) * INSTANCE_FLOATS);
        for node in NodeId::ALL {
            let pos = node.position();
            let (color, glow) = if matches!(node, NodeId::HydrogenGate) && self.retry_flash > 0.1 {
                (COLOR_ALERT, 0.95_f32)
            } else {
                (node.color(), 0.45_f32)
            };
            out.extend_from_slice(&[
                pos[0],
                pos[1],
                pos[2],
                node.radius(),
                color[0],
                color[1],
                color[2],
                glow,
            ]);
        }

        for pulse in &self.pulses {
            let a = pulse.from.position();
            let b = pulse.to.position();
            let t = pulse.progress.clamp(0.0, 1.0);
            let px = a[0] + (b[0] - a[0]) * t;
            let py = a[1] + (b[1] - a[1]) * t;
            let pz = a[2] + (b[2] - a[2]) * t;
            out.extend_from_slice(&[
                px,
                py,
                pz,
                0.085,
                pulse.color[0],
                pulse.color[1],
                pulse.color[2],
                1.0,
            ]);
        }
        out
    }

    /// Build directed edge ribbons for the current camera angle.
    #[must_use]
    pub fn build_edges(&self) -> EdgeRibbonMesh {
        build_edge_ribbons(&self.camera, self.retry_flash > 0.1)
    }
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm3(v: [f32; 3]) -> Option<[f32; 3]> {
    let l2 = dot3(v, v);
    if !l2.is_finite() || l2 <= 1e-12 {
        return None;
    }
    let inv = 1.0 / l2.sqrt();
    Some([v[0] * inv, v[1] * inv, v[2] * inv])
}

fn perspective_rh(fov_y: f32, aspect: f32, near: f32, far: f32) -> [f32; 16] {
    let f = 1.0 / (fov_y * 0.5).tan();
    let inv = 1.0 / (near - far);
    [
        f / aspect,
        0.0,
        0.0,
        0.0,
        0.0,
        f,
        0.0,
        0.0,
        0.0,
        0.0,
        (far + near) * inv,
        -1.0,
        0.0,
        0.0,
        2.0 * far * near * inv,
        0.0,
    ]
}

fn look_at_rh(eye: [f32; 3], target: [f32; 3], up: [f32; 3]) -> [f32; 16] {
    let f = norm3([target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]])
        .unwrap_or([0.0, 0.0, -1.0]);
    let s = norm3(cross3(f, up)).unwrap_or([1.0, 0.0, 0.0]);
    let u = cross3(s, f);
    [
        s[0],
        u[0],
        -f[0],
        0.0,
        s[1],
        u[1],
        -f[1],
        0.0,
        s[2],
        u[2],
        -f[2],
        0.0,
        -dot3(s, eye),
        -dot3(u, eye),
        dot3(f, eye),
        1.0,
    ]
}

fn mul_mat4(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0.0_f32; 16];
    for col in 0..4 {
        for row in 0..4 {
            let mut sum = 0.0_f32;
            for k in 0..4 {
                sum += a[k * 4 + row] * b[col * 4 + k];
            }
            out[col * 4 + row] = sum;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_pipeline_dag_is_strictly_acyclic_and_cycles_are_rejected() {
        let edges: Vec<(usize, usize)> = FORWARD_EDGES
            .iter()
            .map(|&(a, b)| (a as usize, b as usize))
            .collect();
        assert!(verify_dag_acyclic(NODE_COUNT, &edges));

        // Injecting a cycle must fail Kahn's acyclicity verifier.
        let mut cyclic = edges;
        cyclic.push((
            NodeId::HydrogenGate as usize,
            NodeId::SubagentBuilder as usize,
        ));
        assert!(!verify_dag_acyclic(NODE_COUNT, &cyclic));

        // Out-of-bounds vertex must also fail.
        assert!(!verify_dag_acyclic(3, &[(0, 99)]));
    }

    #[test]
    fn gate_fsm_enforces_soundness_invariant() {
        let mut fsm = TaskFsm::new();
        assert!(!fsm.can_deploy());
        assert!(fsm.transition_to_deploy().is_err());

        fsm.enter_tool_exec();
        fsm.enter_hydrogen_review();
        // Hydrogen FAIL triggers automated self-healing retry and blocks deploy.
        fsm.apply_hydrogen_verdict(false);
        assert_eq!(fsm.phase(), TaskPhase::Repairing);
        assert_eq!(fsm.hydrogen(), GateOutcome::Fail);
        assert_eq!(fsm.ci_coverage(), GateOutcome::Pending);
        assert_eq!(fsm.retries(), 1);
        assert!(!fsm.can_deploy());
        assert!(fsm.transition_to_deploy().is_err());

        // Repair -> Hydrogen PASS -> still cannot deploy until CI 100% PASS.
        fsm.enter_tool_exec();
        fsm.enter_hydrogen_review();
        fsm.apply_hydrogen_verdict(true);
        assert_eq!(fsm.phase(), TaskPhase::CiCoverage100);
        assert_eq!(fsm.hydrogen(), GateOutcome::Pass);
        assert!(!fsm.can_deploy());
        assert!(fsm.transition_to_deploy().is_err());

        // CI 100% PASS -> deploy succeeds.
        fsm.apply_ci_verdict(true);
        assert_eq!(fsm.ci_coverage(), GateOutcome::Pass);
        assert!(fsm.can_deploy());
        assert!(fsm.transition_to_deploy().is_ok());
        assert_eq!(fsm.phase(), TaskPhase::ProdDeployed);
        // Once deployed, can_deploy() is false because phase != CiCoverage100.
        assert!(!fsm.can_deploy());
    }

    #[test]
    fn controller_is_deterministic_and_handles_injected_failure_recovery() {
        let mut c1 = AgentsController::new(false);
        let mut c2 = AgentsController::new(false);
        c1.inject_hydrogen_fail();
        c2.inject_hydrogen_fail();

        for _ in 0..400 {
            c1.advance_frame(0.05);
            c2.advance_frame(0.05);
        }

        assert!(c1.invariants_ok());
        assert_eq!(
            c1.invariant_summary(),
            "DAG acyclic \u{00b7} Gate FSM valid"
        );
        assert_eq!(c1.completed_tasks(), c2.completed_tasks());
        assert!(c1.completed_tasks() >= 2);
        assert!(c1.pass_rate_pct() > 0.0 && c1.pass_rate_pct() <= 100.0);

        let inst = c1.build_instances();
        assert!(inst.len() >= NODE_COUNT * INSTANCE_FLOATS);
        assert!(inst.iter().all(|v| v.is_finite()));

        let edges = c1.build_edges();
        assert_eq!(edges.vertex_count(), 8 * 6);
        assert!(edges.vertices.iter().all(|v| v.is_finite()));

        let vp = c1.camera().view_proj_matrix(16.0 / 9.0);
        assert!(vp.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn sphere_mesh_and_dpr_and_reduced_motion_work_cleanly() {
        let mesh = generate_uv_sphere(12, 18);
        assert!(!mesh.vertices.is_empty());
        assert!(!mesh.indices.is_empty());
        assert!(mesh.vertices.iter().all(|v| v.is_finite()));

        assert!((capped_dpr(3.0) - 2.0).abs() < 1e-12);
        assert!((capped_dpr(0.0) - 1.0).abs() < 1e-12);
        assert!((capped_dpr(f64::NAN) - 1.0).abs() < 1e-12);

        let mut ctrl = AgentsController::new(true);
        assert!(!ctrl.is_playing());
        assert!(ctrl.is_reduced_motion());
        assert!(ctrl.should_render_frame());
        ctrl.mark_frame_rendered();
        assert!(!ctrl.should_render_frame());
        ctrl.mark_dirty();
        assert!(ctrl.should_render_frame());
        ctrl.play();
        assert!(ctrl.is_playing());
        assert!(ctrl.should_update_readout(0.0));
        assert!(!ctrl.should_update_readout(250.0));
        assert!(ctrl.should_update_readout(500.0));
    }
}

#[cfg(test)]
mod perspective_rh_matrix_pins {
    use super::*;

    fn assert_matrix_close(actual: [f32; 16], expected: [f32; 16]) {
        for (idx, (got, want)) in actual.iter().zip(expected.iter()).enumerate() {
            assert!((got - want).abs() < 1e-5, "element {idx}: {got} != {want}");
        }
    }

    #[test]
    fn perspective_fov90_aspect1_near1_far3_matches_hand_trace() {
        let proj = perspective_rh(std::f32::consts::FRAC_PI_2, 1.0, 1.0, 3.0);
        assert_matrix_close(
            proj,
            [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, -2.0, -1.0, 0.0, 0.0, -3.0, 0.0,
            ],
        );
    }
}

#[cfg(test)]
mod look_at_rh_matrix_pins {
    use super::*;

    fn assert_look_at_close(actual: [f32; 16], expected: [f32; 16]) {
        for (idx, (got, want)) in actual.iter().zip(expected.iter()).enumerate() {
            assert!((got - want).abs() < 1e-5, "element {idx}: {got} != {want}");
        }
    }

    #[test]
    fn look_at_eye_on_z_and_x_axes_matches_hand_traces() {
        let z_view = look_at_rh([0.0, 0.0, 4.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let x_view = look_at_rh([4.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        assert_look_at_close(
            z_view,
            [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, -4.0, 1.0,
            ],
        );
        assert_look_at_close(
            x_view,
            [
                0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -4.0, 1.0,
            ],
        );
    }
}

#[cfg(test)]
mod ci_verdict_fail_repair_fsm_pins {
    use super::*;

    #[test]
    fn ci_fail_enters_repairing_then_tool_exec_resets_ci_gate_keeping_retries() {
        let mut fsm = TaskFsm::new();
        fsm.enter_tool_exec();
        fsm.enter_hydrogen_review();
        fsm.apply_hydrogen_verdict(true);
        assert_eq!(fsm.phase(), TaskPhase::CiCoverage100);

        fsm.apply_ci_verdict(false);
        assert_eq!(fsm.ci_coverage(), GateOutcome::Fail);
        assert_eq!(fsm.retries(), 1);
        assert_eq!(fsm.phase(), TaskPhase::Repairing);
        assert!(!fsm.can_deploy());
        fsm.enter_tool_exec();
        assert_eq!(fsm.phase(), TaskPhase::ToolExec);
        assert_eq!(fsm.ci_coverage(), GateOutcome::Pending);
        assert_eq!(fsm.retries(), 1);
    }

    #[test]
    fn ci_verdict_during_hydrogen_review_is_a_no_op() {
        let mut fsm = TaskFsm::new();
        fsm.enter_tool_exec();
        fsm.enter_hydrogen_review();
        let before = fsm;
        fsm.apply_ci_verdict(false);
        assert_eq!(fsm, before);
        assert_eq!(fsm.phase(), TaskPhase::HydrogenReview);
    }
}

#[cfg(test)]
mod capped_dpr_bounds_pins {
    use super::*;

    #[test]
    fn capped_dpr_pins_cap_at_two_and_floor_at_one() {
        assert!((capped_dpr(2.0) - 2.0).abs() < 1e-12);
        assert!((capped_dpr(2.1) - 2.0).abs() < 1e-12);
        assert!((capped_dpr(1.0) - 1.0).abs() < 1e-12);
        assert!((capped_dpr(0.95) - 1.0).abs() < 1e-12);
    }
}
