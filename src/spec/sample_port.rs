//! Bind a complete fixed-direction kernel to one simultaneously sampled port.
use super::*;
pub(super) fn configuration(g: &FunctionGraph, d: &Value, dir: &Path) -> Result<Option<Value>> {
    let Some(k) = g.kernel.as_ref() else {
        return Ok(None);
    };
    let port = &d["sample_port"];
    let Some(pkg) = port["pa0_up_pins"].as_array() else {
        return Ok(None);
    };
    let signals = k.signals();
    let Some(mapping) = k.mapping(0..pkg.len()) else {
        return Ok(Some(
            json!({"implementation":"Timer-paced CPU on a single GPIO port","devices":{d["part"].as_str().unwrap():1},"status":"PARTIAL MATCH","assignments":[],"unassigned":[format!("{} distinct GPIOs required; this simultaneous port template exposes {} pads. Multi-port sampling and publication are unmodeled.", signals.len(),pkg.len())],"qualification":"NOT_TESTED"}),
        ));
    };
    let hz = port["clock_hz"].as_u64().ok_or("missing timer clock")?;
    if g.evidence["sample_contract"]["quantum_divider_raw"]
        .as_u64()
        .is_some_and(|q| q < 65536 || q & 65535 != 0)
    {
        return Ok(None);
    }
    let period = &g.evidence["sample_contract"]["sample_period_seconds"];
    let max_counts = port["period_counts_max"]
        .as_u64()
        .ok_or("missing timer count limit")?;
    let (counts, origin, source_exact) = match super::pico_service::sample_counts(period, hz) {
        Ok((c, s)) if c <= max_counts => (c, s, (!period.is_null()).then_some(true)),
        _ => (
            super::pico_service::sample_counts(&Value::Null, hz)?.0,
            "Illustrative 1 ksample/s setting; recovered source period is outside this timer grid",
            Some(false),
        ),
    };
    let (timer, glue) = match port["backend"].as_str() {
        Some("stm32_tim3") => ("TIM3", include_str!("sample_port/stm32.c")),
        Some("avr_tca") => ("TCA0.SINGLE", include_str!("sample_port/avr.c")),
        _ => return Ok(None),
    };
    let folder = format!("port-{}", d["part"].as_str().unwrap());
    let sub = dir.join(&folder);
    fs::create_dir_all(&sub)?;
    fs::write(sub.join("update.c"), k.source())?;
    fs::write(
        sub.join("wiring.h"),
        k.service_wiring(&mapping, hz, counts)?,
    )?;
    fs::write(sub.join("main.c"), glue)?;
    let pins=signals.iter().enumerate().map(|(i,bit)|json!({"bio_gpio":bit,"port":format!("PA{i}"),"physical_pin":pkg[i],"direction":if k.is_output(*bit){"output"}else{"input"}})).collect::<Vec<_>>();
    let workload = super::workload::estimate(g, d, &mapping);
    Ok(Some(
        json!({"implementation":"Timer-paced CPU on a single GPIO port","devices":{d["part"].as_str().unwrap():1},"status":"PARTIAL MATCH","unassigned":[],"assignments":[{"peripheral":timer,"reload":counts-1,"cpu":"One initialized state transfer per observed overflow","pin_bindings":pins,"package":port["package"]}],"internal_cpu_model":workload,"external_components":port["external_components"],"supply_pairs_vdd_gnd":port["supply_pairs_vdd_gnd"],"supply_conditions":port["supply_conditions"],"supply_source":port["supply_source"],"program":format!("{folder}/main.c"),"timing":{"clock_hz":hz,"counts":counts,"sample_rate":{"numerator":hz,"denominator":counts},"origin":origin,"source_setting_exact":source_exact,"wcet":null,"service":"Flag polling; coalescing possible. Verify clock configuration, GPIO settling and completion before each wrap."},"electrical":"3.3 V, push-pull output, high-impedance input; load and pad timing unqualified","qualification":"NOT_TESTED","source":port["source"]}),
    ))
}
