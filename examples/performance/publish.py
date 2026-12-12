"""Collect deploy outputs and derive bench wiring directly from the selector's numbered nets."""
import argparse
import hashlib
import json
import re
import shutil
try:
    import tomllib
except ImportError:
    import tomli as tomllib
from pathlib import Path
from reports import SOURCES, ROOT
from reference import CASES

p = argparse.ArgumentParser()
p.add_argument('gallery', type=Path)
p.add_argument('verified', type=Path, help='one directory per demo, with program and alternative runs')
p.add_argument('header', type=Path, help='separate USB header program run')
p.add_argument('output', type=Path)
args = p.parse_args()
args.output.mkdir(parents=True, exist_ok=True)
read = lambda path: json.loads(path.read_bytes())
catalog = {d['part']: d for d in read(ROOT/'technology/deployment/devices.json')}
dabao = {1:29, 2:31, 3:32, 4:34, 5:35, 11:27, 12:26, 13:16, 14:15, 16:14, 17:12, 18:11, 19:10, 23:9, 24:7, 25:6, 26:5, 27:4, 28:2}
pairs = [('B11','C11'),('A10','A11'),('A9','B10'),('B9','C10'),('A7','A8'),('C8','B8'),('C6','C7'),('A6','B6'),('A4','A5'),('A2','B1')]
j1 = {pad:(6+2*i+(4 if i>=7 else 0)-neg) for i,pair in enumerate(pairs) for neg,pad in enumerate(pair)}
def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def wiring(name, run, target):
    report = read(args.gallery/name/'report.json')
    cfg = next(v for v in report['allocation']['configurations'] if 'transfer' in v)
    io = tomllib.loads((SOURCES[name].parent/'project.toml').read_text())['io']
    package = dict(re.findall(r'LOCATE COMP "pin(\d+)" SITE "(\w+)";',(run/'fpga/pins.lpf').read_text()))
    lines = ['# '+name, '', '## 端子と基板', '', 'Dabaoの数字は基板ヘッダー番号。ULX3Sは85K v3.xのJ1。GNDはDabao 33、J1-4。FPGA起動用resetはJ1-7/A11で、Highでアサート。機能入力RESET_nとは別。', '',
             '| 信号 | BIO GPIO | Dabao端子 | ULX3S J1 | ECP5端子 |','|---|---:|---:|---:|---|']
    for s in io:
        gpio = s['gpio']
        site = package[str(gpio)]
        lines.append(f"| {s['name']} | {gpio} | {dabao.get(gpio,'未引出し')} | {j1[site]} | {site} |")
    lines += ['', '## 部品表と番号付き配線', '', '各見出しの部品を1個使用する。表全体で同名の信号を接続する。GPIO番号の機能名は上表に示す。NCは出力開放。3V3とGNDを各パッケージの近くで100 nFによりデカップリングする。', '']
    for i, part in enumerate(cfg['assignments'],1):
        standard = part['device']
        alt = catalog[standard].get('assembly_equivalent',catalog[standard])
        lines += [f"### U{i} {alt['part']}", '', f"標準選定 {standard}。{part['function']}。[データシート]({alt['source']})", '',
                  '| DIP端子 | 信号 | DIP端子 | 信号 |','|---:|---|---:|---|']
        pins = part['pins']
        half=len(pins)//2
        for pin in range(1,half+1):
            other = len(pins)+1-pin
            lines.append(f"| {pin} | {pins[str(pin)]} | {other} | {pins[str(other)]} |")
        lines.append('')
    lines += ['## 使用条件','',*cfg['conditions'],'','[共通配線・抵抗・操作手順](../../README.md)']
    (target/'wiring.md').write_text('\n'.join(lines)+'\n')

stats = {}
for name in SOURCES:
    reports = args.output/'reports'/name
    reports.mkdir(parents=True, exist_ok=True)
    for file in ('report.html','report.json','architecture.svg'):
        shutil.copyfile(args.gallery/name/file,reports/file)
    if name not in (*CASES,'usb_integrator'):
        continue
    for style in (('program',) if name=='usb_integrator' else ('program','alternative')):
        run = args.header if name=='usb_integrator' else args.verified/name/style
        dep = run/'deployment'
        rtl = dep/'core.sv'
        board = run/'fpga'
        assert digest(rtl)==digest(board/'core.sv')
        certificate = read(dep/'report.json')
        assert certificate['program_sha256']==digest(SOURCES[name].with_name(style+'.bin'))
        route = read(board/'route.json')
        fmax = next(iter(route['fmax'].values()))
        sec,rss=(run/'time.txt').read_text().split()
        key=name+'/'+style
        stats[key]=dict(image_sha256=certificate['program_sha256'],rtl_sha256=digest(rtl),
            bitstream_sha256=digest(board/'compressed.bit'),tr1um_sha256=certificate['physical_sha256'],
            fpga={k:route['utilization'][k]['used'] for k in ['TRELLIS_COMB','TRELLIS_FF','DP16KD','MULT18X18D']},
            fmax_mhz=fmax, board_steps=read(board/'measurements.json'),cells=certificate['cells'],
            area_um2=certificate['area_um2'], certified_run_seconds=float(sec),peak_rss_kib=int(rss),
            timing=certificate['io_schedule'], levels=certificate['levels'], finite=read(run/'comparison.json'))
        if style=='program':
            out=args.output/'hardware'/name
            out.mkdir(parents=True, exist_ok=True)
            for f in (rtl,board/'compressed.bit',board/'pins.lpf',board/'top.sv',dep/'report.json',
                      dep/'tr1um/SELECTED_PHYSICAL_MAP_PROOF.json',next((dep/'tr1um').glob('*.structural.v'))):
                shutil.copyfile(f,out/f.name)
            wiring(name,run,out)
(args.output/'performance.json').write_text(json.dumps(stats,indent=2)+'\n')
