use bio2rtl::disassembly::{image_from_listing, parse};
use std::{path::Path, process::Command};

#[test]
fn decoded_aliases_preserve_bio_register_roles_and_control_flow() {
    for asm in ["mv gpset,x7", "addi x22,t2,0", "mv s6,t2"] {
        let d = parse(&format!("0: 00038b13  {asm}\n4: bff5  j 0")).unwrap();
        assert_eq!(d.instructions[0].operands, ["gpset", "x7"]);
        assert_eq!(d.instructions[1].target(), Some(0));
    }
    let d = parse("0: 1e 8c  c.mv s8,t2\n2: 13 00 00 00  nop").unwrap();
    assert_eq!(d.instructions[0].operands, ["dirout", "x7"]);
}

#[test]
fn unimplemented_io_side_effects_do_not_lower_as_ordinary_registers() {
    for s in [
        "0: 00080293  mv t0,fifo0",
        "0: 000a22b3  slt t0,quant,x0",
        "0: 001b0b13  addi gpset,gpset,1",
        "0: 00080037  lui x0,0x80",
        "0: 0000016f  jal x2,0",
    ] {
        let dis = parse(s).unwrap();
        assert!(bio2rtl::lower::lower_cfg(&dis).is_err(), "{s}");
    }
}

#[test]
fn executable_inputs_reject_changes_to_value_direction_address_and_length() {
    for invalid in [
        "0: 00000013  mv gpset,x7",
        "0: 8c1e  mv dirin,x7",
        "0: 000403b7  lui x7,0x41",
        "0: 0000006f  j 4",
        "0: 0001  nop\n4: 0001  nop",
        "0: 8c1e  mv dirout,x6",
        "0: 0485  c.addi16sp x9,1",
        "0: 4000  c.lwsp x8,0(x8)",
        "0: 00008c1e  mv dirout,x7",
        "0: 00000013  nop\n4: broken  nop",
        "0: 00000013  nop\nx10: 0001  nop",
        "0: 00000013  nop\n0002 <alias>:\n2: 0001  nop",
    ] {
        assert!(parse(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn all_bundled_listings_match_linked_binaries_and_old_invalid_inputs_fail_check() {
    use sha2::{Digest, Sha256};
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixtures: serde_json::Value =
        serde_json::from_str(include_str!("../docs/baseline/executable-inputs.json")).unwrap();
    for (name, row) in fixtures["examples"].as_object().unwrap() {
        let file = row["file"].as_str().unwrap();
        let d = root.join("examples").join(name).join(file);
        let image = image_from_listing(&d).unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(image.bytes)),
            row["linked_binary_sha256"]
        );
        let old = root
            .join("tests/fixtures/python-listings")
            .join(name)
            .join(file);
        let r = Command::new(env!("CARGO_BIN_EXE_bio2rtl"))
            .arg("check")
            .arg(old)
            .arg("-c")
            .arg(d.with_file_name("bio2rtl.toml"))
            .output()
            .unwrap();
        assert!(!r.status.success(), "{name}");
    }
}

#[test]
fn encoded_shift_count_can_request_quantum_even_with_an_ordinary_destination() {
    for (word, asm) in [
        ("01d2", "c.slli x3,0x14"),
        ("8051", "c.srli x8,0x14"),
        ("8451", "c.srai x8,0x14"),
        ("000a0037", "lui x0,0xa0"),
    ] {
        let d = parse(&format!("0: {word} {asm}")).unwrap();
        assert!(
            bio2rtl::lower::lower_cfg(&d)
                .unwrap_err()
                .contains("phantom_quantum_wait")
        );
    }
    let d = parse("0: 01ce c.slli x3,0x13").unwrap();
    assert!(bio2rtl::lower::lower_cfg(&d).is_ok());
    let d = parse("0: 6005 c.lui x0,1\n2: 0005 c.nop 1\n4: 00006c33 add x24,x0,x0");
    // An inconsistent opcode remains invalid even next to valid hint spellings.
    assert!(d.is_err());
    let d = parse("0: 6005 c.lui x0,1\n2: 0005 c.nop 1\n4: 00628033 add x0,x5,x6").unwrap();
    assert!(bio2rtl::lower::lower_cfg(&d).unwrap()[0].ops.is_empty());
    for s in [
        "0: 01ce c.slli64 x3",
        "0: 0005 c.nop 2",
        "0002 <bad>:\n0: 0001 nop",
    ] {
        assert!(parse(s).is_err(), "{s}");
    }
}

#[test]
fn nonunique_symbols_leave_the_numeric_executable_valid() {
    let d = parse("0 <cut>:\n0: 0001 nop\n2 <cut>:\n2: 0001 nop").unwrap();
    assert!(!d.labels.contains_key("cut"));
    assert_eq!(d.instructions.len(), 2);
}

#[test]
fn gpio_word_write_and_read_are_distinct_observable_operations() {
    use bio2rtl::lower::{OpKind, lower_cfg};
    for text in [
        "0: 8aaa mv x21,x10\n2: 8456 mv x8,x21",
        "0: 8aaa mv gpio,a0\n2: 8456 mv s0,gpio",
    ] {
        let cfg = lower_cfg(&parse(text).unwrap()).unwrap();
        let ops = &cfg[0].ops;
        assert_eq!(ops[0].kind, OpKind::GpioWrite);
        assert_eq!(ops[0].dst, None);
        assert_eq!(ops[0].args, ["x10"]);
        assert_eq!(ops[1].kind, OpKind::GpioRead);
        assert_eq!(ops[1].dst.as_deref(), Some("x8"));
    }
}

#[test]
fn substitution_of_an_address_requires_encoding_and_unique_symbol_agreement() {
    // A branch to PC 166. GNU prints a6; bio-sim spells the ABI token fifo0.
    let mut listing = String::from("0000 <entry>:\n0: 0a000363 beq x0,x0,fifo0 <entry+0xa6>\n");
    for pc in (4..=166).step_by(2) {
        listing.push_str(&format!("{pc:x}: 0001 nop\n"));
    }
    let parsed = bio2rtl::disassembly::parse(&listing).unwrap();
    assert_eq!(parsed.instructions[0].target(), Some(166));
    for wrong in [
        listing.replace("fifo0", "x15"),
        listing.replace("+0xa6", "+0xa4"),
        listing.replace("<entry+0xa6>", "<missing+0xa6>"),
        listing.replace("fifo0 <entry+0xa6>", "fifo0"),
        listing.replace("0a000363", "0a000263"),
        listing.replace("beq x0,x0", "beq x1,x0"),
        listing.replacen("\n4: 0001", "\n0004 <entry>:\n4: 0001", 1),
        listing.replacen("\n4: 0001", "\n0004 <fifo0>:\n4: 0001", 1),
    ] {
        assert!(bio2rtl::disassembly::parse(&wrong).is_err());
    }
}
