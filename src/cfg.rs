//! Structured control-flow graph construction and analysis for HolyC functions.
//!
//! This is an AST-derived analysis CFG, not yet the machine-level IR used by
//! code generation. Each control statement is a basic-block terminator; simple
//! statements are grouped into straight-line blocks.
use crate::ast::{FnDecl, Stmt, StmtKind};
use std::collections::{BTreeSet, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasicBlock {
    pub id: usize,
    pub label: String,
    pub successors: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlFlowGraph {
    pub entry: usize,
    pub exit: usize,
    pub blocks: Vec<BasicBlock>,
}

impl ControlFlowGraph {
    pub fn from_function(function: &FnDecl) -> Self {
        Builder::new().build(&function.body)
    }

    /// Graphviz DOT rendering (`dot -Tsvg`). Unreachable blocks are drawn dashed.
    pub fn to_dot(&self, name: &str) -> String {
        let reachable: BTreeSet<usize> = self.reachable().into_iter().collect();
        let esc = |t: &str| t.replace('\\', "\\\\").replace('"', "\\\"");
        let mut out = format!("digraph \"{}\" {{\n  node [shape=box];\n", esc(name));
        for b in &self.blocks {
            let style = if reachable.contains(&b.id) {
                ""
            } else {
                ", style=dashed"
            };
            let extra = if b.id == self.entry || b.id == self.exit {
                ", peripheries=2"
            } else {
                ""
            };
            out.push_str(&format!(
                "  b{} [label=\"{}: {}\"{}{}];\n",
                b.id,
                b.id,
                esc(&b.label),
                style,
                extra
            ));
        }
        for b in &self.blocks {
            for t in &b.successors {
                out.push_str(&format!("  b{} -> b{};\n", b.id, t));
            }
        }
        out.push_str("}\n");
        out
    }

    /// Blocks reachable from the entry, in deterministic breadth-first order.
    pub fn reachable(&self) -> Vec<usize> {
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::from([self.entry]);
        let mut order = Vec::new();
        while let Some(id) = queue.pop_front() {
            if id >= self.blocks.len() || !seen.insert(id) {
                continue;
            }
            order.push(id);
            for next in &self.blocks[id].successors {
                queue.push_back(*next);
            }
        }
        order
    }

    /// Iterative dominator sets. An entry block dominates only itself.
    pub fn dominators(&self) -> Vec<BTreeSet<usize>> {
        let n = self.blocks.len();
        let reachable: BTreeSet<usize> = self.reachable().into_iter().collect();
        let mut predecessors = vec![Vec::new(); n];
        for (from, block) in self.blocks.iter().enumerate() {
            for &to in &block.successors {
                if to < n {
                    predecessors[to].push(from);
                }
            }
        }
        let mut dom = vec![BTreeSet::new(); n];
        for id in &reachable {
            dom[*id] = if *id == self.entry {
                BTreeSet::from([*id])
            } else {
                reachable.clone()
            };
        }
        loop {
            let mut changed = false;
            for id in reachable.iter().copied().filter(|id| *id != self.entry) {
                let preds: Vec<usize> = predecessors[id]
                    .iter()
                    .copied()
                    .filter(|p| reachable.contains(p))
                    .collect();
                let mut next = if let Some(first) = preds.first() {
                    dom[*first].clone()
                } else {
                    BTreeSet::new()
                };
                for pred in preds.iter().skip(1) {
                    next = next.intersection(&dom[*pred]).copied().collect();
                }
                next.insert(id);
                if next != dom[id] {
                    dom[id] = next;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        dom
    }

    pub fn unreachable_blocks(&self) -> Vec<usize> {
        let reachable: BTreeSet<usize> = self.reachable().into_iter().collect();
        (0..self.blocks.len())
            .filter(|id| !reachable.contains(id))
            .collect()
    }

    /// Validate block identities, entry/exit indices, and all CFG edges.
    pub fn validate(&self) -> Vec<String> {
        let n = self.blocks.len();
        let mut errors = Vec::new();
        if self.entry >= n {
            errors.push(format!("entry block {} is out of range", self.entry));
        }
        if self.exit >= n {
            errors.push(format!("exit block {} is out of range", self.exit));
        }
        for (index, block) in self.blocks.iter().enumerate() {
            if block.id != index {
                errors.push(format!("block at index {index} has id {}", block.id));
            }
            let mut seen = BTreeSet::new();
            for &to in &block.successors {
                if to >= n {
                    errors.push(format!("edge {index}->{to} targets a missing block"));
                }
                if !seen.insert(to) {
                    errors.push(format!("block {index} has duplicate edge to {to}"));
                }
            }
        }
        errors
    }

    /// Predecessor lists indexed by block id. Invalid edges are ignored.
    pub fn predecessors(&self) -> Vec<Vec<usize>> {
        let mut result = vec![Vec::new(); self.blocks.len()];
        for (from, block) in self.blocks.iter().enumerate() {
            for &to in &block.successors {
                if to < result.len() && !result[to].contains(&from) {
                    result[to].push(from);
                }
            }
        }
        result
    }

    pub fn is_reachable(&self, block: usize) -> bool {
        self.reachable().contains(&block)
    }
    pub fn reachable_count(&self) -> usize {
        self.reachable().len()
    }
    pub fn edge_count(&self) -> usize {
        self.blocks
            .iter()
            .map(|b| {
                b.successors
                    .iter()
                    .filter(|&&x| x < self.blocks.len())
                    .count()
            })
            .sum()
    }
    pub fn branch_blocks(&self) -> Vec<usize> {
        self.blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| b.successors.len() > 1)
            .map(|(i, _)| i)
            .collect()
    }
    pub fn terminal_blocks(&self) -> Vec<usize> {
        self.blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| b.successors.is_empty())
            .map(|(i, _)| i)
            .collect()
    }
    pub fn exit_blocks(&self) -> Vec<usize> {
        self.terminal_blocks()
    }
    pub fn max_successor_count(&self) -> usize {
        self.blocks
            .iter()
            .map(|b| b.successors.len())
            .max()
            .unwrap_or(0)
    }
    pub fn cyclomatic_complexity(&self) -> usize {
        let n = self.blocks.len();
        if n == 0 {
            return 0;
        }
        let preds = self.predecessors();
        let mut seen = BTreeSet::new();
        let mut components = 0usize;
        for start in 0..n {
            if !seen.insert(start) {
                continue;
            }
            components += 1;
            let mut queue = VecDeque::from([start]);
            while let Some(node) = queue.pop_front() {
                for &next in &self.blocks[node].successors {
                    if next < n && seen.insert(next) {
                        queue.push_back(next);
                    }
                }
                for &prev in &preds[node] {
                    if seen.insert(prev) {
                        queue.push_back(prev);
                    }
                }
            }
        }
        self.edge_count()
            .saturating_sub(n)
            .saturating_add(2 * components)
    }

    /// Post-dominators over nodes that can reach the designated exit.
    pub fn post_dominators(&self) -> Vec<BTreeSet<usize>> {
        let n = self.blocks.len();
        let mut can_exit = BTreeSet::new();
        let preds = self.predecessors();
        let mut queue = VecDeque::from([self.exit]);
        while let Some(id) = queue.pop_front() {
            if id >= n || !can_exit.insert(id) {
                continue;
            }
            for &p in &preds[id] {
                queue.push_back(p);
            }
        }
        let mut post = vec![BTreeSet::new(); n];
        for id in can_exit.iter().copied() {
            post[id] = if id == self.exit {
                BTreeSet::from([id])
            } else {
                can_exit.clone()
            };
        }
        loop {
            let mut changed = false;
            for id in can_exit.iter().copied().filter(|&x| x != self.exit) {
                let succ: Vec<usize> = self.blocks[id]
                    .successors
                    .iter()
                    .copied()
                    .filter(|x| can_exit.contains(x))
                    .collect();
                let mut next = if let Some(first) = succ.first() {
                    post[*first].clone()
                } else {
                    BTreeSet::new()
                };
                for other in succ.iter().skip(1) {
                    next = next.intersection(&post[*other]).copied().collect();
                }
                next.insert(id);
                if next != post[id] {
                    post[id] = next;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        post
    }

    /// Immediate dominator for each block (None for entry/unreachable blocks).
    pub fn immediate_dominators(&self) -> Vec<Option<usize>> {
        let dom = self.dominators();
        let mut result = vec![None; self.blocks.len()];
        for id in 0..self.blocks.len() {
            if id == self.entry || dom[id].is_empty() {
                continue;
            }
            result[id] = dom[id]
                .iter()
                .copied()
                .filter(|&d| d != id)
                .find(|&candidate| {
                    dom[id].iter().all(|&other| {
                        other == id || other == candidate || dom[candidate].contains(&other)
                    })
                });
        }
        result
    }

    /// Dominance frontier for each block, suitable as input to SSA Phi placement.
    pub fn dominance_frontiers(&self) -> Vec<BTreeSet<usize>> {
        let n = self.blocks.len();
        let preds = self.predecessors();
        let dom = self.dominators();
        let idom = self.immediate_dominators();
        let mut frontier = vec![BTreeSet::new(); n];
        for block in 0..n {
            if preds[block].len() < 2 {
                continue;
            }
            for &pred in &preds[block] {
                if pred >= n || dom[pred].is_empty() {
                    continue;
                }
                let stop = idom[block];
                let mut runner = Some(pred);
                while runner.is_some() && runner != stop {
                    let r = runner.unwrap();
                    frontier[r].insert(block);
                    runner = idom[r];
                }
            }
        }
        frontier
    }

    pub fn dominator_tree(&self) -> Vec<Vec<usize>> {
        let idom = self.immediate_dominators();
        let mut tree = vec![Vec::new(); self.blocks.len()];
        for (node, parent) in idom.into_iter().enumerate() {
            if let Some(parent) = parent {
                if parent < tree.len() {
                    tree[parent].push(node);
                }
            }
        }
        tree
    }

    /// Deterministic reverse postorder of reachable blocks.
    pub fn reverse_postorder(&self) -> Vec<usize> {
        fn visit(
            g: &ControlFlowGraph,
            id: usize,
            seen: &mut BTreeSet<usize>,
            out: &mut Vec<usize>,
        ) {
            if id >= g.blocks.len() || !seen.insert(id) {
                return;
            }
            for &next in &g.blocks[id].successors {
                visit(g, next, seen, out);
            }
            out.push(id);
        }
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        visit(self, self.entry, &mut seen, &mut out);
        out.reverse();
        out
    }

    pub fn back_edges(&self) -> Vec<(usize, usize)> {
        let dom = self.dominators();
        let mut edges = Vec::new();
        for (from, block) in self.blocks.iter().enumerate() {
            for &to in &block.successors {
                if to < dom.len() && dom[from].contains(&to) {
                    edges.push((from, to));
                }
            }
        }
        edges
    }
    pub fn has_cycles(&self) -> bool {
        !self.back_edges().is_empty()
    }
    pub fn loop_headers(&self) -> Vec<usize> {
        let mut headers: BTreeSet<usize> = self.back_edges().into_iter().map(|(_, h)| h).collect();
        headers.retain(|h| *h < self.blocks.len());
        headers.into_iter().collect()
    }

    /// Natural loop for a back-edge, including its header and all reverse-reachable predecessors.
    pub fn natural_loop(&self, tail: usize, header: usize) -> BTreeSet<usize> {
        let n = self.blocks.len();
        let mut result = BTreeSet::new();
        if tail >= n || header >= n {
            return result;
        }
        result.insert(header);
        result.insert(tail);
        let preds = self.predecessors();
        let dom = self.dominators();
        let mut stack = vec![tail];
        while let Some(node) = stack.pop() {
            for &pred in &preds[node] {
                // A natural-loop member must be dominated by its header.
                if pred < dom.len()
                    && dom[pred].contains(&header)
                    && result.insert(pred)
                    && pred != header
                {
                    stack.push(pred);
                }
            }
        }
        result
    }

    pub fn loop_depths(&self) -> Vec<usize> {
        let mut depths = vec![0; self.blocks.len()];
        for (tail, header) in self.back_edges() {
            for node in self.natural_loop(tail, header) {
                depths[node] += 1;
            }
        }
        depths
    }

    /// Strongly connected components (Kosaraju), including isolated/unreachable blocks.
    pub fn strongly_connected_components(&self) -> Vec<Vec<usize>> {
        fn dfs(g: &ControlFlowGraph, v: usize, seen: &mut BTreeSet<usize>, order: &mut Vec<usize>) {
            if v >= g.blocks.len() || !seen.insert(v) {
                return;
            }
            for &w in &g.blocks[v].successors {
                dfs(g, w, seen, order);
            }
            order.push(v);
        }
        let mut seen = BTreeSet::new();
        let mut order = Vec::new();
        for v in 0..self.blocks.len() {
            dfs(self, v, &mut seen, &mut order);
        }
        let preds = self.predecessors();
        seen.clear();
        let mut components = Vec::new();
        while let Some(v) = order.pop() {
            if !seen.insert(v) {
                continue;
            }
            let mut component = Vec::new();
            let mut stack = vec![v];
            while let Some(x) = stack.pop() {
                component.push(x);
                for &p in &preds[x] {
                    if seen.insert(p) {
                        stack.push(p);
                    }
                }
            }
            component.sort_unstable();
            components.push(component);
        }
        components
    }

    pub fn block_label(&self, id: usize) -> Option<&str> {
        self.blocks.get(id).map(|b| b.label.as_str())
    }
    pub fn successors_of(&self, id: usize) -> Option<&[usize]> {
        self.blocks.get(id).map(|b| b.successors.as_slice())
    }
    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }
    pub fn is_entry(&self, id: usize) -> bool {
        id == self.entry && id < self.blocks.len()
    }
    pub fn is_exit(&self, id: usize) -> bool {
        id == self.exit && id < self.blocks.len()
    }
    pub fn is_branch(&self, id: usize) -> bool {
        self.blocks.get(id).is_some_and(|b| b.successors.len() > 1)
    }
    pub fn successor_count(&self, id: usize) -> Option<usize> {
        self.blocks.get(id).map(|b| b.successors.len())
    }
    pub fn has_unreachable_blocks(&self) -> bool {
        !self.unreachable_blocks().is_empty()
    }
    pub fn all_blocks_reachable(&self) -> bool {
        self.reachable_count() == self.blocks.len()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlFlowMetrics {
    pub blocks: usize,
    pub edges: usize,
    pub reachable_blocks: usize,
    pub unreachable_blocks: usize,
    pub branch_blocks: usize,
    pub terminal_blocks: usize,
    pub cyclomatic_complexity: usize,
    pub loop_headers: usize,
    pub strongly_connected_components: usize,
}
impl ControlFlowGraph {
    pub fn metrics(&self) -> ControlFlowMetrics {
        ControlFlowMetrics {
            blocks: self.blocks.len(),
            edges: self.edge_count(),
            reachable_blocks: self.reachable_count(),
            unreachable_blocks: self.unreachable_blocks().len(),
            branch_blocks: self.branch_blocks().len(),
            terminal_blocks: self.terminal_blocks().len(),
            cyclomatic_complexity: self.cyclomatic_complexity(),
            loop_headers: self.loop_headers().len(),
            strongly_connected_components: self.strongly_connected_components().len(),
        }
    }
}

#[derive(Clone, Copy)]
struct LoopTargets {
    continue_to: usize,
    break_to: usize,
}
struct Builder {
    blocks: Vec<BasicBlock>,
    exit: Option<usize>,
}
impl Builder {
    fn new() -> Self {
        Self {
            blocks: Vec::new(),
            exit: None,
        }
    }
    fn block(&mut self, label: impl Into<String>) -> usize {
        let id = self.blocks.len();
        self.blocks.push(BasicBlock {
            id,
            label: label.into(),
            successors: Vec::new(),
        });
        id
    }
    fn edge(&mut self, from: usize, to: usize) {
        if !self.blocks[from].successors.contains(&to) {
            self.blocks[from].successors.push(to);
        }
    }
    fn connect(&mut self, incoming: &[usize], to: usize) {
        for &from in incoming {
            self.edge(from, to);
        }
    }
    fn build(mut self, body: &[Stmt]) -> ControlFlowGraph {
        let entry = self.block("entry");
        let exit = self.block("exit");
        self.exit = Some(exit);
        let tails = self.list(body, vec![entry], None, None);
        self.connect(&tails, exit);
        ControlFlowGraph {
            entry,
            exit,
            blocks: self.blocks,
        }
    }
    fn list(
        &mut self,
        stmts: &[Stmt],
        mut incoming: Vec<usize>,
        lp: Option<LoopTargets>,
        switch_break: Option<usize>,
    ) -> Vec<usize> {
        for stmt in stmts {
            if incoming.is_empty() {
                // Preserve dead source blocks so unreachable-code diagnostics can report them.
                let dead = self.block("unreachable source");
                incoming = vec![dead];
            }
            match &stmt.kind {
                StmtKind::Block(inner) | StmtKind::Lock(inner) => {
                    incoming = self.list(inner, incoming, lp, switch_break)
                }
                StmtKind::If {
                    then_branch,
                    else_branch,
                    ..
                } => {
                    let cond = self.block("if condition");
                    self.connect(&incoming, cond);
                    let then_entry = self.block("if.then");
                    self.edge(cond, then_entry);
                    let then_tails = self.list(then_branch, vec![then_entry], lp, switch_break);
                    let else_entry = self.block("if.else");
                    self.edge(cond, else_entry);
                    let else_tails = if let Some(body) = else_branch {
                        self.list(body, vec![else_entry], lp, switch_break)
                    } else {
                        vec![else_entry]
                    };
                    let merge = self.block("if.merge");
                    self.connect(&then_tails, merge);
                    self.connect(&else_tails, merge);
                    incoming = vec![merge];
                }
                StmtKind::While { body, .. } => {
                    let cond = self.block("while condition");
                    self.connect(&incoming, cond);
                    let after = self.block("while exit");
                    self.edge(cond, after);
                    let body_entry = self.block("while.body");
                    self.edge(cond, body_entry);
                    let tails = self.list(
                        body,
                        vec![body_entry],
                        Some(LoopTargets {
                            continue_to: cond,
                            break_to: after,
                        }),
                        None,
                    );
                    self.connect(&tails, cond);
                    incoming = vec![after];
                }
                StmtKind::DoWhile { body, .. } => {
                    let body_entry = self.block("do.body");
                    self.connect(&incoming, body_entry);
                    let cond = self.block("do condition");
                    let after = self.block("do exit");
                    self.edge(cond, body_entry);
                    self.edge(cond, after);
                    let tails = self.list(
                        body,
                        vec![body_entry],
                        Some(LoopTargets {
                            continue_to: cond,
                            break_to: after,
                        }),
                        None,
                    );
                    self.connect(&tails, cond);
                    incoming = vec![after];
                }
                StmtKind::For {
                    init, body, step, ..
                } => {
                    if let Some(init) = init {
                        incoming = self.list(
                            std::slice::from_ref(init.as_ref()),
                            incoming,
                            lp,
                            switch_break,
                        );
                    }
                    let cond = self.block("for condition");
                    self.connect(&incoming, cond);
                    let after = self.block("for exit");
                    self.edge(cond, after);
                    let step_block = self.block(if step.is_some() {
                        "for step"
                    } else {
                        "for backedge"
                    });
                    let body_entry = self.block("for.body");
                    self.edge(cond, body_entry);
                    let tails = self.list(
                        body,
                        vec![body_entry],
                        Some(LoopTargets {
                            continue_to: step_block,
                            break_to: after,
                        }),
                        None,
                    );
                    self.connect(&tails, step_block);
                    self.edge(step_block, cond);
                    incoming = vec![after];
                }
                StmtKind::Switch { cases, .. } => {
                    let dispatch = self.block("switch dispatch");
                    self.connect(&incoming, dispatch);
                    let after = self.block("switch exit");
                    let mut fallthrough = Vec::new();
                    for (_, body) in cases {
                        let case = self.block("switch case");
                        self.edge(dispatch, case);
                        self.connect(&fallthrough, case);
                        fallthrough = self.list(body, vec![case], lp, Some(after));
                    }
                    self.connect(&fallthrough, after);
                    self.edge(dispatch, after);
                    incoming = vec![after];
                }
                StmtKind::Try { body, catch_body } => {
                    // Any statement in the try body may throw into catch;
                    // approximate with an edge from try entry to catch.
                    let entry = self.block("try");
                    self.connect(&incoming, entry);
                    let catch = self.block("catch");
                    self.edge(entry, catch);
                    let mut out = self.list(body, vec![entry], lp, switch_break);
                    out.extend(self.list(catch_body, vec![catch], lp, switch_break));
                    incoming = out;
                }
                StmtKind::Throw(_) => {
                    let b = self.block("throw");
                    self.connect(&incoming, b);
                    incoming.clear();
                }
                StmtKind::Break => {
                    let b = self.block("break");
                    self.connect(&incoming, b);
                    if let Some(target) = switch_break.or(lp.as_ref().map(|x| x.break_to)) {
                        self.edge(b, target);
                    }
                    incoming.clear();
                }
                StmtKind::Continue => {
                    let b = self.block("continue");
                    self.connect(&incoming, b);
                    if let Some(target) = lp.as_ref().map(|x| x.continue_to) {
                        self.edge(b, target);
                    }
                    incoming.clear();
                }
                StmtKind::Return(_) => {
                    let b = self.block("return");
                    self.connect(&incoming, b);
                    if let Some(exit) = self.exit {
                        self.edge(b, exit);
                    }
                    incoming.clear();
                }
                _ => {
                    let b = self.block("statement");
                    self.connect(&incoming, b);
                    incoming = vec![b];
                }
            }
        }
        incoming
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Type;
    fn function(body: Vec<StmtKind>) -> FnDecl {
        FnDecl {
            name: "f".into(),
            ret: Type::I64,
            params: vec![],
            body: body.into_iter().map(Stmt::from).collect(),
            is_extern: false,
        }
    }
    #[test]
    fn straight_line_graph_reaches_exit() {
        let cfg = ControlFlowGraph::from_function(&function(vec![StmtKind::Return(None)]));
        assert!(cfg.reachable().contains(&cfg.exit));
        assert!(cfg.unreachable_blocks().is_empty());
    }
    #[test]
    fn statements_after_return_are_reported_unreachable() {
        let cfg = ControlFlowGraph::from_function(&function(vec![
            StmtKind::Return(None),
            StmtKind::ExprStmt(crate::ast::ExprKind::IntLit(7)),
        ]));
        assert!(!cfg.unreachable_blocks().is_empty());
    }
    #[test]
    fn if_else_has_two_paths_and_merge() {
        let cfg = ControlFlowGraph::from_function(&function(vec![StmtKind::If {
            cond: crate::ast::ExprKind::BoolLit(true),
            then_branch: vec![StmtKind::Break.into()],
            else_branch: Some(vec![]),
        }]));
        assert!(cfg.blocks.iter().any(|b| b.label == "if.merge"));
        assert!(cfg.blocks.iter().any(|b| b.label == "if.else"));
    }
    #[test]
    fn loop_has_backedge_dominator_data() {
        let cfg = ControlFlowGraph::from_function(&function(vec![StmtKind::While {
            cond: crate::ast::ExprKind::BoolLit(true),
            body: vec![StmtKind::Continue.into()],
        }]));
        let dom = cfg.dominators();
        assert_eq!(dom.len(), cfg.blocks.len());
        assert!(cfg.blocks.iter().any(|b| b.label == "while condition"));
    }
    #[test]
    fn cfg_validation_detects_invalid_edges_and_ids() {
        let mut cfg = ControlFlowGraph {
            entry: 0,
            exit: 1,
            blocks: vec![
                BasicBlock {
                    id: 7,
                    label: "entry".into(),
                    successors: vec![9, 9],
                },
                BasicBlock {
                    id: 1,
                    label: "exit".into(),
                    successors: vec![],
                },
            ],
        };
        let errors = cfg.validate();
        assert!(errors.iter().any(|e| e.contains("id 7")));
        assert!(errors.iter().any(|e| e.contains("missing block")));
        assert!(errors.iter().any(|e| e.contains("duplicate edge")));
        cfg.blocks[0].successors.clear();
        cfg.blocks[0].id = 0;
        assert!(cfg.validate().is_empty());
    }

    #[test]
    fn dot_output_lists_blocks_and_edges() {
        let cfg = ControlFlowGraph::from_function(&function(vec![StmtKind::Return(None)]));
        let dot = cfg.to_dot("f");
        assert!(dot.starts_with("digraph \"f\""));
        assert!(dot.contains("b0 [label=\"0: entry\""));
        assert!(dot.contains("->"));
    }

    #[test]
    fn graph_queries_report_predecessors_and_metrics() {
        let cfg = ControlFlowGraph::from_function(&function(vec![StmtKind::If {
            cond: crate::ast::ExprKind::BoolLit(true),
            then_branch: vec![StmtKind::Return(None).into()],
            else_branch: Some(vec![]),
        }]));
        assert!(!cfg.predecessors()[cfg.entry].contains(&cfg.exit));
        assert!(cfg.reachable_count() > 0);
        assert!(cfg.edge_count() >= cfg.blocks.len() - 1);
        assert!(!cfg.branch_blocks().is_empty());
        assert!(!cfg.terminal_blocks().is_empty());
        assert_eq!(cfg.metrics().blocks, cfg.blocks.len());
    }

    #[test]
    fn post_dominators_include_exit_for_reaching_nodes() {
        let cfg = ControlFlowGraph::from_function(&function(vec![StmtKind::Return(None)]));
        let post = cfg.post_dominators();
        assert!(post[cfg.exit].contains(&cfg.exit));
        assert!(post[cfg.entry].contains(&cfg.exit));
    }

    #[test]
    fn dominator_tree_and_frontiers_are_well_formed() {
        let cfg = ControlFlowGraph::from_function(&function(vec![StmtKind::If {
            cond: crate::ast::ExprKind::BoolLit(true),
            then_branch: vec![],
            else_branch: Some(vec![]),
        }]));
        let tree = cfg.dominator_tree();
        assert_eq!(tree.len(), cfg.blocks.len());
        assert_eq!(cfg.immediate_dominators().len(), cfg.blocks.len());
        assert_eq!(cfg.dominance_frontiers().len(), cfg.blocks.len());
    }

    #[test]
    fn loop_analysis_finds_back_edges_and_sccs() {
        let cfg = ControlFlowGraph::from_function(&function(vec![StmtKind::While {
            cond: crate::ast::ExprKind::BoolLit(true),
            body: vec![StmtKind::Continue.into()],
        }]));
        assert!(cfg.has_cycles());
        assert!(!cfg.back_edges().is_empty());
        assert!(!cfg.loop_headers().is_empty());
        assert!(cfg.loop_depths().iter().any(|depth| *depth > 0));
        assert!(!cfg.strongly_connected_components().is_empty());
    }

    #[test]
    fn reverse_postorder_contains_each_reachable_node_once() {
        let cfg = ControlFlowGraph::from_function(&function(vec![StmtKind::If {
            cond: crate::ast::ExprKind::BoolLit(true),
            then_branch: vec![],
            else_branch: Some(vec![]),
        }]));
        let order = cfg.reverse_postorder();
        let unique: BTreeSet<_> = order.iter().copied().collect();
        assert_eq!(order.len(), unique.len());
        assert_eq!(order.len(), cfg.reachable_count());
        assert_eq!(order.first(), Some(&cfg.entry));
    }
}
