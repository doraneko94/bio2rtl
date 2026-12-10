//! Size a fixed, SWD-programmed Pico image from its load addresses. The file
//! also contains debug tables, and initialized SRAM occupies space in both memories.
use super::*;

const XIP: u64 = 0x1000_0000;
const XIP_END: u64 = 0x1100_0000;

pub(super) fn footprint(headers: &str) -> Result<Value> {
    let mut segments = Vec::new();
    let mut highest = 0;
    let mut ram = 0;
    let mut stored_ram = 0;
    let mut boot = false;
    for line in headers
        .lines()
        .filter(|l| l.split_whitespace().next() == Some("LOAD"))
    {
        let fields: Vec<_> = line.split_whitespace().collect();
        let hex = |i: usize| -> Result<u64> {
            Ok(u64::from_str_radix(
                fields
                    .get(i)
                    .and_then(|s| s.strip_prefix("0x"))
                    .ok_or("invalid ELF LOAD field")?,
                16,
            )?)
        };
        let (vma, lma, file, mem) = (hex(2)?, hex(3)?, hex(4)?, hex(5)?);
        if file > mem {
            return Err("invalid ELF segment length".into());
        }
        if file > 0 {
            let end = lma.checked_add(file).ok_or("ELF address overflow")?;
            if lma < XIP || end > XIP_END {
                return Err("file-backed segment outside primary flash".into());
            }
            highest = highest.max(end - XIP);
            boot |= lma == XIP;
        }
        if (0x2000_0000..0x2008_2000).contains(&vma) {
            ram += mem;
            stored_ram += file;
        }
        segments.push(json!({"runtime_address":vma,"load_address":lma,"stored_bytes":file,"runtime_bytes":mem,"elf_alignment_bytes":hex(fields.len()-1)?}));
    }
    if !boot {
        return Err("no boot image at start of primary flash".into());
    }
    Ok(
        json!({"source":"ELF PT_LOAD physical addresses including gaps, boot image and SRAM initializers",
        "flash_span_bytes":highest,"initialized_sram_bytes":stored_ram,"sram_segment_bytes":ram,"segments":segments,
        "programming":"Program the ELF over SWD. The stock Pico 2 UF2 can contain a separate RP2350-E10 absolute block near the end of the 16 MiB address window."}),
    )
}

pub(super) fn select(service: &mut Value, parts: &[Value], image: Value) -> Result<()> {
    let board = &service["production_bom_requirements"];
    let Some(required) = image["flash_span_bytes"].as_u64() else {
        return Err("missing flash span".into());
    };
    let (old, profile) = parts
        .iter()
        .find_map(|p| {
            let name = p["part"].as_str()?;
            (p["boot_flash"].is_object() && board["parts"][name] == 1)
                .then_some((name, &p["boot_flash"]))
        })
        .ok_or("no reference boot flash")?;
    let names = board["parts"].as_object().ok_or("missing board profile")?;
    let mut best = None;
    let mut options = vec![];
    let q = &service["assembly_components_price"][0];
    for p in parts
        .iter()
        .filter(|p| p["boot_flash"]["interface"] == profile["interface"])
    {
        let f = &p["boot_flash"];
        let sector = f["sector_bytes"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("unknown sector size")?;
        let reserved = required.div_ceil(sector) * sector;
        let capacity = f["bytes"].as_u64().ok_or("unknown flash capacity")?;
        if capacity < reserved {
            continue;
        }
        let name = p["part"].as_str().ok_or("missing part")?;
        let mut bom = names.clone();
        bom.remove(old);
        bom.insert(name.into(), json!(1));
        bom.extend(service["devices"].as_object().ok_or("missing MCU")?.clone());
        let offers = pricing::component_offers(
            bom,
            parts,
            "Fixed ELF programmed over SWD, primary 3.3 V QSPI flash, unchanged crystal and power network. Excludes PCB, assembly and tax.",
        )?;
        let comparable = offers.as_array().into_iter().flatten().find(|o| {
            [
                "currency",
                "purchase_quantity_per_part",
                "retrieved",
                "comparable_basket",
            ]
            .iter()
            .all(|k| q[*k] == o[*k])
                && o["comparable_basket"].is_string()
        });
        if let Some(cost) = comparable.and_then(|o| o["component_subtotal_micros"].as_u64())
            && best.as_ref().is_none_or(|(price, _, _)| cost < *price)
        {
            best = Some((cost, name, offers.clone()));
        }
        options.push(json!({"part":name,"capacity_bytes":capacity,"erase_aligned_bytes":reserved,"offers":offers}));
    }
    let mut sizing = json!({"image":image,"reference_part":old,"options":options,"reference_offers":service["assembly_components_price"]});
    if let Some((_, name, offers)) = best {
        sizing["selected_part"] = json!(name);
        let mut updated = names.clone();
        service["assembly_components_price"] = offers;
        updated.remove(old);
        updated.insert(name.into(), json!(1));
        service["production_bom_requirements"]["parts"] = json!(updated);
        service["production_bom_requirements"]["scope"] =
            service["assembly_components_price"][0]["scope"].clone();
    } else if profile["bytes"].as_u64().is_none_or(|size| size < required) {
        service["assembly_components_price"] = Value::Null;
        sizing["reason"] = json!("No priced compatible flash covering the image");
    }
    service["flash_sizing"] = sizing;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_rejects_under_capacity_and_preserves_power_and_clock_parts() {
        let catalog = crate::deploy::selection::catalog(None).unwrap().0;
        let parts = catalog.as_array().unwrap();
        let mut original = json!({"devices":{"RP2040":1}});
        pricing::add_assembly_offers(&mut original, parts).unwrap();
        let choose = |bytes: u64| {
            let mut c = original.clone();
            select(&mut c, parts, json!({"flash_span_bytes":bytes})).unwrap();
            c
        };
        let small = choose(8192);
        let too_large = choose(2 * 1024 * 1024 + 1);
        let old = &small["flash_sizing"]["reference_part"];
        assert_ne!(&small["flash_sizing"]["selected_part"], old);
        assert_eq!(&too_large["flash_sizing"]["selected_part"], old);
        assert!(choose(17 * 1024 * 1024)["assembly_components_price"].is_null());
        for (part, n) in original["production_bom_requirements"]["parts"]
            .as_object()
            .unwrap()
        {
            if Some(part.as_str()) != old.as_str() {
                assert_eq!(&small["production_bom_requirements"]["parts"][part], n);
            }
        }
    }
    #[test]
    fn load_addresses_include_sram_initializers_and_exclude_bss() {
        let headers = "LOAD 0x0 0x10000000 0x10000000 0x200 0x200 R E 0x1000\nLOAD 0x2000 0x20000000 0x10001000 0x100 0x180 RW 0x1000\nLOAD 0x0 0x20010000 0x20010000 0x0 0x800 RW 0x1000";
        let image = footprint(headers).unwrap();
        assert_eq!(image["flash_span_bytes"], 4352);
        assert_eq!(image["initialized_sram_bytes"], 256);
        assert_eq!(image["sram_segment_bytes"], 2432);
        assert!(footprint(&headers.replace("0x10001000", "0x11000000")).is_err());
    }
}
