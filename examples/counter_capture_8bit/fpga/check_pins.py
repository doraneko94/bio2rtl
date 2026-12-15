"""Check the implemented board port bits against the two ULX3S PCB revisions."""
import argparse
import json
from pathlib import Path


# PCB pad order on J1: D0 through D7 run from pad 11 through pad 18.
LED_BALLS = ("C10", "B9", "A8", "A7", "B8", "C8", "C7", "C6")
INPUT_BALLS = {"COUNT": "B11", "CAPTURE": "A10", "RESET": "A11", "clk": "G2"}


def check(routed, database):
    module, = json.loads(routed.read_text())["modules"].values()
    balls = json.loads(database.read_text())["packages"]["CABGA381"]
    ports = module["ports"]
    pads = [cell for cell in module["cells"].values() if cell["type"] == "TRELLIS_IO"]
    expected = {name: [ball] for name, ball in INPUT_BALLS.items()}
    expected["led"] = LED_BALLS
    assert set(ports) == set(expected) and len(pads) == 12
    for port, sites in expected.items():
        bits = ports[port]["bits"]
        output = port == "led"
        assert len(bits) == len(sites)
        assert ports[port]["direction"] == ("output" if output else "input")
        for bit, site in zip(bits, sites):
            pad, = [p for p in pads if p["connections"]["B"] == [bit]]
            location = balls[site]
            bel = "X{col}/Y{row}/PIO{pio}".format(**location)
            attrs = pad["attributes"]
            assert (attrs["LOC"], attrs["NEXTPNR_BEL"]) == (site, bel), (port, site, attrs)
            assert pad["parameters"]["DIR"] == ("OUTPUT" if output else "INPUT")
            assert attrs["IO_TYPE"] == "LVCMOS33" and attrs["PULLMODE"] == "NONE"
            if output:
                assert attrs["DRIVE"] == "4"
    print("12 routed I/O pads match the package database and counter wiring")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("routed", type=Path, help="nextpnr --write routed.json")
    parser.add_argument("database", type=Path, help="Trellis ECP5/LFE5U-85F/iodb.json")
    args = parser.parse_args()
    check(args.routed, args.database)
