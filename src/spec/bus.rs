//! Bounded black-box register transactions on the recovered bus. Selectors
//! outside the tested window and unobserved histories remain uncharacterized.
use super::*;
use crate::event_sim::i2c::Harness;

pub(super) fn registers(
    p: &Program<'_>,
    clk: u32,
    data: u32,
    addr: u8,
    report: &mut Value,
) -> Result<()> {
    let fresh = || Harness::on_pins(p, None, clk, data, false);
    let mut observations = Vec::new();
    let mut releases = Vec::new();
    let mut output_selectors = BTreeSet::new();
    for reg in 0..4 {
        let initial = fresh()?.read_register(addr, reg)?;
        let mut writes = Vec::new();
        let mut zero = None;
        for byte in [0u8, 1, 2, 3, 255] {
            let mut bus = fresh()?;
            let ack = bus.write_register(addr, reg, byte)?;
            let oe = bus.sim.oe();
            let out = bus.sim.output() & oe;
            if ack == [true; 3] {
                if byte == 0 {
                    zero = Some((oe, out));
                }
                if let Some((oe0, data0)) = zero {
                    if byte == 255 && oe0 & !oe != 0 {
                        releases.push((reg, oe0 & !oe));
                    }
                    if byte != 0 && oe == oe0 && out != data0 {
                        output_selectors.insert(reg);
                    }
                }
            }
            let read = bus.read_register(addr, reg)?;
            writes.push(json!({"byte":byte,"ack_high":ack,"driven_mask_after_stop":oe,"driven_data_after_stop":out,"readback":read,"sda_released_after_read":bus.sim.oe()&(1<<data)==0}));
        }
        observations.push(json!({"selector":reg,"reset_read":initial,"writes":writes}));
    }
    let mut inputs = Vec::new();
    let mut input_selectors = BTreeSet::new();
    for &(direction, pads) in &releases {
        for pad in (0..32).filter(|&p| p != clk && p != data && pads >> p & 1 != 0) {
            for reg in 0..4 {
                let mut values = Vec::new();
                for level in [false, true] {
                    let mut bus = fresh()?;
                    if bus.write_register(addr, direction, 255)? != [true; 3]
                        || bus.sim.oe() >> pad & 1 != 0
                    {
                        break;
                    }
                    bus.set(pad, level);
                    bus.hold("external input stable")?;
                    values.push(bus.read_register(addr, reg)?);
                }
                if let [Some(low), Some(high)] = values.as_slice()
                    && low != high
                {
                    inputs.push(json!({"selector":reg,"direction_selector":direction,"released_gpio":pad,"read_low":low,"read_high":high}));
                    input_selectors.insert(reg);
                }
            }
        }
    }
    for (key, values) in [
        ("direction_register", releases.iter().map(|r| r.0).collect()),
        ("input_register", input_selectors),
        ("output_register", output_selectors),
    ] {
        if values.len() == 1 {
            report["properties"][key] = json!(values.first());
        }
    }
    report["external_input_trials"] = json!(inputs);
    report["register_probes"] = json!(observations);
    report["register_probe_contract"] = json!(
        "Selectors 0..3; fresh initialized event IR per trial. S AddrW selector Sr AddrR byte NACK P. Writes use S AddrW selector value P. Other pads externally high except the released input under test. Register roles describe finite observations."
    );
    Ok(())
}
