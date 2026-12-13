"""Exercise the five display corrections in locally generated reports."""
import argparse
import json
import re
from pathlib import Path
from playwright.sync_api import sync_playwright
from browser import snapshot
from check_browser import links


def view(page, selector, path):
    el = page.locator(selector).first
    el.evaluate("""e=>{for(let p=e;p;p=p.parentElement)if(p.tagName==='DETAILS')p.open=true;
                   e.scrollIntoView({block:'start'})}""")
    snapshot(page, path)


def pin_rows(page, r, checked):
    for i, m in enumerate(r["semiconductor_selection"]["microcontrollers"]):
        for j, attempt in enumerate(m["attempts"]):
            index = attempt.get("configuration_index")
            if index is None:
                continue
            cfg = r["allocation"]["configurations"][index]
            expected = set()
            for binding in cfg["assignments"]:
                for pin in binding.get("pin_bindings", []):
                    expected.add((f"GPIO{pin['bio_gpio']}", pin["port"], "—", str(pin["physical_pin"])))
                package = binding.get("gpio_bio_to_package") or {}
                pico = binding.get("gpio_bio_to_pico") or {}
                for pin in package.keys() | pico.keys():
                    expected.add((f"GPIO{pin}", f"GPIO{package[pin]}" if pin in package else "Unknown",
                                  f"GP{pico[pin]}" if pin in pico else "—", "Unknown"))
            if expected:
                root = page.locator(f"#mcu-{i} details").nth(j)
                actual = root.locator(".pin-map tbody tr").evaluate_all(
                    "rows=>rows.map(row=>Array.from(row.cells,c=>c.textContent))")
                assert len(actual) == len(expected) and set(map(tuple, actual)) == expected, (m["part"], expected, actual)
                checked[m["part"]] = len(actual)


def run(page, folder, demo, stage, out):
    r = json.loads((folder / "report.json").read_bytes())
    page.goto((folder / "report.html").resolve().as_uri())
    width = page.viewport_size["width"]
    name = f"{demo}-{width}"
    view(page, "#mcu", out / f"{name}-mcu.webp")
    clocks = page.locator(".mcu-row td:nth-child(2)").evaluate_all("""cells=>cells.map(c=>{
        const range=document.createRange();range.selectNodeContents(c);
        return [c.textContent,new Set([...range.getClientRects()].map(r=>Math.round(r.top))).size]})""")
    feature = page.locator("tr[data-select]").first
    inputs = feature.locator("td").nth(3).text_content()
    if width == 1366:
        view(page, "#architecture table", out / f"{name}-functions.webp")
        view(page, "#implementation", out / f"{name}-commands.webp")
        view(page, "#verification", out / f"{name}-verification.webp")
        rp = next(i for i, m in enumerate(r["semiconductor_selection"]["microcontrollers"]) if m["part"] == "RP2040")
        sel = f"#mcu-{rp} details[open]"
        view(page, sel + (" .pin-map" if stage == "after" else " table"), out / f"{name}-pins.webp")
    heading = page.get_by_role("heading", name="Unresolved behavior", exact=True)
    if stage == "before":
        assert not heading.count() and not page.locator(".pin-map").count()
        for i, m in enumerate(r["semiconductor_selection"]["microcontrollers"]):
            if m["part"] in ("RP2040", "RP2350A"):
                assert page.locator(f"#mcu-{i} .pin").count() == 0
        assert "--timing-evidence" not in page.locator("#implementation pre").first.text_content()
        if demo == "pdm":
            assert inputs.count("GPIO12") > 1
        return {"clocks": clocks}
    assert heading.count() == 1
    assert page.locator("#unresolved-behavior").inner_text().startswith("Unresolved behavior")
    assert all(lines == 1 and "MHz" in value for value, lines in clocks if value != "Unknown"), clocks
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    for el in page.locator(".mcu-row .product code, h1 .file-token").all():
        assert el.evaluate("""e=>{const r=document.createRange();r.selectNodeContents(e);
                              return new Set([...r.getClientRects()].map(b=>b.top)).size === 1}""")
    if width == 390:
        viewport = page.locator("#mcu .scroll").first
        assert viewport.evaluate("e=>e.scrollWidth > e.clientWidth")
        assert viewport.evaluate("e=>{e.scrollLeft=e.scrollWidth;return e.scrollLeft>0}")
    expected_pins = ({"GPIO1", "GPIO2", "GPIO3", "GPIO11", "GPIO12"} if demo == "pdm" else {"GPIO1", "GPIO3"})
    pins = re.findall(r"GPIO\d+", inputs)
    assert len(pins) == len(expected_pins) and set(pins) == expected_pins, inputs
    if demo == "counter":
        second = page.locator("tr[data-select]").nth(1).locator("td").nth(3).text_content()
        assert set(re.findall(r"GPIO\d+", second)) == {"GPIO2", "GPIO3"} and "F1" in second
    else:
        assert "serial data" in inputs
        conditions = feature.locator("td").nth(4).text_content()
        assert all(p in conditions for p in ["GPIO2 rising", "GPIO3 rising", "GPIO12 rising", "GPIO11 active low"])
    checked = {}
    if width == 1366:
        pin_rows(page, r, checked)
        assert checked["RP2040"] == checked["RP2350A"] == (11 if demo == "counter" else 6)
    return {"clocks": clocks, "pin_rows_per_device": checked}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("stage", choices=["before", "after"])
    ap.add_argument("--root", type=Path, default=Path("examples"))
    ap.add_argument("--out", type=Path, default=Path("docs/report-design/corrections"))
    args = ap.parse_args()
    out = args.out / args.stage
    out.mkdir(parents=True, exist_ok=True)
    result = {}
    with sync_playwright() as p:
        browser = p.chromium.launch()
        for w, h in [(390,844),(1280,720),(1366,768),(1920,1080)]:
            page = browser.new_page(viewport={"width":w,"height":h})
            errors = []
            page.on("pageerror", lambda e: errors.append(str(e)))
            for demo, folder in [("counter","counter_capture_8bit"),("pdm","serial_pdm_8bit")]:
                result[f"{demo}-{w}"] = run(page, args.root / folder / "report", demo, args.stage, out)
            assert not errors, errors
            page.close()
        if args.stage == "after":
            page = browser.new_page(viewport={"width":1280,"height":720})
            errors = []
            page.on("pageerror", lambda e: errors.append(str(e)))
            counts = {"with_residual":0, "without_residual":0}
            for path in json.loads(Path("docs/report-design/publication.json").read_bytes()):
                source = Path(path)
                page.goto(source.resolve().as_uri())
                links(page, source.parent)
                actual = page.locator("#verification #unresolved-behavior")
                assert actual.text_content() == "Unresolved behavior", source
                residual = json.loads(source.with_suffix(".json").read_bytes())["functions"]["residual"]
                if residual:
                    assert actual.locator("xpath=following-sibling::*[1]/li").all_text_contents() == residual
                    counts["with_residual"] += 1
                else:
                    text = actual.locator("xpath=following-sibling::*[1]").text_content()
                    assert text.startswith(("No individual residual","No unresolved behavior")), source
                    counts["without_residual"] += 1
                assert page.locator("nav [aria-current]").count() == 1
                assert page.evaluate("document.documentElement.scrollWidth <= innerWidth"), source
            assert all(counts.values()) and sum(counts.values()) == 50 and not errors
            result["published"] = counts
        browser.close()
    if args.stage == "before":
        assert any(lines > 1 for case in result.values() for _,lines in case["clocks"])
    (out / "checks.json").write_text(json.dumps(result, indent=2) + "\n")


if __name__ == "__main__":
    main()
