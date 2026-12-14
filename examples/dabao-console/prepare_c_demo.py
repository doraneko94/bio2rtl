#!/usr/bin/env python3
"""Prepare the demo console source for a freshly compiled, qualified C image."""
import argparse
import csv
import hashlib
from pathlib import Path
import shutil
import zlib

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
DEMO = {
    "counter_capture_8bit": "0xb357_93c8",
    "serial_pdm_8bit": "0x6ba8_00b6",
}
# APP_BIO_CODE_INDICES covers 120 consecutive 32-byte keystore records
# in the Xous revision pinned by the README.
SLOT_BYTES = 120 * 32


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("demo", choices=DEMO)
    p.add_argument("binary", type=Path)
    p.add_argument("output", type=Path, help="new directory for replacement sources")
    a = p.parse_args()

    image = a.binary.read_bytes()
    if not image or len(image) > SLOT_BYTES:
        p.error("image must fit the Dabao BIO program slot")
    with (ROOT / "docs/compiled-ic/backend-qualification.tsv").open(newline="") as f:
        qualified = [r for r in csv.DictReader(f, delimiter="\t")
                     if r["group"] == "demo" and r["case"] == a.demo]
    if len(qualified) != 1 or qualified[0]["image_sha256"] != hashlib.sha256(image).hexdigest():
        p.error("binary does not match the qualified C demo; do not use the demo pin driver")
    if a.output.exists():
        p.error("choose a new output directory")

    rel = Path("apps-dabao/dabao-console/src/cmds/test.rs")
    template = HERE / "replacement"
    source = (template / rel).read_text(encoding="utf-8")
    marker = DEMO[a.demo]
    # The published replacement originally checks the assembly image. Check
    # that the template and that image agree before binding the new image.
    original = (ROOT / "examples" / a.demo / "program.bin").read_bytes()
    if len(original) > SLOT_BYTES:
        p.error("published image exceeds the BIO slot")
    old_crc = zlib.crc32(original.ljust(SLOT_BYTES, b"\0"))
    if int(marker.replace("_", ""), 16) != old_crc or source.count(marker) != 1:
        p.error("console template no longer matches the published assembly image")
    crc = zlib.crc32(image.ljust(SLOT_BYTES, b"\0"))
    replacement = f"0x{crc >> 16:04x}_{crc & 0xffff:04x}"

    shutil.copytree(template, a.output)
    (a.output / rel).write_text(source.replace(marker, replacement), encoding="utf-8")
    print(f"{a.demo}: {len(image)} bytes, padded CRC-32 {replacement}")
    print(f"Replacement sources: {a.output.resolve()}")


if __name__ == "__main__":
    main()
