//! Strictly reactive notebook DAG (`Source` -> `Transform` -> `View`) with
//! cycle-refusing topological sort and acyclic `SelectionMask` bitset.

/// Reactive node kind in the notebook DAG.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    SourceDataset,
    SourceParam,
    SourceSelection,
    Transform,
    ViewPlot,
    ViewTable,
    ViewAssertion,
    ViewProse,
}

/// Compact row-index bitset written by brush interactions into a `SourceSelection` node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionMask {
    len: usize,
    words: Vec<u64>,
}

impl SelectionMask {
    /// Create a selection mask for `len` rows, initially all selected.
    pub fn all_selected(len: usize) -> Self {
        let mut words = vec![u64::MAX; len.div_ceil(64)];
        if !words.is_empty() && !len.is_multiple_of(64) {
            let rem = len % 64;
            let last = words.len() - 1;
            words[last] = (1u64 << rem) - 1;
        }
        Self { len, words }
    }

    /// Create an empty selection mask for `len` rows.
    pub fn empty(len: usize) -> Self {
        Self {
            len,
            words: vec![0u64; len.div_ceil(64)],
        }
    }

    /// Total row capacity.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether capacity is zero.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Mark row `idx` as selected (ignored if out of range).
    pub fn select(&mut self, idx: usize) {
        if idx < self.len {
            self.words[idx / 64] |= 1u64 << (idx % 64);
        }
    }

    /// Test whether row `idx` is selected.
    pub fn is_selected(&self, idx: usize) -> bool {
        if idx >= self.len {
            return false;
        }
        (self.words[idx / 64] & (1u64 << (idx % 64))) != 0
    }

    /// Count selected rows.
    pub fn selected_count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }
}

/// One node in the reactive notebook DAG.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DagNode {
    pub id: String,
    pub kind: NodeKind,
    pub deps: Vec<String>,
}

/// Strictly acyclic reactive notebook graph.
#[derive(Clone, Debug, Default)]
pub struct DagGraph {
    nodes: Vec<DagNode>,
}

impl DagGraph {
    /// Create an empty DAG.
    pub fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    /// Add a node; rejects duplicate IDs.
    pub fn add_node(
        &mut self,
        id: impl Into<String>,
        kind: NodeKind,
        deps: &[&str],
    ) -> Result<(), String> {
        let id_str = id.into();
        if self.nodes.iter().any(|n| n.id == id_str) {
            return Err("duplicate DAG node".into());
        }
        self.nodes.push(DagNode {
            id: id_str,
            kind,
            deps: deps.iter().map(|d| (*d).to_string()).collect(),
        });
        Ok(())
    }

    /// Borrow all nodes in declaration order.
    pub fn nodes(&self) -> &[DagNode] {
        &self.nodes
    }

    /// Topological execution order via Kahn's algorithm; refuses cycles and missing deps.
    pub fn toposort(&self) -> Result<Vec<usize>, String> {
        let n = self.nodes.len();
        let mut indegree = vec![0usize; n];
        let mut adj = vec![Vec::<usize>::new(); n];
        for (i, node) in self.nodes.iter().enumerate() {
            for dep in &node.deps {
                let Some(dep_idx) = self.nodes.iter().position(|other| &other.id == dep) else {
                    return Err("node depends on missing dep".into());
                };
                adj[dep_idx].push(i);
                indegree[i] += 1;
            }
        }
        let mut ready: Vec<usize> = (0..n).filter(|&i| indegree[i] == 0).collect();
        let mut order = Vec::with_capacity(n);
        let mut head = 0;
        while head < ready.len() {
            let u = ready[head];
            head += 1;
            order.push(u);
            for &v in &adj[u] {
                indegree[v] -= 1;
                if indegree[v] == 0 {
                    ready.push(v);
                }
            }
        }
        if order.len() != n {
            return Err("cycle detected in notebook reactive DAG".into());
        }
        Ok(order)
    }

    /// Execute reactive DAG stages in topological order.
    pub fn run(&self, stages: &mut dyn DagStages) {
        for idx in self.toposort().unwrap_or_default() {
            dispatch_stage(self.nodes[idx].kind, stages);
        }
    }
}

fn dispatch_stage(kind: NodeKind, stages: &mut dyn DagStages) {
    match kind {
        NodeKind::Transform => stages.transform(),
        NodeKind::ViewPlot => stages.view_plot(),
        NodeKind::ViewTable => stages.view_table(),
        NodeKind::ViewAssertion => stages.view_assertion(),
        _ => {}
    }
}

