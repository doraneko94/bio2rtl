use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub(super) fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

// These intermediate SV outputs (including SV embedded in edge-model JSON) differ at a register shift: RV32 uses rs2[4:0].
// Require the corrected file's digest and recover the frozen Python digest
// by undoing exactly that operand change. All other files compare directly.
#[derive(Deserialize)]
pub(super) struct ShiftFixture {
    operand: String,
    outputs: BTreeMap<String, String>,
}

impl ShiftFixture {
    pub(super) fn load() -> serde_json::Result<Self> {
        serde_json::from_str(include_str!("rv32-shift.json"))
    }

    pub(super) fn matches(&self, bytes: &[u8], expected: &str) -> bool {
        let Some(corrected) = self.outputs.get(expected) else {
            return hash(bytes) == expected;
        };
        if hash(bytes) != *corrected {
            return false;
        }
        let legacy = format!(">> {}", self.operand);
        let rv32 = format!(">> ({} & 32'd31)", self.operand);
        std::str::from_utf8(bytes)
            .is_ok_and(|sv| hash(sv.replace(&rv32, &legacy).as_bytes()) == expected)
    }
}
