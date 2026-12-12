"""Compare public pads and enables with the frozen oracle in the stock bio-sim APB harness."""
import argparse
import json
from pathlib import Path
import re
import subprocess

from reference import WIDTH, outputs, stimulus


def observe(folder, name, binary):
    return compare_pads(folder, binary, stimulus(), list(outputs(name)), WIDTH[name])


def compare_pads(folder, binary, pads, expected, width, q=None):
    # Leave enough free-running core clocks for one transfer including the long mixer.
    if q is None:
        q = 16384 if (folder / "code.bin").stat().st_size > 2048 else 512
    events = []
    for i, byte in enumerate(pads):
        for bit in range(8):
            if i == 0 or ((byte ^ pads[i - 1]) >> bit) & 1:
                events.append(dict(cycle=q // 2 + i*q, pin=bit, value=(byte >> bit) & 1))
    commands = [dict(cmd="load", core=0, bin=str(folder / "code.bin")),
                dict(cmd="clock", core=0, style="fixed", div_int=q, div_frac=0),
                dict(cmd="poke", name="sfr_config", value=0),
                dict(cmd="monitor", signal="gpio_out"), dict(cmd="monitor", signal="gpio_dir"),
                dict(cmd="inject", events=events), dict(cmd="start", cores=[0]),
                dict(cmd="run", stop_on_trap=False, cycles=(len(pads)+2)*q)]
    job = folder / 'apb.json'
    job.write_text(json.dumps(dict(commands=commands)))
    run = subprocess.run([binary, job], cwd=folder, capture_output=True, text=True, timeout=240)
    if run.returncode or '[selftest]' not in run.stdout or 'core0 trap' in run.stdout:
        raise ValueError(run.stderr[-200:] + run.stdout[-200:])
    trace = re.findall(r'\[mon\] cyc=(\d+) .*? (gpio_out|gpio_dir): 0x\w+ -> 0x(\w+)',run.stdout)
    values = dict(gpio_out=0, gpio_dir=0)
    mask = ((1 << width) - 1) << 16
    cursor = 0
    for i, want in enumerate(expected):
        deadline = (i+1)*q + q//2
        while cursor < len(trace) and int(trace[cursor][0]) < deadline:
            _, signal, value = trace[cursor]
            values[signal] = int(value, 16)
            cursor += 1
        if (values['gpio_out'] & mask, values['gpio_dir']) != (want << 16, mask):
            return dict(status='FAIL', index=i, expected=want, actual=(values['gpio_out'] & mask)>>16,
                        direction=values['gpio_dir'], q=q)
    return dict(status='PASS', samples=len(expected), q=q)


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('images',type=Path)
    p.add_argument('sim',type=Path)
    p.add_argument('--reserve',action='store_true')
    a=p.parse_args()
    for name in WIDTH:
        if name.endswith('_reserve') != a.reserve:
            continue
        folder=(a.images/name).resolve()
        result=observe(folder,name,a.sim.resolve())
        (folder/'apb-result.json').write_text(json.dumps(result)+'\n')
        print(name, result, flush=True)
