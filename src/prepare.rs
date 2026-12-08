//! Function-local stack promotion and direct-call inlining, before register SSA.
use crate::disassembly::Disassembly;
use crate::lower::{IrBlock, IrOp, OpKind, lower_cfg};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

struct Function {
    name: String,
    entry: usize,
    members: BTreeSet<usize>,
}

fn functions(blocks: &[IrBlock]) -> Result<BTreeMap<u64, Function>, String> {
    let starts: BTreeMap<_, _> = blocks.iter().map(|b| (b.start, b.id)).collect();
    let mut entries = BTreeSet::from([blocks[0].start]);
    for op in blocks
        .iter()
        .flat_map(|b| &b.ops)
        .filter(|op| op.kind == OpKind::Call)
    {
        entries.insert(op.target.ok_or("call has no direct target")?);
    }

    let mut found = BTreeMap::new();
    for &address in &entries {
        let &entry = starts
            .get(&address)
            .ok_or_else(|| format!("function entry 0x{address:x} is not a block"))?;
        let name = if entry == 0 {
            "main".to_owned()
        } else {
            format!("sub_{address:04x}")
        };
        let mut members = BTreeSet::new();
        let mut work = vec![entry];
        while let Some(id) = work.pop() {
            let block = &blocks[id];
            if (id != entry && entries.contains(&block.start)) || !members.insert(id) {
                continue;
            }
            if block.ops.iter().any(|op| op.kind == OpKind::Return) {
                continue;
            }
            for &next in &block.successors {
                let calls_next = block
                    .ops
                    .iter()
                    .any(|op| op.kind == OpKind::Call && op.target == Some(blocks[next].start));
                if !calls_next {
                    work.push(next);
                }
            }
        }
        found.insert(
            address,
            Function {
                name,
                entry,
                members,
            },
        );
    }
    Ok(found)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Delta {
    Unknown,
    Bytes(i64),
    Conflict,
}

fn immediate(literal: &str) -> Option<i64> {
    let raw = literal.trim();
    let digits = raw.strip_prefix(['-', '+']).unwrap_or(raw);
    let (radix, digits) = match digits.get(..2).map(str::to_ascii_lowercase).as_deref() {
        Some("0x") => (16, &digits[2..]),
        Some("0o") => (8, &digits[2..]),
        Some("0b") => (2, &digits[2..]),
        _ => (10, digits),
    };
    if digits.is_empty()
        || digits.starts_with(['-', '+'])
        || (radix == 10 && digits.starts_with('_'))
        || digits.contains("__")
        || digits.ends_with('_')
    {
        return None;
    }
    let clean = digits.replace('_', "");
    let value = i64::from_str_radix(&clean, radix).ok()?;
    if radix == 10 && clean.starts_with('0') && value != 0 {
        return None;
    }
    if raw.starts_with('-') {
        value.checked_neg()
    } else {
        Some(value)
    }
}

impl Delta {
    fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unknown, v) | (v, Self::Unknown) => v,
            (a, b) if a == b => a,
            _ => Self::Conflict,
        }
    }

    fn after(self, op: &IrOp) -> Self {
        if op.dst.as_deref() != Some("x2") {
            return self;
        }
        match op.kind {
            OpKind::Const => Self::Bytes(0),
            OpKind::Add if self == Self::Unknown => Self::Unknown,
            OpKind::Add if op.args[0] == "x2" => {
                if let Self::Bytes(base) = self
                    && let Some(sum) = immediate(&op.args[1]).and_then(|n| base.checked_add(n))
                {
                    return Self::Bytes(sum);
                }
                Self::Conflict
            }
            _ => Self::Conflict,
        }
    }
}

// Match the reference boundary convention: the earliest block in each function
// starts at delta zero. All other block entries merge function-local predecessors.
fn stack_inputs(blocks: &[IrBlock], f: &Function) -> Vec<Delta> {
    let mut inputs = vec![Delta::Unknown; blocks.len()];
    let mut outputs = inputs.clone();
    let first = f.members.first().copied();
    loop {
        let mut changed = false;
        for &id in &f.members {
            let b = &blocks[id];
            let input = if Some(id) == first {
                Delta::Bytes(0)
            } else {
                b.predecessors
                    .iter()
                    .filter(|p| f.members.contains(p))
                    .fold(Delta::Unknown, |value, &p| value.merge(outputs[p]))
            };
            let output = b.ops.iter().fold(input, Delta::after);
            changed |= inputs[id] != input || outputs[id] != output;
            inputs[id] = input;
            outputs[id] = output;
        }
        if !changed {
            return inputs;
        }
    }
}

fn stack_slot(raw: &str, sp: Delta) -> Option<i64> {
    let Delta::Bytes(base) = sp else { return None };
    let suffix = raw.strip_prefix("x2")?;
    if suffix.is_empty() {
        return Some(base);
    }
    if !suffix.starts_with(['+', '-']) {
        return None;
    }
    base.checked_add(suffix.parse().ok()?)
}

