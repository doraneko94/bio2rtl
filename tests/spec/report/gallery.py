"""Render the representative reading paths, including the incomplete and multicore cases."""
import argparse
from io import BytesIO
import json
from pathlib import Path
from PIL import Image,ImageDraw
from playwright.sync_api import sync_playwright, expect
from check_browser import links


def main():
    ap=argparse.ArgumentParser()
    ap.add_argument('run',type=Path,help="Directory containing fixed/ and multi/")
    ap.add_argument('dest',type=Path)
    a=ap.parse_args()
    cases=[
        ('Counter and capture','examples/counter_capture_8bit/report'),
        ('Serial-input PDM','examples/serial_pdm_8bit/report'),
        ('Divide by four',a.run/'fixed/divider4'),('I²C target',a.run/'fixed/i2c'),
        ('Periodic output and counters',a.run/'fixed/parallel'),
        ('Programmable duty cycle',a.run/'fixed/pwm'),('Pulse width',a.run/'fixed/meter'),
        ('Saturating accumulator','docs/performance/reports/saturating_integrator_8bit'),
        ('Buffered serial transfer','docs/performance/reports/serial_mailbox_8bit'),
        ('Multiple candidate devices','docs/chip-selection/functional-mapping/credits'),
        ('Incomplete recognition',a.run/'fixed/independent/11'),
        ('Large nonlinear filter',a.run/'fixed/filter'),('Multiple BIO cores',a.run/'multi/independent-2'),
        ('Timed pin transactions',a.run/'open_reply')]
    results={}
    with sync_playwright() as p:
        browser=p.chromium.launch()
        page=browser.new_page(viewport={'width':1366,'height':768})
        errors=[]
        page.on('pageerror',lambda e:errors.append(str(e)))
        for i,(name,folder) in enumerate(cases):
            folder=Path(folder)
            page.goto((folder/'report.html').resolve().as_uri())
            links(page,folder)
            assert page.locator('nav a').count()==8
            assert page.locator('#architecture .viewport svg').count()==1
            results[name]=dict(blocks=page.locator('.viewport [data-node]').count(),
                               features=page.locator('tr[data-select]').count(),
                               whole_or_partial_selectors=page.locator('.solution').count())
            page.locator('nav a[href="#architecture"]').click()
            expect(page.locator('nav a[aria-current]')).to_have_text('Functional architecture')
            im=Image.open(BytesIO(page.screenshot()))
            im.thumbnail((650,370))
            if i%4==0:
                sheet=Image.new('RGB',(1300,2*398),'white')
            x,y=650*(i%2),398*((i%4)//2)
            sheet.paste(im,(x,y+24))
            ImageDraw.Draw(sheet).text((x+8,y+5),name.encode('ascii','replace').decode(),fill='black')
            if i%4==3 or i==len(cases)-1:
                sheet.save(a.dest/f'gallery-{i//4+1}.webp',quality=86)
            page.set_viewport_size({'width':390,'height':844})
            assert page.evaluate('document.documentElement.scrollWidth<=innerWidth'), name
            page.set_viewport_size({'width':1366,'height':768})
        assert not errors,errors
        browser.close()
    (a.dest/'gallery.json').write_text(json.dumps(results,indent=2)+'\n')


if __name__=='__main__':
    main()
