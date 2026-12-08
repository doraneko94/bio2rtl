//! Compare recovered storage with a trusted inventory using the historical role vocabulary.
use super::*;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Query {
    Recover {
        phase: PathBuf,
        certificates: PathBuf,
    },
    Compare {
        recovered: Value,
        trusted: Value,
    },
    ChangedBits {
        expression: Value,
        register: String,
        width: i64,
    },
    Domain {
        phase: Value,
        register: String,
        semantic_bits: Option<Vec<i64>>,
    },
}
pub(crate) fn evaluate(q: Query) -> Result<Value> {
    match q {
        Query::Recover {
            phase,
            certificates,
        } => super::model(&phase, &certificates),
        Query::Compare { recovered, trusted } => compare(&recovered, &trusted),
        Query::ChangedBits {
            expression,
            register,
            width,
        } => Ok(json!(changed_bits(&expression, &register, width))),
        Query::Domain {
            phase,
            register,
            semantic_bits,
        } => {
            let store = items(&phase["storage_optimization"]["register_storage"])
                .iter()
                .rfind(|row| row["register"] == register)
                .ok_or_else(|| format!("missing storage row {register}"))?;
            natural::domain(&phase, &register, store, semantic_bits.as_deref())
        }
    }
}

// These names belong to the reference inventory format. Circuit recovery never uses them.
fn reference_role(old: &str) -> Result<&str> {
    Ok(match old {
        "control_rise_bank" | "control_fall_bank" => old,
        "shared_protocol_PC" => "shared_counter",
        "rx_quotient" => "shift_observation_quotient",
        "P08" => "direct_state",
        "P12" => "selector_context",
        "gpio_input_snapshot" => "observation_snapshot",
        "G_DATA_19_18" => "gpio_data_payload",
        "G_DIR_19_18" => "gpio_direction_payload",
        "SDA_OE" => "open_drain_oe",
        _ => return Err(format!("unknown trusted role: {old}")),
    })
}
fn roles(v: &Value, trusted: bool) -> Result<Vec<Value>> {
    let mut counts = Map::new();
    for row in crate::semantic_json::array(&v["physical_state"])? {
        let role = if trusted {
            reference_role(name(&row["name"])?)?
        } else {
            name(&row["role"])?
        };
        *counts.entry((role, int(&row["bits"])?)).or_insert(0usize) += 1;
    }
    Ok(counts
        .into_iter()
        .map(|((role, bits), count)| json!({"role":role,"bits":bits,"count":count}))
        .collect())
}
fn compare(recovered: &Value, trusted: &Value) -> Result<Value> {
    let actual = roles(recovered, false)?;
    let expected = roles(trusted, true)?;
    let bits = |v: &Value| -> Result<i64> {
        crate::semantic_json::array(&v["non_dff_state"])?
            .iter()
            .map(|r| int(&r["bits"]))
            .sum()
    };
    let dff = recovered
        .get("physical_dff_bits")
        .ok_or("missing recovered DFF count")?
        == trusted
            .get("physical_dff_bits")
            .ok_or("missing trusted DFF count")?;
    let non = bits(recovered)? == bits(trusted)?;
    let matches = actual == expected;
    Ok(
        json!({"status":if dff && non && matches {"PASS"}else{"FAIL"}, "dff_bits_match":dff,
              "non_dff_bits_match":non,"normalized_role_inventory_match":matches,
              "recovered_inventory":actual,"trusted_inventory":expected}),
    )
}