/// Stage callbacks invoked by [`DagGraph::run`] in topological order.
pub trait DagStages {
    fn transform(&mut self);
    fn view_plot(&mut self);
    fn view_table(&mut self);
    fn view_assertion(&mut self);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_mask_tracks_bits_cleanly() {
        let all = SelectionMask::all_selected(70);
        assert_eq!(all.len(), 70);
        assert!(!all.is_empty());
        assert_eq!(all.selected_count(), 70);
        assert!(all.is_selected(69));
        assert!(!all.is_selected(70));

        let mut empty = SelectionMask::empty(10);
        assert_eq!(empty.selected_count(), 0);
        empty.select(3);
        empty.select(99);
        assert!(empty.is_selected(3));
        assert_eq!(empty.selected_count(), 1);
        assert!(SelectionMask::all_selected(0).is_empty());
    }

    #[test]
    fn dag_toposort_orders_valid_graph_and_refuses_cycles() {
        let mut g = DagGraph::new();
        g.add_node("data", NodeKind::SourceDataset, &[]).unwrap();
        g.add_node("param", NodeKind::SourceParam, &[]).unwrap();
        g.add_node("sel", NodeKind::SourceSelection, &[]).unwrap();
        g.add_node("xform", NodeKind::Transform, &["data", "param", "sel"])
            .unwrap();
        g.add_node("plot", NodeKind::ViewPlot, &["xform"]).unwrap();
        assert_eq!(g.nodes().len(), 5);
        assert!(g.add_node("data", NodeKind::SourceDataset, &[]).is_err());

        let order = g.toposort().expect("acyclic");
        assert_eq!(order.len(), 5);
        assert_eq!(order[4], 4);

        let mut missing = DagGraph::new();
        missing
            .add_node("a", NodeKind::Transform, &["ghost"])
            .unwrap();
        assert!(missing.toposort().is_err());

        let mut cyc = DagGraph::new();
        cyc.add_node("a", NodeKind::Transform, &["b"]).unwrap();
        cyc.add_node("b", NodeKind::Transform, &["a"]).unwrap();
        assert!(cyc.toposort().is_err());
    }
}

#[cfg(test)]
mod ticket_501_run_order_and_mask_64_pins {
    use super::*;
    struct Recorder(Vec<&'static str>);
    impl DagStages for Recorder {
        fn transform(&mut self) {
            self.0.push("xform");
        }
        fn view_plot(&mut self) {
            self.0.push("plot");
        }
        fn view_table(&mut self) {
            self.0.push("table");
        }
        fn view_assertion(&mut self) {
            self.0.push("assert");
        }
    }
    #[test]
    fn run_skips_cycles_and_dispatches_views_in_ready_order() {
        let mut rec = Recorder(Vec::new());
        let mut cyc = DagGraph::new();
        cyc.add_node("a", NodeKind::Transform, &["b"]).unwrap();
        cyc.add_node("b", NodeKind::ViewPlot, &["a"]).unwrap();
        cyc.run(&mut rec);
        assert!(rec.0.is_empty());
        // Kahn ready queue: data(0), prose(5), x(1), p(2), t(3), a(4).
        let mut g = DagGraph::new();
        g.add_node("data", NodeKind::SourceDataset, &[]).unwrap();
        g.add_node("x", NodeKind::Transform, &["data"]).unwrap();
        g.add_node("p", NodeKind::ViewPlot, &["x"]).unwrap();
        g.add_node("t", NodeKind::ViewTable, &["x"]).unwrap();
        g.add_node("a", NodeKind::ViewAssertion, &["t"]).unwrap();
        g.add_node("prose", NodeKind::ViewProse, &[]).unwrap();
        g.run(&mut rec);
        assert_eq!(rec.0, ["xform", "plot", "table", "assert"]);
    }
    #[test]
    fn selection_mask_pins_64_row_boundary() {
        let full = SelectionMask::all_selected(64);
        assert_eq!(full.selected_count(), 64);
        assert!(full.is_selected(63) && !full.is_selected(64));
        let mut one = SelectionMask::empty(64);
        one.select(63);
        one.select(64);
        assert_eq!(one.selected_count(), 1);
        assert!(one.is_selected(63));
    }
}

#[cfg(test)]
mod ticket_663_diamond_toposort_order {
    use super::*;
    #[test]
    fn diamond_graph_toposorts_in_fifo_ready_order() {
        let mut g = DagGraph::new();
        g.add_node("a", NodeKind::SourceDataset, &[]).unwrap();
        g.add_node("b", NodeKind::Transform, &["a"]).unwrap();
        g.add_node("c", NodeKind::Transform, &["a"]).unwrap();
        g.add_node("d", NodeKind::ViewPlot, &["b", "c"]).unwrap();
        // indegree 0,1,1,2; ready queue FIFO: a, then b and c, then d.
        assert_eq!(g.toposort(), Ok(vec![0, 1, 2, 3]));
    }
}
