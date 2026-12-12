"""Mutate published wiring and independent electrical rules before a breadboard build."""
import copy
import json
from pathlib import Path
import subprocess,sys,tempfile
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'examples/performance'))
from wiring import package_table,configuration
catalog={p['part']:p for p in json.loads((ROOT/'technology/deployment/devices.json').read_bytes())}

def main():
    reports = ROOT / "docs/performance/reports"
    hardware = ROOT / "docs/performance/hardware"
    tables = [(d / "report/report.json", d / "wiring.md") for d in
              (ROOT / "examples/counter_capture_8bit", ROOT / "examples/serial_pdm_8bit")]
    tables.extend((reports / name / "report.json", hardware / name / "wiring.md")
                  for name in ("pulse_density_8bit", "saturating_integrator_8bit",
                               "serial_mailbox_8bit", "usb_integrator"))
    for source, table in tables:
        subprocess.run([sys.executable, ROOT / "examples/performance/wiring.py",
                        source, table, "--check"], check=True)
    p=ROOT/'examples/serial_pdm_8bit'
    report=p/'report/report.json'
    cfg=configuration(json.loads(report.read_bytes()))
    parts=cfg['assignments'];flag=next(i for i,v in enumerate(parts) if v['device']=='SN74HC175N')
    for pin,wire in [('10','GND'),('10','3V3'),('5','NC'),('8','3V3')]:
        bad=copy.deepcopy(cfg);bad['assignments'][flag]['pins'][pin]=wire
        try:package_table(bad,catalog)
        except ValueError:pass
        else:raise AssertionError((pin,wire))
    with tempfile.TemporaryDirectory() as tmp:
        original=(p/'wiring.md').read_text()
        for before,after in [('| 7 | NC | 10 | NC |','| 7 | NC | 10 | GND |'),
                             ('| 2 | GPIO16 |','| 2 | GPIO15 |'),('| 2 | GPIO16 |','| 3 | GPIO16 |')]:
            assert before in original
            path=Path(tmp)/'bad.md';path.write_text(original.replace(before,after,1))
            cmd=[sys.executable,ROOT/'examples/performance/wiring.py',report,path,'--check']
            assert subprocess.run(cmd,capture_output=True).returncode
    print('4 electrical and 3 documentation mutations detected')

if __name__=='__main__':main()
