//! A small, typed-by-construction SSA core for scalar compiler experiments.
//!
//! This module deliberately operates on an explicit CFG and named source
//! variables. It is independent of the AST CFG: callers lower expressions and
//! control flow into `PreSsaFunction`, then call `construct_ssa`.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub type BlockId = usize;
pub type ValueId = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    And,
    Or,
    Xor,
    Shl,
    Shr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RValue {
    Constant(i64),
    Variable(String),
    Binary {
        op: BinaryOp,
        lhs: Box<RValue>,
        rhs: Box<RValue>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreInstruction {
    /// A function argument or other externally supplied initial definition.
    Parameter {
        variable: String,
    },
    Assign {
        variable: String,
        value: RValue,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreBlock {
    pub id: BlockId,
    pub instructions: Vec<PreInstruction>,
    pub successors: Vec<BlockId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreSsaFunction {
    pub entry: BlockId,
    pub blocks: Vec<PreBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Operand {
    Constant(i64),
    Value(ValueId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstructionKind {
    Parameter {
        variable: String,
    },
    Copy(Operand),
    Binary {
        op: BinaryOp,
        lhs: Operand,
        rhs: Operand,
    },
    Phi {
        variable: String,
        incoming: BTreeMap<BlockId, ValueId>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instruction {
    pub result: ValueId,
    pub kind: InstructionKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SsaBlock {
    pub id: BlockId,
    pub instructions: Vec<Instruction>,
    pub successors: Vec<BlockId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SsaFunction {
    pub entry: BlockId,
    pub blocks: Vec<SsaBlock>,
    pub value_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SsaError(pub String);
impl std::fmt::Display for SsaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for SsaError {}

impl PreSsaFunction {
    pub fn validate(&self) -> Result<(), SsaError> {
        let n = self.blocks.len();
        if self.entry >= n {
            return Err(SsaError(format!(
                "entry block {} is out of range",
                self.entry
            )));
        }
        for (i, b) in self.blocks.iter().enumerate() {
            if b.id != i {
                return Err(SsaError(format!("block at index {i} has id {}", b.id)));
            }
            let mut seen = HashSet::new();
            for &s in &b.successors {
                if s >= n {
                    return Err(SsaError(format!("block {i} targets missing block {s}")));
                }
                if !seen.insert(s) {
                    return Err(SsaError(format!("block {i} has duplicate successor {s}")));
                }
            }
        }
        // The entry block has an implicit incoming edge from outside the function; a Phi there would need an
        // incoming value for it, which this IR cannot express. Loops must use a separate header block.
        for b in &self.blocks {
            if b.successors.contains(&self.entry) {
                return Err(SsaError(format!(
                    "entry block {} must not have predecessors (edge from block {})",
                    self.entry, b.id
                )));
            }
        }
        Ok(())
    }

    /// Construct pruned SSA using iterated dominance frontiers and liveness.
    pub fn construct_ssa(&self) -> Result<SsaFunction, SsaError> {
        self.validate()?;
        let n = self.blocks.len();
        let preds = predecessors(&self.blocks);
        let reachable = reachable(self.entry, &self.blocks);
        let dom = dominators(self.entry, &self.blocks, &preds, &reachable);
        let idom = immediate_dominators(self.entry, &dom, &reachable);
        let tree = dominator_tree(n, &idom);
        let frontier = dominance_frontiers(&preds, &idom, &reachable);
        let live_in = variable_liveness(&self.blocks, &preds, &reachable);

        let mut defsites: HashMap<String, BTreeSet<BlockId>> = HashMap::new();
        for b in &self.blocks {
            if reachable.contains(&b.id) {
                for ins in &b.instructions {
                    let name = match ins {
                        PreInstruction::Parameter { variable }
                        | PreInstruction::Assign { variable, .. } => variable,
                    };
                    defsites.entry(name.clone()).or_default().insert(b.id);
                }
            }
        }
        let mut phi_vars: Vec<BTreeSet<String>> = vec![BTreeSet::new(); n];
        for (var, sites) in &defsites {
            let mut work: Vec<BlockId> = sites.iter().copied().collect();
            let mut queued: BTreeSet<BlockId> = sites.iter().copied().collect();
            while let Some(x) = work.pop() {
                for &y in &frontier[x] {
                    if live_in[y].contains(var)
                        && phi_vars[y].insert(var.clone())
                        && queued.insert(y)
                    {
                        work.push(y);
                    }
                }
            }
        }

        let mut out = SsaFunction {
            entry: self.entry,
            blocks: self
                .blocks
                .iter()
                .map(|b| SsaBlock {
                    id: b.id,
                    instructions: Vec::new(),
                    successors: b.successors.clone(),
                })
                .collect(),
            value_count: 0,
        };
        let mut phi_results: Vec<BTreeMap<String, ValueId>> = vec![BTreeMap::new(); n];
        for b in reachable.iter().copied() {
            for var in &phi_vars[b] {
                let v = out.value_count;
                out.value_count += 1;
                phi_results[b].insert(var.clone(), v);
                out.blocks[b].instructions.push(Instruction {
                    result: v,
                    kind: InstructionKind::Phi {
                        variable: var.clone(),
                        incoming: BTreeMap::new(),
                    },
                });
            }
        }
        let mut stacks: HashMap<String, Vec<ValueId>> = HashMap::new();
        rename_block(
            self.entry,
            &self.blocks,
            &tree,
            &preds,
            &phi_results,
            &mut stacks,
            &mut out,
        )?;
        out.verify()?;
        Ok(out)
    }
}

fn predecessors(blocks: &[PreBlock]) -> Vec<Vec<BlockId>> {
    let mut p = vec![Vec::new(); blocks.len()];
    for b in blocks {
        for &s in &b.successors {
            p[s].push(b.id);
        }
    }
    p
}
fn reachable(entry: usize, blocks: &[PreBlock]) -> BTreeSet<usize> {
    let mut seen = BTreeSet::new();
    let mut todo = vec![entry];
    while let Some(b) = todo.pop() {
        if b < blocks.len() && seen.insert(b) {
            todo.extend(blocks[b].successors.iter().copied());
        }
    }
    seen
}
fn dominators(
    entry: usize,
    blocks: &[PreBlock],
    preds: &[Vec<usize>],
    reach: &BTreeSet<usize>,
) -> Vec<BTreeSet<usize>> {
    let mut d = vec![BTreeSet::new(); blocks.len()];
    for &b in reach {
        d[b] = if b == entry {
            BTreeSet::from([b])
        } else {
            reach.clone()
        };
    }
    loop {
        let mut changed = false;
        for &b in reach {
            if b == entry {
                continue;
            }
            let ps: Vec<_> = preds[b]
                .iter()
                .copied()
                .filter(|p| reach.contains(p))
                .collect();
            let mut next = ps.first().map(|p| d[*p].clone()).unwrap_or_default();
            for p in ps.iter().skip(1) {
                next = next.intersection(&d[*p]).copied().collect();
            }
            next.insert(b);
            if next != d[b] {
                d[b] = next;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    d
}
fn immediate_dominators(
    entry: usize,
    dom: &[BTreeSet<usize>],
    reach: &BTreeSet<usize>,
) -> Vec<Option<usize>> {
    let mut idom = vec![None; dom.len()];
    for &b in reach {
        if b == entry {
            continue;
        }
        idom[b] = dom[b]
            .iter()
            .copied()
            .filter(|d| *d != b)
            .find(|candidate| {
                dom[b].iter().all(|other| {
                    other == &b || other == candidate || dom[*candidate].contains(other)
                })
            });
    }
    idom
}
fn dominator_tree(n: usize, idom: &[Option<usize>]) -> Vec<Vec<usize>> {
    let mut t = vec![Vec::new(); n];
    for (b, p) in idom.iter().enumerate() {
        if let Some(p) = p {
            t[*p].push(b);
        }
    }
    t
}
fn dominance_frontiers(
    preds: &[Vec<usize>],
    idom: &[Option<usize>],
    reach: &BTreeSet<usize>,
) -> Vec<BTreeSet<usize>> {
    let mut df = vec![BTreeSet::new(); preds.len()];
    for &b in reach {
        if preds[b].iter().filter(|p| reach.contains(p)).count() < 2 {
            continue;
        }
        for &p in &preds[b] {
            if !reach.contains(&p) {
                continue;
            }
            let stop = idom[b];
            let mut runner = Some(p);
            while runner.is_some() && runner != stop {
                let r = runner.unwrap();
                df[r].insert(b);
                runner = idom[r];
            }
        }
    }
    df
}
fn vars_in_expr(e: &RValue, out: &mut BTreeSet<String>) {
    match e {
        RValue::Variable(v) => {
            out.insert(v.clone());
        }
        RValue::Binary { lhs, rhs, .. } => {
            vars_in_expr(lhs, out);
            vars_in_expr(rhs, out);
        }
        RValue::Constant(_) => {}
    }
}
fn variable_liveness(
    blocks: &[PreBlock],
    preds: &[Vec<usize>],
    reach: &BTreeSet<usize>,
) -> Vec<BTreeSet<String>> {
    let n = blocks.len();
    let mut use_b = vec![BTreeSet::new(); n];
    let mut def_b = vec![BTreeSet::new(); n];
    for b in blocks {
        if !reach.contains(&b.id) {
            continue;
        }
        for i in &b.instructions {
            match i {
                PreInstruction::Parameter { variable } => {
                    def_b[b.id].insert(variable.clone());
                }
                PreInstruction::Assign { variable, value } => {
                    let mut uses = BTreeSet::new();
                    vars_in_expr(value, &mut uses);
                    for u in uses {
                        if !def_b[b.id].contains(&u) {
                            use_b[b.id].insert(u);
                        }
                    }
                    def_b[b.id].insert(variable.clone());
                }
            }
        }
    }
    let mut live_in = vec![BTreeSet::new(); n];
    let mut live_out = vec![BTreeSet::new(); n];
    loop {
        let mut changed = false;
        for b in (0..n).rev() {
            if !reach.contains(&b) {
                continue;
            }
            let mut o = BTreeSet::new();
            for &s in &blocks[b].successors {
                o.extend(live_in[s].iter().cloned());
            }
            let mut i = use_b[b].clone();
            i.extend(o.difference(&def_b[b]).cloned());
            if o != live_out[b] || i != live_in[b] {
                live_out[b] = o;
                live_in[b] = i;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let _ = preds;
    live_in
}
fn lookup(
    stacks: &HashMap<String, Vec<ValueId>>,
    name: &str,
    block: usize,
) -> Result<ValueId, SsaError> {
    stacks
        .get(name)
        .and_then(|s| s.last())
        .copied()
        .ok_or_else(|| {
            SsaError(format!(
                "variable '{name}' used without a reaching definition in block {block}"
            ))
        })
}
fn lower_rvalue(
    e: &RValue,
    block: usize,
    stacks: &HashMap<String, Vec<ValueId>>,
    out: &mut SsaFunction,
) -> Result<Operand, SsaError> {
    match e {
        RValue::Constant(c) => Ok(Operand::Constant(*c)),
        RValue::Variable(v) => Ok(Operand::Value(lookup(stacks, v, block)?)),
        RValue::Binary { op, lhs, rhs } => {
            let lhs = lower_rvalue(lhs, block, stacks, out)?;
            let rhs = lower_rvalue(rhs, block, stacks, out)?;
            let result = out.value_count;
            out.value_count += 1;
            out.blocks[block].instructions.push(Instruction {
                result,
                kind: InstructionKind::Binary { op: *op, lhs, rhs },
            });
            Ok(Operand::Value(result))
        }
    }
}

fn rename_block(
    b: usize,
    input: &[PreBlock],
    tree: &[Vec<usize>],
    preds: &[Vec<usize>],
    phis: &[BTreeMap<String, ValueId>],
    stacks: &mut HashMap<String, Vec<ValueId>>,
    out: &mut SsaFunction,
) -> Result<(), SsaError> {
    let mut pushed: Vec<String> = Vec::new();
    for (name, value) in &phis[b] {
        stacks.entry(name.clone()).or_default().push(*value);
        pushed.push(name.clone());
    }
    for ins in &input[b].instructions {
        match ins {
            PreInstruction::Parameter { variable } => {
                let v = out.value_count;
                out.value_count += 1;
                out.blocks[b].instructions.push(Instruction {
                    result: v,
                    kind: InstructionKind::Parameter {
                        variable: variable.clone(),
                    },
                });
                stacks.entry(variable.clone()).or_default().push(v);
                pushed.push(variable.clone());
            }
            PreInstruction::Assign { variable, value } => {
                let operand = lower_rvalue(value, b, stacks, out)?;
                let v = out.value_count;
                out.value_count += 1;
                out.blocks[b].instructions.push(Instruction {
                    result: v,
                    kind: InstructionKind::Copy(operand),
                });
                stacks.entry(variable.clone()).or_default().push(v);
                pushed.push(variable.clone());
            }
        }
    }
    for &succ in &input[b].successors {
        for var in phis[succ].keys() {
            let v = lookup(stacks, var, b)?;
            if let Some(phi) = out.blocks[succ]
                .instructions
                .iter_mut()
                .find(|i| matches!(&i.kind,InstructionKind::Phi{variable,..} if variable==var))
            {
                if let InstructionKind::Phi { incoming, .. } = &mut phi.kind {
                    incoming.insert(b, v);
                }
            }
        }
    }
    for &child in &tree[b] {
        rename_block(child, input, tree, preds, phis, stacks, out)?;
    }
    for name in pushed.into_iter().rev() {
        if let Some(s) = stacks.get_mut(&name) {
            s.pop();
        }
    }
    let _ = preds;
    Ok(())
}

impl SsaFunction {
    /// Verify unique definitions, valid uses, dominance, and exact Phi predecessor coverage.
    pub fn verify(&self) -> Result<(), SsaError> {
        let n = self.blocks.len();
        if self.entry >= n {
            return Err(SsaError("SSA entry is out of range".into()));
        }
        let mut preds = vec![Vec::new(); n];
        for (b, block) in self.blocks.iter().enumerate() {
            if block.id != b {
                return Err(SsaError(format!("SSA block id mismatch at {b}")));
            }
            let mut seen_successors = HashSet::new();
            for &s in &block.successors {
                if s >= n {
                    return Err(SsaError(format!("SSA edge {b}->{s} is invalid")));
                }
                if !seen_successors.insert(s) {
                    return Err(SsaError(format!(
                        "SSA block {b} has duplicate successor {s}"
                    )));
                }
                preds[s].push(b);
            }
        }
        let reachable = ssa_reachable(self.entry, &self.blocks);
        let mut defs: HashMap<ValueId, (usize, usize)> = HashMap::new();
        for (b, block) in self.blocks.iter().enumerate() {
            for (i, ins) in block.instructions.iter().enumerate() {
                if ins.result >= self.value_count {
                    return Err(SsaError(format!(
                        "value %{} exceeds declared value count {}",
                        ins.result, self.value_count
                    )));
                }
                if defs.insert(ins.result, (b, i)).is_some() {
                    return Err(SsaError(format!(
                        "value %{} has multiple definitions",
                        ins.result
                    )));
                }
                if matches!(&ins.kind, InstructionKind::Phi { .. })
                    && block.instructions[..i]
                        .iter()
                        .any(|x| !matches!(&x.kind, InstructionKind::Phi { .. }))
                {
                    return Err(SsaError(format!(
                        "Phi in block {b} appears after a non-Phi instruction"
                    )));
                }
                if let InstructionKind::Phi { incoming, .. } = &ins.kind {
                    let expected: BTreeSet<_> = preds[b]
                        .iter()
                        .copied()
                        .filter(|p| reachable.contains(p))
                        .collect();
                    let actual: BTreeSet<_> = incoming.keys().copied().collect();
                    if expected != actual {
                        return Err(SsaError(format!(
                            "Phi %{} in block {b} predecessor mismatch: expected {:?}, got {:?}",
                            ins.result, expected, actual
                        )));
                    }
                }
            }
        }
        let dom = ssa_dominators(self.entry, &self.blocks, &preds, &reachable);
        for (b, block) in self.blocks.iter().enumerate() {
            for (i, ins) in block.instructions.iter().enumerate() {
                match &ins.kind {
                    InstructionKind::Copy(op) => verify_operand(op, b, i, &defs, &dom)?,
                    InstructionKind::Binary { lhs, rhs, .. } => {
                        verify_operand(lhs, b, i, &defs, &dom)?;
                        verify_operand(rhs, b, i, &defs, &dom)?;
                    }
                    InstructionKind::Phi { incoming, .. } => {
                        for (pred, v) in incoming {
                            verify_operand(&Operand::Value(*v), *pred, usize::MAX, &defs, &dom)?;
                        }
                    }
                    InstructionKind::Parameter { .. } => {}
                }
            }
        }
        Ok(())
    }
}
fn ssa_reachable(entry: usize, blocks: &[SsaBlock]) -> BTreeSet<usize> {
    let mut s = BTreeSet::new();
    let mut q = vec![entry];
    while let Some(b) = q.pop() {
        if b < blocks.len() && s.insert(b) {
            q.extend(blocks[b].successors.iter().copied());
        }
    }
    s
}
fn ssa_dominators(
    entry: usize,
    blocks: &[SsaBlock],
    preds: &[Vec<usize>],
    reach: &BTreeSet<usize>,
) -> Vec<BTreeSet<usize>> {
    let mut d = vec![BTreeSet::new(); blocks.len()];
    for &b in reach {
        d[b] = if b == entry {
            BTreeSet::from([b])
        } else {
            reach.clone()
        };
    }
    loop {
        let mut ch = false;
        for &b in reach {
            if b == entry {
                continue;
            }
            let ps: Vec<_> = preds[b]
                .iter()
                .copied()
                .filter(|p| reach.contains(p))
                .collect();
            let mut x = ps.first().map(|p| d[*p].clone()).unwrap_or_default();
            for p in ps.iter().skip(1) {
                x = x.intersection(&d[*p]).copied().collect();
            }
            x.insert(b);
            if x != d[b] {
                d[b] = x;
                ch = true;
            }
        }
        if !ch {
            break;
        }
    }
    d
}
fn verify_operand(
    op: &Operand,
    use_block: usize,
    use_index: usize,
    defs: &HashMap<ValueId, (usize, usize)>,
    dom: &[BTreeSet<usize>],
) -> Result<(), SsaError> {
    if let Operand::Value(v) = op {
        let (db, di) = defs
            .get(v)
            .copied()
            .ok_or_else(|| SsaError(format!("use of undefined SSA value %{v}")))?;
        if db == use_block {
            if di >= use_index {
                return Err(SsaError(format!("SSA value %{v} does not precede its use")));
            }
        } else if !dom.get(use_block).is_some_and(|d| d.contains(&db)) {
            return Err(SsaError(format!("definition of SSA value %{v} in block {db} does not dominate use in block {use_block}")));
        }
    }
    Ok(())
}

/// Counters returned by the conservative SSA optimization pipeline.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OptimizationStats {
    pub constants_folded: usize,
    pub copies_propagated: usize,
    pub phis_simplified: usize,
    pub common_subexpressions: usize,
    pub dead_instructions_removed: usize,
    pub strength_reduced: usize,
}

impl SsaFunction {
    /// Run side-effect-free scalar SSA passes and verify the result.
    ///
    /// The current IR has only parameters, copies, integer binary operations
    /// and Phi nodes, so every non-parameter instruction is pure. Division by
    /// zero, signed division overflow, and out-of-range shifts are deliberately
    /// left unfurled to preserve the source language's runtime behavior.
    pub fn optimize(&mut self) -> Result<OptimizationStats, SsaError> {
        self.optimize_with_roots(&[])
    }

    /// Optimize while preserving values consumed outside this function, such
    /// as a future Return terminator or ABI result. `live_outs` are SSA IDs.
    pub fn optimize_with_roots(
        &mut self,
        live_outs: &[ValueId],
    ) -> Result<OptimizationStats, SsaError> {
        self.verify()?;
        let defined: HashSet<ValueId> = self
            .blocks
            .iter()
            .flat_map(|b| b.instructions.iter().map(|i| i.result))
            .collect();
        for value in live_outs {
            if !defined.contains(value) {
                return Err(SsaError(format!("live-out value %{value} is not defined")));
            }
        }
        let mut stats = OptimizationStats::default();
        let mut replacements: HashMap<ValueId, Operand> = HashMap::new();

        // Iterate because a Phi may become constant only after its incoming
        // copies have been propagated, exposing additional folds.
        loop {
            let mut changed = false;
            for block in &mut self.blocks {
                let mut available: BTreeMap<(BinaryOp, Operand, Operand), ValueId> =
                    BTreeMap::new();
                for instruction in &mut block.instructions {
                    match instruction.kind.clone() {
                        InstructionKind::Parameter { .. } => {}
                        InstructionKind::Copy(value) => {
                            let resolved = resolve_operand(value, &replacements);
                            if instruction.kind != InstructionKind::Copy(resolved.clone()) {
                                instruction.kind = InstructionKind::Copy(resolved.clone());
                                stats.copies_propagated += 1;
                                changed = true;
                            }
                            replacements.insert(instruction.result, resolved);
                        }
                        InstructionKind::Binary { op, lhs, rhs } => {
                            let lhs = resolve_operand(lhs, &replacements);
                            let rhs = resolve_operand(rhs, &replacements);
                            if let (Operand::Constant(a), Operand::Constant(b)) = (&lhs, &rhs) {
                                if let Some(value) = fold_ssa_binary(op, *a, *b) {
                                    instruction.kind =
                                        InstructionKind::Copy(Operand::Constant(value));
                                    replacements
                                        .insert(instruction.result, Operand::Constant(value));
                                    stats.constants_folded += 1;
                                    changed = true;
                                    continue;
                                }
                            }
                            let (op, lhs, rhs) = match strength_reduce(op, &lhs, &rhs) {
                                Some(Reduced::To(operand)) => {
                                    instruction.kind = InstructionKind::Copy(operand.clone());
                                    replacements.insert(instruction.result, operand);
                                    stats.strength_reduced += 1;
                                    changed = true;
                                    continue;
                                }
                                None => (op, lhs, rhs),
                            };
                            let (key_lhs, key_rhs) =
                                canonical_binary_operands(op, lhs.clone(), rhs.clone());
                            let key = (op, key_lhs, key_rhs);
                            if let Some(previous) = available.get(&key).copied() {
                                instruction.kind = InstructionKind::Copy(Operand::Value(previous));
                                replacements.insert(instruction.result, Operand::Value(previous));
                                stats.common_subexpressions += 1;
                                changed = true;
                            } else {
                                if instruction.kind
                                    != (InstructionKind::Binary {
                                        op,
                                        lhs: lhs.clone(),
                                        rhs: rhs.clone(),
                                    })
                                {
                                    instruction.kind = InstructionKind::Binary { op, lhs, rhs };
                                    changed = true;
                                }
                                available.insert(key, instruction.result);
                            }
                        }
                        InstructionKind::Phi { variable, incoming } => {
                            let mut unique = BTreeSet::new();
                            for value in incoming.values() {
                                unique
                                    .insert(resolve_operand(Operand::Value(*value), &replacements));
                            }
                            // Phi(x, self) == x for loop-header phis.
                            unique.remove(&Operand::Value(instruction.result));
                            let replacement = if unique.len() == 1 {
                                unique.iter().next().cloned()
                            } else {
                                None
                            };
                            if let Some(value) = replacement {
                                instruction.kind = InstructionKind::Copy(value.clone());
                                replacements.insert(instruction.result, value);
                                stats.phis_simplified += 1;
                                changed = true;
                            } else {
                                // Phi inputs are value IDs in this IR. Propagate aliases
                                // that remain values; constant inputs are kept as their
                                // defining IDs until the entire Phi can be folded.
                                let mut updated = incoming;
                                for value in updated.values_mut() {
                                    if let Operand::Value(v) =
                                        resolve_operand(Operand::Value(*value), &replacements)
                                    {
                                        *value = v;
                                    }
                                }
                                let next = InstructionKind::Phi {
                                    variable,
                                    incoming: updated,
                                };
                                if instruction.kind != next {
                                    instruction.kind = next;
                                    changed = true;
                                }
                            }
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }

        // Resolve ordinary operands after reaching the replacement fixed point.
        for block in &mut self.blocks {
            for instruction in &mut block.instructions {
                match &mut instruction.kind {
                    InstructionKind::Parameter { .. } => {}
                    InstructionKind::Copy(value) => {
                        *value = resolve_operand(value.clone(), &replacements)
                    }
                    InstructionKind::Binary { lhs, rhs, .. } => {
                        *lhs = resolve_operand(lhs.clone(), &replacements);
                        *rhs = resolve_operand(rhs.clone(), &replacements);
                    }
                    InstructionKind::Phi { incoming, .. } => {
                        for value in incoming.values_mut() {
                            if let Operand::Value(v) =
                                resolve_operand(Operand::Value(*value), &replacements)
                            {
                                *value = v;
                            }
                        }
                    }
                }
            }
        }

        // Operations are pure except division/remainder, which can trap (x / 0,
        // MIN / -1); those are kept. Keep Parameters as declarations; remove
        // other unused computed values until no more disappear.
        loop {
            let mut uses: HashMap<ValueId, usize> = HashMap::new();
            for value in live_outs {
                *uses.entry(*value).or_default() += 1;
            }
            for block in &self.blocks {
                for instruction in &block.instructions {
                    match &instruction.kind {
                        InstructionKind::Copy(Operand::Value(v)) => {
                            *uses.entry(*v).or_default() += 1
                        }
                        InstructionKind::Binary { lhs, rhs, .. } => {
                            if let Operand::Value(v) = lhs {
                                *uses.entry(*v).or_default() += 1;
                            }
                            if let Operand::Value(v) = rhs {
                                *uses.entry(*v).or_default() += 1;
                            }
                        }
                        InstructionKind::Phi { incoming, .. } => {
                            for v in incoming.values() {
                                *uses.entry(*v).or_default() += 1;
                            }
                        }
                        _ => {}
                    }
                }
            }
            let before: usize = self.blocks.iter().map(|b| b.instructions.len()).sum();
            for block in &mut self.blocks {
                block.instructions.retain(|instruction| {
                    matches!(&instruction.kind, InstructionKind::Parameter { .. })
                        || may_trap(&instruction.kind)
                        || uses.get(&instruction.result).copied().unwrap_or(0) != 0
                });
            }
            let after: usize = self.blocks.iter().map(|b| b.instructions.len()).sum();
            stats.dead_instructions_removed += before - after;
            if before == after {
                break;
            }
        }
        self.verify()?;
        Ok(stats)
    }
}

/// Division/remainder trap unless the divisor is a known constant other than 0 and -1,
/// so removing an unused one would silently erase a runtime fault.
fn may_trap(kind: &InstructionKind) -> bool {
    match kind {
        InstructionKind::Binary {
            op: BinaryOp::Div | BinaryOp::Rem,
            rhs,
            ..
        } => !matches!(rhs, Operand::Constant(c) if *c != 0 && *c != -1),
        _ => false,
    }
}

enum Reduced {
    To(Operand),
}

/// Algebraic identities that are exact for 64-bit wrapping arithmetic:
/// `x+0`, `x-0`, `x*1`, `x/1`, `x|0`, `x^0`, `x<<0`, `x>>0` -> `x`;
/// `x*0`, `x&0`, `x%1` -> `0`. Multiplication is not reduced to a signed
/// left shift because shifting a negative value is undefined in C.
/// Division by a non-zero constant never traps (-1 is not reduced).
fn strength_reduce(op: BinaryOp, lhs: &Operand, rhs: &Operand) -> Option<Reduced> {
    use BinaryOp::*;
    let konst = |o: &Operand| {
        if let Operand::Constant(c) = o {
            Some(*c)
        } else {
            None
        }
    };
    let zero = || Some(Reduced::To(Operand::Constant(0)));
    match (op, konst(lhs), konst(rhs)) {
        (Add, _, Some(0))
        | (Sub, _, Some(0))
        | (Or, _, Some(0))
        | (Xor, _, Some(0))
        | (Shl, _, Some(0))
        | (Shr, _, Some(0))
        | (Mul, _, Some(1))
        | (Div, _, Some(1)) => Some(Reduced::To(lhs.clone())),
        (Add, Some(0), _) | (Or, Some(0), _) | (Xor, Some(0), _) | (Mul, Some(1), _) => {
            Some(Reduced::To(rhs.clone()))
        }
        (Mul, _, Some(0)) | (Mul, Some(0), _) | (And, _, Some(0)) | (And, Some(0), _) => zero(),
        (Rem, _, Some(1)) => zero(),
        _ => None,
    }
}

fn resolve_operand(mut operand: Operand, replacements: &HashMap<ValueId, Operand>) -> Operand {
    let mut seen = HashSet::new();
    loop {
        match operand {
            Operand::Value(value) if seen.insert(value) => match replacements.get(&value) {
                Some(next) if *next != Operand::Value(value) => operand = next.clone(),
                _ => return Operand::Value(value),
            },
            Operand::Value(value) => return Operand::Value(value),
            Operand::Constant(value) => return Operand::Constant(value),
        }
    }
}

fn canonical_binary_operands(op: BinaryOp, lhs: Operand, rhs: Operand) -> (Operand, Operand) {
    if matches!(
        op,
        BinaryOp::Add | BinaryOp::Mul | BinaryOp::And | BinaryOp::Or | BinaryOp::Xor
    ) && rhs < lhs
    {
        (rhs, lhs)
    } else {
        (lhs, rhs)
    }
}

fn fold_ssa_binary(op: BinaryOp, lhs: i64, rhs: i64) -> Option<i64> {
    Some(match op {
        BinaryOp::Add => lhs.wrapping_add(rhs),
        BinaryOp::Sub => lhs.wrapping_sub(rhs),
        BinaryOp::Mul => lhs.wrapping_mul(rhs),
        BinaryOp::Div => lhs.checked_div(rhs)?,
        BinaryOp::Rem => lhs.checked_rem(rhs)?,
        BinaryOp::And => lhs & rhs,
        BinaryOp::Or => lhs | rhs,
        BinaryOp::Xor => lhs ^ rhs,
        BinaryOp::Shl if (0..64).contains(&rhs) => lhs.wrapping_shl(rhs as u32),
        BinaryOp::Shr if (0..64).contains(&rhs) => lhs.wrapping_shr(rhs as u32),
        BinaryOp::Shl | BinaryOp::Shr => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn b(id: usize, ins: Vec<PreInstruction>, succ: Vec<usize>) -> PreBlock {
        PreBlock {
            id,
            instructions: ins,
            successors: succ,
        }
    }
    fn assign(v: &str, e: RValue) -> PreInstruction {
        PreInstruction::Assign {
            variable: v.into(),
            value: e,
        }
    }
    #[test]
    fn diamond_gets_phi_and_verifies() {
        let f = PreSsaFunction {
            entry: 0,
            blocks: vec![
                b(
                    0,
                    vec![
                        PreInstruction::Parameter {
                            variable: "c".into(),
                        },
                        PreInstruction::Parameter {
                            variable: "x".into(),
                        },
                    ],
                    vec![1, 2],
                ),
                b(1, vec![assign("x", RValue::Constant(10))], vec![3]),
                b(2, vec![assign("x", RValue::Constant(20))], vec![3]),
                b(3, vec![assign("y", RValue::Variable("x".into()))], vec![]),
            ],
        };
        let s = f.construct_ssa().unwrap();
        assert!(s.blocks[3]
            .instructions
            .iter()
            .any(|i| matches!(&i.kind,InstructionKind::Phi{variable,..} if variable=="x")));
        s.verify().unwrap();
    }
    #[test]
    fn loop_carried_value_gets_phi() {
        let f = PreSsaFunction {
            entry: 0,
            blocks: vec![
                b(
                    0,
                    vec![PreInstruction::Parameter {
                        variable: "i".into(),
                    }],
                    vec![1],
                ),
                b(
                    1,
                    vec![assign(
                        "i",
                        RValue::Binary {
                            op: BinaryOp::Add,
                            lhs: Box::new(RValue::Variable("i".into())),
                            rhs: Box::new(RValue::Constant(1)),
                        },
                    )],
                    vec![1, 2],
                ),
                b(2, vec![assign("out", RValue::Variable("i".into()))], vec![]),
            ],
        };
        let s = f.construct_ssa().unwrap();
        assert!(s.blocks[1]
            .instructions
            .iter()
            .any(|i| matches!(&i.kind, InstructionKind::Phi { .. })));
        s.verify().unwrap();
    }
    #[test]
    fn undefined_variable_is_rejected() {
        let f = PreSsaFunction {
            entry: 0,
            blocks: vec![b(
                0,
                vec![assign("x", RValue::Variable("missing".into()))],
                vec![],
            )],
        };
        assert!(f
            .construct_ssa()
            .unwrap_err()
            .0
            .contains("without a reaching definition"));
    }
    #[test]
    fn malformed_cfg_is_rejected() {
        let f = PreSsaFunction {
            entry: 0,
            blocks: vec![b(0, vec![], vec![3])],
        };
        assert!(f.construct_ssa().is_err());
    }
    #[test]
    fn verifier_rejects_bad_phi_predecessors() {
        let f = SsaFunction {
            entry: 0,
            value_count: 2,
            blocks: vec![
                SsaBlock {
                    id: 0,
                    instructions: vec![Instruction {
                        result: 0,
                        kind: InstructionKind::Parameter {
                            variable: "a".into(),
                        },
                    }],
                    successors: vec![1],
                },
                SsaBlock {
                    id: 1,
                    instructions: vec![Instruction {
                        result: 1,
                        kind: InstructionKind::Phi {
                            variable: "a".into(),
                            incoming: BTreeMap::new(),
                        },
                    }],
                    successors: vec![],
                },
            ],
        };
        assert!(f.verify().unwrap_err().0.contains("predecessor mismatch"));
    }
    #[test]
    fn optimizer_folds_constants_and_removes_dead_code() {
        let mut f = SsaFunction {
            entry: 0,
            value_count: 3,
            blocks: vec![SsaBlock {
                id: 0,
                instructions: vec![
                    Instruction {
                        result: 0,
                        kind: InstructionKind::Binary {
                            op: BinaryOp::Add,
                            lhs: Operand::Constant(20),
                            rhs: Operand::Constant(22),
                        },
                    },
                    Instruction {
                        result: 1,
                        kind: InstructionKind::Copy(Operand::Value(0)),
                    },
                    Instruction {
                        result: 2,
                        kind: InstructionKind::Binary {
                            op: BinaryOp::Mul,
                            lhs: Operand::Constant(3),
                            rhs: Operand::Constant(7),
                        },
                    },
                ],
                successors: vec![],
            }],
        };
        let stats = f.optimize().unwrap();
        assert!(stats.constants_folded >= 2);
        assert!(stats.dead_instructions_removed >= 2);
        assert!(f.blocks[0].instructions.is_empty());
        f.verify().unwrap();
    }
    #[test]
    fn optimizer_preserves_undefined_behavior_cases() {
        let mut f = SsaFunction {
            entry: 0,
            value_count: 1,
            blocks: vec![SsaBlock {
                id: 0,
                instructions: vec![Instruction {
                    result: 0,
                    kind: InstructionKind::Binary {
                        op: BinaryOp::Div,
                        lhs: Operand::Constant(9),
                        rhs: Operand::Constant(0),
                    },
                }],
                successors: vec![],
            }],
        };
        let stats = f.optimize().unwrap();
        assert_eq!(stats.constants_folded, 0);
        assert!(matches!(
            &f.blocks[0].instructions[0].kind,
            InstructionKind::Binary { .. }
        ));
    }
    #[test]
    fn optimizer_eliminates_redundant_local_expression() {
        let mut f = SsaFunction {
            entry: 0,
            value_count: 3,
            blocks: vec![SsaBlock {
                id: 0,
                instructions: vec![
                    Instruction {
                        result: 0,
                        kind: InstructionKind::Parameter {
                            variable: "x".into(),
                        },
                    },
                    Instruction {
                        result: 1,
                        kind: InstructionKind::Binary {
                            op: BinaryOp::Add,
                            lhs: Operand::Value(0),
                            rhs: Operand::Constant(4),
                        },
                    },
                    Instruction {
                        result: 2,
                        kind: InstructionKind::Binary {
                            op: BinaryOp::Add,
                            lhs: Operand::Constant(4),
                            rhs: Operand::Value(0),
                        },
                    },
                ],
                successors: vec![],
            }],
        };
        let stats = f.optimize_with_roots(&[2]).unwrap();
        assert_eq!(stats.common_subexpressions, 1);
        assert!(f.blocks[0]
            .instructions
            .iter()
            .any(|i| i.result == 2 && matches!(&i.kind, InstructionKind::Copy(Operand::Value(1)))));
        f.verify().unwrap();
    }
    #[test]
    fn optimizer_simplifies_identical_phi_inputs() {
        let mut incoming = BTreeMap::new();
        incoming.insert(0, 0);
        incoming.insert(2, 0);
        let mut f = SsaFunction {
            entry: 0,
            value_count: 2,
            blocks: vec![
                SsaBlock {
                    id: 0,
                    instructions: vec![Instruction {
                        result: 0,
                        kind: InstructionKind::Parameter {
                            variable: "x".into(),
                        },
                    }],
                    successors: vec![1, 2],
                },
                SsaBlock {
                    id: 1,
                    instructions: vec![Instruction {
                        result: 1,
                        kind: InstructionKind::Phi {
                            variable: "x".into(),
                            incoming,
                        },
                    }],
                    successors: vec![],
                },
                SsaBlock {
                    id: 2,
                    instructions: vec![],
                    successors: vec![1],
                },
            ],
        };
        let stats = f.optimize_with_roots(&[1]).unwrap();
        assert_eq!(stats.phis_simplified, 1);
        assert!(matches!(
            &f.blocks[1].instructions[0].kind,
            InstructionKind::Copy(Operand::Value(0))
        ));
        f.verify().unwrap();
    }

    #[test]
    fn entry_block_with_a_back_edge_is_rejected() {
        let f = PreSsaFunction {
            entry: 0,
            blocks: vec![
                b(
                    0,
                    vec![
                        PreInstruction::Parameter {
                            variable: "i".into(),
                        },
                        assign(
                            "i",
                            RValue::Binary {
                                op: BinaryOp::Add,
                                lhs: Box::new(RValue::Variable("i".into())),
                                rhs: Box::new(RValue::Constant(1)),
                            },
                        ),
                    ],
                    vec![0, 1],
                ),
                b(1, vec![assign("out", RValue::Variable("i".into()))], vec![]),
            ],
        };
        assert!(f
            .construct_ssa()
            .unwrap_err()
            .0
            .contains("must not have predecessors"));
    }
    #[test]
    fn optimizer_simplifies_self_referential_loop_phi() {
        let mut incoming = BTreeMap::new();
        incoming.insert(0, 0);
        incoming.insert(1, 1);
        let mut f = SsaFunction {
            entry: 0,
            value_count: 2,
            blocks: vec![
                SsaBlock {
                    id: 0,
                    instructions: vec![Instruction {
                        result: 0,
                        kind: InstructionKind::Parameter {
                            variable: "x".into(),
                        },
                    }],
                    successors: vec![1],
                },
                SsaBlock {
                    id: 1,
                    instructions: vec![Instruction {
                        result: 1,
                        kind: InstructionKind::Phi {
                            variable: "x".into(),
                            incoming,
                        },
                    }],
                    successors: vec![1, 2],
                },
                SsaBlock {
                    id: 2,
                    instructions: vec![],
                    successors: vec![],
                },
            ],
        };
        f.verify().unwrap();
        let stats = f.optimize_with_roots(&[1]).unwrap();
        assert_eq!(stats.phis_simplified, 1);
        assert!(matches!(
            &f.blocks[1].instructions[0].kind,
            InstructionKind::Copy(Operand::Value(0))
        ));
        f.verify().unwrap();
    }
}

#[cfg(test)]
mod strength_tests {
    use super::*;

    fn one(op: BinaryOp, lhs: Operand, rhs: Operand) -> SsaFunction {
        let mut f = SsaFunction {
            entry: 0,
            value_count: 2,
            blocks: vec![SsaBlock {
                id: 0,
                instructions: vec![
                    Instruction {
                        result: 0,
                        kind: InstructionKind::Parameter {
                            variable: "x".into(),
                        },
                    },
                    Instruction {
                        result: 1,
                        kind: InstructionKind::Binary { op, lhs, rhs },
                    },
                ],
                successors: vec![],
            }],
        };
        let stats = f.optimize_with_roots(&[1]).unwrap();
        assert_eq!(stats.strength_reduced, 1);
        f
    }

    #[test]
    fn identities_become_copies() {
        let f = one(BinaryOp::Add, Operand::Value(0), Operand::Constant(0));
        // result 1 is now an alias of %0, so the live-out stays defined as a copy
        assert!(f.blocks[0]
            .instructions
            .iter()
            .any(|i| i.result == 1 && matches!(i.kind, InstructionKind::Copy(Operand::Value(0)))));
        let f = one(BinaryOp::Mul, Operand::Constant(0), Operand::Value(0));
        assert!(f.blocks[0].instructions.iter().any(
            |i| i.result == 1 && matches!(i.kind, InstructionKind::Copy(Operand::Constant(0)))
        ));
    }

    #[test]
    fn signed_multiply_by_power_of_two_is_not_rewritten_as_shift() {
        let mut f = SsaFunction {
            entry: 0,
            value_count: 2,
            blocks: vec![SsaBlock {
                id: 0,
                instructions: vec![
                    Instruction {
                        result: 0,
                        kind: InstructionKind::Parameter {
                            variable: "x".into(),
                        },
                    },
                    Instruction {
                        result: 1,
                        kind: InstructionKind::Binary {
                            op: BinaryOp::Mul,
                            lhs: Operand::Value(0),
                            rhs: Operand::Constant(8),
                        },
                    },
                ],
                successors: vec![],
            }],
        };
        assert_eq!(f.optimize_with_roots(&[1]).unwrap().strength_reduced, 0);
        assert!(matches!(
            &f.blocks[0].instructions[1].kind,
            InstructionKind::Binary {
                op: BinaryOp::Mul,
                ..
            }
        ));
    }

    #[test]
    fn division_by_minus_one_is_not_reduced() {
        let mut f = SsaFunction {
            entry: 0,
            value_count: 2,
            blocks: vec![SsaBlock {
                id: 0,
                instructions: vec![
                    Instruction {
                        result: 0,
                        kind: InstructionKind::Parameter {
                            variable: "x".into(),
                        },
                    },
                    Instruction {
                        result: 1,
                        kind: InstructionKind::Binary {
                            op: BinaryOp::Div,
                            lhs: Operand::Value(0),
                            rhs: Operand::Constant(-1),
                        },
                    },
                ],
                successors: vec![],
            }],
        };
        assert_eq!(f.optimize_with_roots(&[1]).unwrap().strength_reduced, 0);
    }
}