fn promote_stack(
    blocks: &mut [IrBlock],
    functions: &BTreeMap<u64, Function>,
    frontend_errors: bool,
) -> Result<(), String> {
    let mut slots = BTreeMap::new();
    for f in functions.values() {
        let inputs = stack_inputs(blocks, f);
        for &id in &f.members {
            let mut delta = inputs[id];
            for op in &blocks[id].ops {
                delta = delta.after(op);
                if matches!(op.kind, OpKind::Load | OpKind::Store)
                    && let Some(offset) = stack_slot(&op.args[0], delta)
                {
                    slots.insert(op.address, (&f.name, offset));
                }
            }
        }
    }
    if frontend_errors {
        for kind in [OpKind::Load, OpKind::Store] {
            if blocks
                .iter()
                .flat_map(|b| &b.ops)
                .any(|op| op.kind == kind && !slots.contains_key(&op.address))
            {
                return Err(format!("stack promotion left {} operations", kind.name()));
            }
        }
    }
    let mut defined_slots = BTreeSet::new();
    let mut read = BTreeSet::new();
    for op in blocks.iter_mut().flat_map(|b| &mut b.ops) {
        if matches!(op.kind, OpKind::Load | OpKind::Store) {
            let address = op
                .address
                .ok_or("stack access without instruction address")?;
            let &(name, offset) = slots.get(&op.address).ok_or_else(|| {
                format!("unresolved stack access at {:#x}: {}", address, op.args[0])
            })?;
            let sign = if offset < 0 { 'm' } else { 'p' };
            let slot = format!("stack_{name}_sp_{sign}{}", offset.unsigned_abs());
            defined_slots.insert(slot.clone());
            op.comment = format!("promoted from {name}:sp{offset:+}");
            if op.kind == OpKind::Load {
                op.kind = OpKind::Assign;
                op.args = vec![slot];
            } else {
                op.kind = OpKind::StateWrite;
                op.dst = Some(slot);
                op.args.remove(0);
            }
        }
        if op.kind == OpKind::Assign && op.args[0].starts_with("stack_") {
            read.insert(op.args[0].clone());
        }
    }
    if let Some(name) = read.difference(&defined_slots).next() {
        return Err(format!("dangling stack state read: {name}"));
    }
    for block in blocks {
        block.ops.retain(|op| {
            op.kind != OpKind::StateWrite || op.dst.as_ref().is_some_and(|s| read.contains(s))
        });
    }
    Ok(())
}

fn inline(blocks: &[IrBlock], functions: &BTreeMap<u64, Function>) -> Result<Vec<IrBlock>, String> {
    let main = &functions[&blocks[0].start];
    let mut output: BTreeMap<_, _> = main
        .members
        .iter()
        .map(|&id| (id, blocks[id].clone()))
        .collect();
    let mut next_id = blocks.len();
    for &caller in &main.members {
        let mut calls = blocks[caller]
            .ops
            .iter()
            .filter(|op| op.kind == OpKind::Call);
        let Some(call) = calls.next() else { continue };
        if calls.next().is_some() {
            return Err(format!("multiple calls in block {caller}"));
        }
        let helper = call
            .target
            .and_then(|address| functions.get(&address))
            .ok_or("missing callee")?;
        if helper.entry == main.entry {
            return Err("recursive call to main".into());
        }
        let mut continuations = blocks[caller]
            .successors
            .iter()
            .copied()
            .filter(|&id| id != helper.entry);
        let continuation = continuations.next().ok_or("missing call continuation")?;
        if continuations.next().is_some() {
            return Err("ambiguous call continuation".into());
        }

        let renamed: BTreeMap<_, _> = helper.members.iter().copied().zip(next_id..).collect();
        next_id += renamed.len();
        for (&id, &new_id) in &renamed {
            let mut clone = blocks[id].clone();
            clone.id = new_id;
            if clone.ops.iter().any(|op| op.kind == OpKind::Call) {
                return Err("nested helper call".into());
            }
            if clone.ops.iter().any(|op| op.kind == OpKind::Return) {
                clone.ops.retain(|op| op.kind != OpKind::Return);
                clone.successors = vec![continuation];
            } else {
                for id in &mut clone.successors {
                    *id = *renamed.get(id).ok_or("helper exits without return")?;
                }
            }
            output.insert(new_id, clone);
        }
        let block = output.get_mut(&caller).ok_or("missing caller block")?;
        block.ops.retain(|op| op.kind != OpKind::Call);
        block.successors = vec![renamed[&helper.entry]];
    }

    let mut incoming: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for b in output.values() {
        if b.ops
            .iter()
            .any(|op| matches!(op.kind, OpKind::Call | OpKind::Return))
        {
            return Err(format!("unresolved control flow in block {}", b.id));
        }
        for &target in &b.successors {
            if !output.contains_key(&target) {
                return Err(format!("missing successor {target}"));
            }
            incoming.entry(target).or_default().push(b.id);
        }
    }
    for b in output.values_mut() {
        b.predecessors = incoming.remove(&b.id).unwrap_or_default();
    }
    Ok(output.into_values().collect())
}

#[derive(Serialize, Debug)]
pub struct Prepared {
    pub instruction_count: usize,
    pub cfg_block_count: usize,
    pub blocks: Vec<IrBlock>,
}

pub fn prepare(dis: &Disassembly) -> Result<Prepared, String> {
    prepare_blocks(dis, lower_cfg(dis)?, false)
}

pub(crate) fn prepare_frontend(dis: &Disassembly) -> Result<Prepared, String> {
    let blocks = lower_cfg(dis).map_err(|e| crate::lower::frontend_lower_error(dis, e))?;
    prepare_blocks(dis, blocks, true)
}

fn prepare_blocks(
    dis: &Disassembly,
    mut blocks: Vec<IrBlock>,
    frontend_errors: bool,
) -> Result<Prepared, String> {
    if blocks.is_empty() {
        return Err("no IR blocks".into());
    }
    let functions = functions(&blocks)?;
    promote_stack(&mut blocks, &functions, frontend_errors)?;
    Ok(Prepared {
        instruction_count: dis.instructions.len(),
        cfg_block_count: blocks.len(),
        blocks: inline(&blocks, &functions)?,
    })
}
