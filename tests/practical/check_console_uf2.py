"""Validate the three UF2s from the pinned Dabao build without flashing a board."""
import argparse
import hashlib
from pathlib import Path
import struct


# bao1x-api/offsets and the signature block in pinned Xous (see the build guide).
STARTS = {"loader": 0x60060000, "xous": 0x6009FD00, "apps": 0x602FFD00}
APP_END = 0x603DA000
FAMILY = 0xA7D76373


def check(path, start, limit, variant):
    raw = path.read_bytes()
    blocks, remainder = divmod(len(raw), 512)
    if not blocks or remainder:
        raise ValueError(f"{path}: incomplete or empty UF2")
    payload = bytearray()
    for i in range(blocks):
        offset = i * 512
        fields = struct.unpack_from("<8I", raw, offset)
        expected = (0x0A324655, 0x9E5D5157, 0x2000, start + len(payload),
                    256, i, blocks, FAMILY)
        if fields != expected or struct.unpack_from("<I", raw, offset + 508)[0] != 0x0AB16F30:
            raise ValueError(f"{path}: inconsistent UF2 header, address or trailer at block {i}")
        payload.extend(raw[offset + 32:offset + 288])
    free = limit - start - len(payload)
    if free < 0:
        raise ValueError(f"{path}: image exceeds its address range by {-free} bytes")
    if path.stem == "apps":
        for message in (b"BIO load successful", b"incomplete saved BIO program",
                        b"test [proc] [freemem] [interrupts] [panic] [env]"):
            if message not in payload:
                raise ValueError(f"{path}: missing BIO loader message {message!r}")
        for command in (b"test counter", b"test serialpdm"):
            if (command in payload) != (variant == "demo"):
                raise ValueError(f"{path}: {command!r} disagrees with the requested {variant} firmware")
    print(f"{path.name}: {blocks} blocks, {len(payload):,} programmed bytes, "
          f"0x{start:08x}..0x{start + len(payload):08x} (exclusive), SHA-256 {hashlib.sha256(raw).hexdigest()}")
    if path.stem == "apps":
        print(f"Application partition: {limit - start:,} bytes, {free:,} bytes free")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("release_directory", type=Path)
    parser.add_argument("--variant", choices=("generic", "demo"), default="generic",
                        help="expected command set in apps.uf2 (default: generic)")
    args = parser.parse_args()
    for (name, start), end in zip(STARTS.items(), [STARTS["xous"], STARTS["apps"], APP_END]):
        check(args.release_directory / f"{name}.uf2", start, end, args.variant)
