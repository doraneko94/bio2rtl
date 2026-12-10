//! GPIO observations and side effects in each optimized basic block.
use crate::lower::{IrBlock, OpKind};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Boundary {
    pub block_id: usize,
    pub reads_external_input: bool,
    pub output_kinds: Vec<OpKind>,
}

pub fn analyze(blocks: &[IrBlock]) -> Vec<Boundary> {
    use OpKind::*;
    // The frontend contract lists side effects once in alphabetical opcode order.
    let writes = [
        GpioClearN,
        GpioDirClear,
        GpioDirSet,
        GpioMask,
        GpioSet,
        GpioWrite,
    ];
    blocks
        .iter()
        .filter_map(|block| {
            let contains = |kind| block.ops.iter().any(|op| op.kind == kind);
            let reads_external_input = contains(GpioRead);
            let output_kinds: Vec<_> = writes.into_iter().filter(|&kind| contains(kind)).collect();
            (reads_external_input || !output_kinds.is_empty()).then_some(Boundary {
                block_id: block.id,
                reads_external_input,
                output_kinds,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{disassembly, lower};

    #[test]
    fn separates_gpio_reads_from_output_effects_and_deduplicates_writes() {
        let program = disassembly::parse_listing(
            "0: 1111  mv gpset,x7\n2: 1111  mv x3,gpio\n4: 1111  mv dirout,x7\n6: 1111  mv gpset,x7\n8: 1111  j a\na: 1111  j a",
        ).unwrap();
        let boundaries = analyze(&lower::lower_cfg(&program).unwrap());
        assert_eq!(boundaries.len(), 1);
        let boundary = &boundaries[0];
        assert_eq!(boundary.block_id, 0);
        assert!(boundary.reads_external_input);
        assert_eq!(boundary.output_kinds, [OpKind::GpioDirSet, OpKind::GpioSet]);
    }
}
