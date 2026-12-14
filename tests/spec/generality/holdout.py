"""Development regression of the first, previously frozen evaluation cohort."""
import argparse
import json
from pathlib import Path
from evaluate import HERE, compile_bio, analyze, differential

p=argparse.ArgumentParser()
p.add_argument("cli",type=Path)
p.add_argument("out",type=Path)
p.add_argument("--bio-sim",type=Path)
args=p.parse_args()
rows={}
def case(name,source,flags,intent,host):
    folder=args.out.resolve()/name
    folder.mkdir(parents=True,exist_ok=True)
    compile_bio(source,folder,flags)
    r,c,row=analyze(args.cli.resolve(),folder)
    row['intended_function']=intent
    row['original_evaluation_freeze']='2b3b06a'
    row['cohort_role']='development regression'
    if c and host:
        row['native_sample_checks']=differential(source,folder,flags,c)
    rows[name]=row
    (folder.parent/'holdout.json').write_text(json.dumps(rows,indent=2)+'\n')
    print(name,row,flush=True)
for i,(name,intent) in enumerate([('fan','32-phase PWM with live five-bit duty input'),('alarm','saturating hysteresis alarm'),('index','seventh falling-edge pulse')],1):
    case(name,HERE/'holdout.c',[f'-DHOLDOUT={i}'],intent,True)
if args.bio_sim:
    import subprocess
    repo=args.bio_sim.resolve()
    expected='7e9c9615e1c900c7ddae1c4645a87078b217abc3'
    assert subprocess.check_output(['git','-C',repo,'rev-parse','HEAD'],text=True).strip()==expected
    subprocess.run(['git','-C',repo,'diff','--exit-code','HEAD','--',
                    'sw/invert/main.c','sw/blink/main.c','sw/include'],check=True)
    for name in ['invert','blink']:
        case(name,repo/'sw'/name/'main.c',['-I'+str(repo/'sw/include')],name+' (upstream C)',False)

expected = {"fan": "configured_pwm", "alarm": "hysteresis_counter",
            "index": "count_triggered_pulse", "invert": "logic_gate", "blink": "periodic"}
for name, row in rows.items():
    assert row["features"] == ([expected[name]] if name in expected else [])
assert {n for n, row in rows.items() if row["sampled_cpu"]} == {"fan", "alarm", "index"}
assert all(rows[n]["native_sample_checks"] == 9073 for n in ("fan", "alarm", "index"))
assert {"RP2040": 1} in rows["index"]["conditional"]
if "invert" in rows:
    assert {"SN74HC04N": 1} in rows["invert"]["conditional"]
if "blink" in rows:
    assert not rows["blink"]["residual"] and not rows["blink"]["conditional"]
    report = json.loads((args.out/"blink/analysis/report.json").read_bytes())
    ev = report["functions"]["features"]["F1"]["evidence"]
    assert (ev["period_retirements"], ev["high_retirements"], ev["low_retirements"]) == (72, 32, 40)
