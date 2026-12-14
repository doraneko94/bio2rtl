"""Offline interactions, model ceilings, exact divider membership and SVG geometry."""
import argparse
import json
from pathlib import Path
from playwright.sync_api import sync_playwright
from geometry import audit
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from report_parity import check


def links(page, folder):
    for href in page.locator('a[href]').evaluate_all("es=>es.map(e=>e.getAttribute('href'))"):
        if href.startswith('#'):
            assert page.locator('[id="'+href[1:]+'"]').count(), href
        elif '://' not in href:
            assert (folder / href).exists(), (folder, href)


def check_rates(page, report):
    rates = {0, 10_000, 50_000, 80_000, 100_000, 100_003, 120_000, 150_000, 200_000, 500_000, 1_000_000, 1_000_000_000}
    select = report['allocation']['frequency_selection']
    for band in select['bands']:
        for bound in (band['sample_hz_min'], band['sample_hz_max']):
            if bound is not None:
                rates.update([max(1,bound-1), bound, bound+1])
    for device in report['semiconductor_selection']['microcontrollers']:
        for attempt in device['attempts']:
            floor = (attempt.get('service_screen') or {}).get('conservative_sample_hz')
            if floor:
                rates.update((floor - 1, floor, floor + 1))
    rows = page.locator('tr.mcu-row')
    input_box = page.locator('#rate-input')
    assert input_box.input_value() == ''
    assert all(not x for x in rows.locator('.rate-result').all_text_contents())
    for hz in sorted(rates):
        input_box.fill(str(hz))
        for row in rows.all():
            part = row.locator('.product').inner_text()
            m = next(m for m in report['semiconductor_selection']['microcontrollers'] if m['part']==part)
            attempts = [a for a in m['attempts'] if a.get('conditional') and a.get('sample_ceiling_hz')]
            limit = max((a['sample_ceiling_hz'] for a in attempts), default=0)
            result = row.locator('.rate-result').inner_text()
            if not hz:
                assert 'positive' in page.locator('#rate-note').inner_text() and not result
            elif m['status']=='INSUFFICIENT':
                assert 'Insufficient device resources' == result
            elif m['status']!='CONDITIONAL' or not limit:
                assert result == 'Timing undetermined'
            elif hz>limit:
                clock = row.get_attribute('data-service-clock')
                assert result == ('Insufficient throughput for evaluated clock' if clock and hz>int(clock) else 'Additional verification · above modeled throughput')
            else:
                exact = False
                for slot in select['settings']:
                    choice=report['allocation']['prototype_choices'][slot['choice']]
                    if part not in choice['devices'] or not any(a.get('configuration_index')==choice.get('configuration_index') and hz<=a['sample_ceiling_hz'] for a in attempts):
                        continue
                    lo,hi=slot['counts_or_fitted_ohms']
                    if hz > slot['integer_sample_hz_envelope'][1]:
                        continue
                    for d in range(slot['divider'][0],slot['divider'][1]+1):
                        count,rem=divmod(slot['numerator'],d*hz)
                        if not rem and lo<=count<=hi:
                            exact=True
                            break
                expected = 'Within throughput · exact timer setting' if exact else 'Within throughput · exact period unconfirmed'
                floor = int(row.get_attribute('data-conservative') or 0)
                if floor and floor < hz <= int(row.get_attribute('data-preferred-ceiling')):
                    expected += ' · verify register schedule'
                assert result == expected, (part,hz,result)
    page.select_option('#rate-unit','1000')
    input_box.fill('50')
    assert '50,000' in page.locator('#rate-note').inner_text()
    page.select_option('#rate-unit','1000000')
    input_box.fill('0.05')
    assert '50,000' in page.locator('#rate-note').inner_text()
    page.locator('#rate-only').check()
    assert 0 < page.locator('.mcu-row:visible').count() < rows.count()
    input_box.fill('-1')
    assert 'positive' in page.locator('#rate-note').inner_text()
    input_box.fill('')
    input_box.press('e')
    assert input_box.evaluate('e=>e.validity.badInput')
    assert 'positive' in page.locator('#rate-note').inner_text()
    page.locator('#rate-reset').click()
    assert input_box.input_value() == ''
    return sorted(rates)


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('stage',choices=['before','after'])
    ap.add_argument('root',type=Path)
    ap.add_argument('results',type=Path)
    args=ap.parse_args()
    records={}
    with sync_playwright() as p:
        browser=p.chromium.launch()
        page=browser.new_page(viewport={'width':1920,'height':1080})
        errors=[]
        page.on('pageerror',lambda e:errors.append(str(e)))
        for name, values, expected in [
                ('counter_capture_8bit',(160,3,8,18,3),{'RP2040':400641,'RP2350A':476190}),
                ('serial_pdm_8bit',(172,5,1,28,5),{'RP2040':294117,'RP2350A':353773,'AVR32DA28':5891,'STM32G031K8':37296})]:
            folder=args.root/name/'report'
            page.goto((folder/'architecture.svg').resolve().as_uri())
            metrics=audit(page)
            records[name]={'geometry':metrics}
            if args.stage=='before':continue
            for key in ('node_collisions','label_collisions','escaped_labels','wire_node','wire_label','shared_foreign_track'):
                assert metrics[key]==0, (name,key,metrics)
            assert all(23<=v<=30 for v in metrics['margins']), metrics['margins']
            page.goto((folder/'report.html').resolve().as_uri())
            links(page,folder)
            r=check(folder)
            for el in page.locator('details.solution[data-configuration]').all():
                idx=int(el.get_attribute('data-configuration'))
                c=r['allocation']['configurations'][idx]
                if not c.get('package_nets'):
                    continue
                chips=el.locator('.wiring svg g').evaluate_all('''gs=>gs.map(g=>{
                  const t=Array.from(g.querySelectorAll('text'), e=>e.textContent);
                  const part=t.shift(), pins={};
                  for(let i=0;i<t.length;i+=2)pins[t[i]]=t[i+1];
                  return [part,pins];
                })''')
                wires={f'{part}.{p}':net for part,pins in chips for p,net in pins.items()}
                ref={p:net for net,pins in c['package_nets'].items() for p in pins}
                assert {p:n for p,n in wires.items() if n!='NC'}==ref
                for chip in c['assignments']:
                    for p,n in (chip.get('pins') or {}).items():
                        if n=='NC' and chip.get('unit') in dict(chips):
                            assert wires[f"{chip['unit']}.{p}"]=='NC'
            spec=r['functions']['features']
            assert [(f['kind'],f['width']) for f in spec.values()]==([('counter',8),('data_hold',8)] if name=='counter_capture_8bit' else [('feedback_accumulator',8)])
            assert [int(v.split()[0]) for v in page.locator('.metrics dd').all_text_contents()] == list(values)
            for product,hz in expected.items():
                assert f'{hz:,} samples/s' in page.locator('tr.mcu-row').filter(has=page.get_by_text(product,exact=True)).inner_text()
            page.locator('tr[data-select] button').first.click()
            assert page.locator('.viewport g.active').count() and page.locator('.viewport path.active').count()
            page.locator('.viewport g.active').first.click()
            w=page.locator('.viewport svg').bounding_box()['width']
            page.locator('#larger').click()
            assert page.locator('.viewport svg').bounding_box()['width']>w
            viewport=page.locator('.viewport')
            viewport.evaluate('e=>e.scrollLeft=0')
            box=viewport.bounding_box()
            x,y=box['x']+box['width']/2,box['y']+box['height']/2
            page.mouse.move(x,y)
            page.mouse.down()
            page.mouse.move(x-65,y,steps=4)
            page.mouse.up()
            assert viewport.evaluate('e=>e.scrollLeft')>0
            page.locator('#smaller').click()
            page.locator('#fit').click()
            assert abs(page.locator('.viewport svg').bounding_box()['width']-w)<1
            records[name]['tested_hz']=check_rates(page,r)
            for width,height in [(1920,1080),(1366,768),(1280,720),(390,844)]:
                page.set_viewport_size(dict(width=width,height=height))
                assert page.evaluate('document.documentElement.scrollWidth <= innerWidth'), (name,width)
            page.emulate_media(media='print')
            assert page.locator('aside').is_hidden()
            page.emulate_media(media='screen')
            page.set_viewport_size(dict(width=1920,height=1080))
        assert not errors,errors
        browser.close()
    args.results.write_text(json.dumps(records,indent=2)+'\n')


if __name__=='__main__':
    main()
