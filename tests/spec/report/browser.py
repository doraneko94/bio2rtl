"""Render local files in Chromium. No browser is needed by the report generator."""
from pathlib import Path
import argparse, json
from playwright.sync_api import sync_playwright
from PIL import Image
from io import BytesIO

def snapshot(page, path):
    image = Image.open(BytesIO(page.screenshot(timeout=30000)))
    image.save(path, "WEBP", quality=84, method=2)

def capture(page, folder, demo, dest, revised, width):
    name = f"{demo}-{width}"
    page.goto((folder / "report.html").resolve().as_uri())
    snapshot(page, dest / f"{name}-opening.webp")
    ids = ["summary","architecture","discrete","wiring","mcu","rate","verification"]
    old = ["h1","Functional architecture","Specialist IC candidates","Physical wiring diagram",
           "MCU specification comparison","Operating frequency bands","Timing and verification"]
    for key, title in zip(ids, old):
        if revised:
            loc = page.locator({"wiring":".wiring","rate":"#rate-input"}.get(key,"#"+key)).first
        elif title=="h1":
            loc=page.locator("h1").first
        else:
            loc=page.get_by_text(title,exact=True).first
        if not loc.count(): continue
        loc.evaluate("""e=>{for(let p=e;p;p=p.parentElement)if(p.tagName==='DETAILS')p.open=true;e.scrollIntoView({block:'start'})}""")
        if revised and key=="rate": page.locator("#rate-input").fill("50000")
        snapshot(page,dest/f"{name}-{key}.webp")
    page.goto((folder/"architecture.svg").resolve().as_uri())
    snapshot(page,dest/f"{name}-svg.webp")

if __name__=="__main__":
    ap=argparse.ArgumentParser()
    ap.add_argument("stage",choices=["before","after"])
    ap.add_argument("--root",type=Path,default=Path("examples"))
    ap.add_argument("--out",type=Path,default=Path("docs/report-design/views"))
    args=ap.parse_args()
    dest=args.out/args.stage
    dest.mkdir(exist_ok=True,parents=True)
    with sync_playwright() as p:
        browser=p.chromium.launch()
        for w,h in [(1920,1080),(1366,768),(1280,720),(390,844)]:
            page=browser.new_page(viewport=dict(width=w,height=h))
            errors=[]
            page.on("pageerror",lambda e:errors.append(str(e)))
            for label,name in [("counter","counter_capture_8bit"),("pdm","serial_pdm_8bit")]:
                capture(page,args.root/name/"report",label,dest,args.stage=="after",w)
            assert not errors, errors
            page.close()
        browser.close()
