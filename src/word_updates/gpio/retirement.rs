//! Export individual arithmetic/writeback and successor rules to an independent
//! pinned-CPU retirement harness. No rule in this file feeds synthesis.
use super::*;
pub(super) fn oracle(dis: &Disassembly, p: &Program) -> Result<serde_json::Value> {
    let mut sites = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut entries = Vec::new();
    let mut excluded = Vec::new();
    for i in &dis.instructions {
        let Some(b) = p.code.get(&i.address) else {
            continue;
        };
        let raw = u32::from_str_radix(&i.raw_bytes, 16).map_err(|e| e.to_string())?;

        if b.code.0 == "sw" {
            excluded.push(json!({"pc":i.address,"word":raw,"reason":"memory write"}));
            continue;
        }
        let mut g = Graph::default();
        let zero = g.constant(0);
        let mut sources = Vec::new();
        for op in &b.code.1 {
            if let Operand::Reg(r) = op {
                sources.push(*r);
            }
        }
        if !matches!(b.code.1.last(), Some(Operand::Address(_))) || b.code.0 == "jal" {
            if sources.is_empty() {
                return Err(format!(
                    "missing destination for instruction at {:#x}",
                    i.address
                ));
            }
            sources.remove(0);
        }
        let lhs = g.add(Expr::Register(1));
        let rhs = g.add(Expr::Register(2));
        let action = evaluate(&mut g, &b.code, |r| {
            if r == 0 {
                Ok(zero)
            } else if Some(&r) == sources.first() {
                Ok(lhs)
            } else if Some(&r) == sources.get(1) {
                Ok(rhs)
            } else {
                Err("operand was not decoded".into())
            }
        })?;
        let fall = (i.raw_bytes.len() / 2) as u32;
        let displacement = |x: &Operand| -> Result<u32> {
            if let Operand::Address(t) = x {
                Ok(t.wrapping_sub(i.address as u32))
            } else {
                Err("missing branch address".into())
            }
        };
        let (dest, data, delta) = match action {
            Action::Write(rd, v) => (rd, v, g.constant(fall)),
            Action::Continue => (0, zero, g.constant(displacement(b.code.1.last().unwrap())?)),
            Action::Branch(pred) => {
                let t = g.constant(displacement(b.code.1.last().unwrap())?);
                let f = g.constant(fall);
                (0, zero, g.select(pred, t, f))
            }
        };
        let a = sources.first().copied().unwrap_or(63);
        let second = sources.get(1).copied().unwrap_or(63);
        sites.insert(
            i.address,
            json!({"word":raw,"successors":b.successors,"rd":dest,"source1":a,"source2":second}),
        );
        if !seen.insert((raw, i.raw_bytes.len())) {
            continue;
        }
        let mut branches = String::from(
            "module oracle #(parameter WORD=0)(input [31:0] lhs,rhs,output [5:0] rd,rs1,rs2,output [31:0] d,n);\n",
        );
        g.emit_nodes(&mut branches, |r| {
            if r == 1 { "lhs".into() } else { "rhs".into() }
        });
        writeln!(
            branches,
            "assign rd=6'd{dest},rs1=6'd{a},rs2=6'd{second},d=n{data},n=n{delta}; endmodule"
        )
        .unwrap();
        entries.push(json!({"word":raw,"bytes":fall,"pc":i.address,"rule":branches}));
    }
    Ok(json!({"included":entries,"excluded":excluded,"sites":sites}))
}
