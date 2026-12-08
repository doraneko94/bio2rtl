//! Closed RV32IC GPIO programs. Validate machine fields independently of the
//! mnemonic column; the official RTL executes the image, including errata.
use super::Result;
use std::collections::BTreeSet;
fn signed(x: u32, w: u32) -> i32 {
    ((x << (32 - w)) as i32) >> (32 - w)
}
pub(super) fn validate(bytes: &[u8], quantum_wait: bool) -> Result<()> {
    let mut starts = BTreeSet::new();
    let mut targets = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        let half = u16::from_le_bytes(
            bytes
                .get(pos..pos + 2)
                .ok_or("truncated instruction")?
                .try_into()?,
        );
        let h = u32::from(half);
        starts.insert(pos as i32);
        let wide = h & 3 == 3;
        let size = if wide { 4 } else { 2 };
        let mut fall = true;
        let writable = |r: u32| r < 16 || (21..=26).contains(&r) || (quantum_wait && r == 20);
        let readable = |r: u32| r < 16 || r == 21;
        let valid = if wide {
            let w = u32::from_le_bytes(
                bytes
                    .get(pos..pos + 4)
                    .ok_or("truncated word")?
                    .try_into()?,
            );
            let rd = (w >> 7) & 31;
            let a = (w >> 15) & 31;
            let b = (w >> 20) & 31;
            let f = (w >> 12) & 7;
            match w & 127 {
                0x37 => writable(rd),
                0x13 => {
                    writable(rd)
                        && readable(a)
                        && match f {
                            1 => w >> 25 == 0,
                            5 => matches!(w >> 25, 0 | 32),
                            _ => true,
                        }
                }
                0x33 => {
                    writable(rd)
                        && readable(a)
                        && readable(b)
                        && (w >> 25 == 0 || (w >> 25 == 32 && matches!(f, 0 | 5)))
                }
                0x63 => {
                    let off = ((w >> 31) << 12)
                        | (((w >> 7) & 1) << 11)
                        | (((w >> 25) & 63) << 5)
                        | (((w >> 8) & 15) << 1);
                    targets.push(pos as i32 + signed(off, 13));
                    readable(a) && readable(b) && !matches!(f, 2 | 3)
                }
                0x6f => {
                    let off = ((w >> 31) << 20)
                        | (w & 0xff000)
                        | (((w >> 20) & 1) << 11)
                        | (((w >> 21) & 1023) << 1);
                    targets.push(pos as i32 + signed(off, 21));
                    fall = false;
                    rd == 0
                }
                _ => false,
            }
        } else {
            let rd = (h >> 7) & 31;
            let b = (h >> 2) & 31;
            match (h & 3, h >> 13) {
                (1, 0) => rd < 16,
                (1, 2) => writable(rd) && rd != 0,
                (1, 3) => rd > 0 && rd != 2 && writable(rd) && (h & 0x107c) != 0,
                (1, 4) => ((h >> 10) & 3 == 2) || h & (1 << 12) == 0,
                (1, 5) => {
                    let off = ((h >> 12 & 1) << 11)
                        | ((h >> 11 & 1) << 4)
                        | ((h >> 9 & 3) << 8)
                        | ((h >> 8 & 1) << 10)
                        | ((h >> 7 & 1) << 6)
                        | ((h >> 6 & 1) << 7)
                        | ((h >> 3 & 7) << 1)
                        | ((h >> 2 & 1) << 5);
                    targets.push(pos as i32 + signed(off, 12));
                    fall = false;
                    true
                }
                (1, 6 | 7) => {
                    let off = ((h >> 12 & 1) << 8)
                        | ((h >> 10 & 3) << 3)
                        | ((h >> 5 & 3) << 6)
                        | ((h >> 3 & 3) << 1)
                        | ((h >> 2 & 1) << 5);
                    targets.push(pos as i32 + signed(off, 9));
                    true
                }
                (2, 4) => {
                    b != 0
                        && rd != 0
                        && writable(rd)
                        && readable(b)
                        && (h & (1 << 12) == 0 || readable(rd))
                }
                _ => false,
            }
        };
        if !valid {
            return Err(format!("UNSUPPORTED: GPIO cycle profile instruction at {pos:#x}").into());
        }
        pos += size;
        if fall {
            targets.push(pos as i32);
        }
    }
    if starts.is_empty() || targets.iter().any(|x| !starts.contains(x)) {
        return Err("UNSUPPORTED: control can leave the validated GPIO image".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate;
    #[test]
    fn explicit_quantum_wait_requires_a_sampled_time_contract() {
        let code = [0x00000a13u32.to_le_bytes(), 0x0000006fu32.to_le_bytes()].concat();
        assert!(validate(&code, true).is_ok());
        assert!(validate(&code, false).is_err());
    }
    #[test]
    fn control_targets_must_be_in_the_image_and_aligned_to_instructions() {
        assert!(validate(&[0x01, 0xa0], false).is_ok()); // c.j .
        assert!(validate(&[0x01, 0x00], false).is_err()); // NOP falls out
        assert!(validate(&0x0020006fu32.to_le_bytes(), false).is_err()); // JAL x0,+2
        assert!(validate(&0x00000067u32.to_le_bytes(), false).is_err()); // indirect JALR
        assert!(validate(&[0x13, 0], false).is_err());
    }
}
