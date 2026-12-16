use serde_json::{Value, json};
use std::{fs, process::Command};

fn spec(source: &str, bin: Option<&[u8]>) -> Result<Value, String> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "bio-stock-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("renamed.dis"), source).unwrap();
    if let Some(bytes) = bin {
        fs::write(dir.join("renamed.bin"), bytes).unwrap();
    }
    let result = Command::new(env!("CARGO_BIN_EXE_bio2rtl"))
        .args(["spec", "renamed.dis", "-o", "spec"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let report = if result.status.success() {
        for file in ["report.html", "architecture.svg"] {
            assert!(dir.join("spec").join(file).metadata().unwrap().len() > 0);
        }
        Ok(serde_json::from_slice(&fs::read(dir.join("spec/report.json")).unwrap()).unwrap())
    } else {
        Err(String::from_utf8(result.stderr).unwrap())
    };
    fs::remove_dir_all(dir).unwrap();
    report
}

const BLINK: &str = include_str!("fixtures/stock-bio/blink.dis");
const DRIVER: &str = include_str!("fixtures/stock-bio/test-ws2812.dis");
const IMAGE: &[u8] = include_bytes!("fixtures/stock-bio/test-ws2812.bin");

#[test]
fn counted_gpio_writes_have_a_closed_retirement_orbit() {
    let r = spec(BLINK, None).unwrap();
    let f = &r["functions"]["features"]["F1"];
    assert_eq!(f["kind"], "periodic");
    assert_eq!(f["outputs"], json!({"21":0}));
    assert_eq!(f["evidence"]["period_retirements"], 72);
    assert_eq!(f["evidence"]["high_retirements"], 32);
    assert_eq!(f["evidence"]["low_retirements"], 40);
    let drive = 1 << 21;
    assert_eq!(
        f["evidence"]["transitions_retirements_data_oe"],
        json!([
            [0, 0, 0],
            [6, 0, drive],
            [9, drive, drive],
            [41, 0, drive],
            [81, drive, drive]
        ])
    );
    let s = &r["semiconductor_selection"];
    assert!(
        s["functional_substitutions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["part"] == "TLC555" && c["classification"] == "FUNCTIONAL_ALTERNATIVE")
    );
    assert!(
        s["specialist_ics"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["coverage"] != "CONDITIONAL_WHOLE")
    );
    assert_eq!(r["source_assessment"]["sampled_semantics_available"], false);
}

#[test]
fn linked_data_is_included_in_the_image_but_not_decoded_as_code() {
    let r = spec(DRIVER, Some(IMAGE)).unwrap();
    assert_eq!(
        r["machine_sha256"],
        "220cc2db4019cd0c333ed78fef43114e8e7960838dfedbd78f11c007950b4175"
    );
    assert_eq!(r["bio_image_bytes"], 692);
    assert_eq!(r["linked_image"]["code_bytes"], 292);
    assert_eq!(r["linked_image"]["data_bytes"], 400);
    assert_eq!(
        r["linked_image"]["relocated_instruction_pcs"],
        json!([0xe0])
    );
    let resolved = DRIVER.replace(
        "00040413          \tmv\tx8,x8",
        "12440413          \taddi\tx8,x8,292",
    );
    assert_ne!(resolved, DRIVER);
    let linked = spec(&resolved, Some(IMAGE)).unwrap();
    assert_eq!(
        linked["linked_image"]["relocated_instruction_pcs"],
        json!([])
    );
    assert_eq!(linked["machine_sha256"], r["machine_sha256"]);
    assert_eq!(linked["instruction_timing"], r["instruction_timing"]);
    assert!(
        r["functions"]["residual"]
            .as_array()
            .is_some_and(|v| !v.is_empty())
    );
    assert_eq!(r["source_assessment"]["all_outputs_recognized"], false);
    assert!(r.get("hardware_verification").is_none());
    assert!(r.get("physical_test").is_none());
}

#[test]
fn linked_inventory_rejects_unbounded_omissions_and_unrelated_image_edits() {
    assert!(
        spec(DRIVER, None)
            .unwrap_err()
            .contains("matching linked .bin")
    );
    for (at, mask) in [(0x20, 1), (0xe0, 0x80), (0x124, 1)] {
        let mut changed = IMAGE.to_vec();
        changed[at] ^= mask;
        assert!(spec(DRIVER, Some(&changed)).is_err(), "{at:#x}");
    }
    assert!(
        spec(
            &DRIVER.replace("__bio_postlink_code_end", "ordinary"),
            Some(IMAGE)
        )
        .is_err()
    );
    let duplicate = format!("00000000 <__bio_postlink_code_end>:\n{DRIVER}");
    assert!(
        spec(&duplicate, Some(IMAGE))
            .unwrap_err()
            .contains("ambiguous")
    );
    assert!(spec(DRIVER, Some(&IMAGE[..0x124])).is_err());
    assert!(
        spec(
            "0: 0001 nop\n0002 <__bio_postlink_code_end>:\n...",
            Some(&[1, 0, 0, 0])
        )
        .unwrap_err()
        .contains("fall through")
    );
}
