"""Inventory every main.c in the stock compiler's sample directory without modifying its source."""
import argparse
import hashlib
import json
import re
from pathlib import Path
import subprocess
import sys
from cohort import BIO_SIM_REVISION
from evaluate import ROOT, listing_image


def check_stock_inverter(cli_report, image, simulator, out):
    report = json.loads(cli_report.read_bytes())
    [feature] = report['functions']['features'].values()
    assert (feature['input'], feature['outputs'], feature['evidence']['truth_table']) == (0, {'1':0}, [1,0])
    whole = [report['allocation']['configurations'][s['configuration_index']]['devices']
             for s in report['semiconductor_selection']['specialist_ics']
             if s['coverage'] == 'CONDITIONAL_WHOLE']
    assert whole == [{'SN74HC04N':1}]
    levels = [0,0,1,1,0,1,0,0] * 8 + [1]
    fixture = out/'vectors.json'
    fixture.write_text(json.dumps(dict(input=levels, expected_data=[0 if x else 2 for x in levels], oe=2)))
    subprocess.run([sys.executable, ROOT/'examples/simulate_demo.py', image, fixture, simulator,
                    out/'apb', '--divider','500','--quantum-hz','50000'], check=True,timeout=180)
    return len(levels)


def check_stock_pulse_train(report_path, image, simulator, out):
    report = json.loads(report_path.read_bytes())
    [feature] = report['functions']['features'].values()
    assert feature['outputs'] == {'21': 0} and feature['kind'] == 'periodic'
    ev = feature['evidence']
    assert (ev['period_retirements'], ev['high_retirements'], ev['low_retirements']) == (72, 32, 40)
    # Pinned official CPU, immediate publication. Compare every observed edge,
    # using simulator time in ps. The trap poll advances fclk outside its cyc counter.
    cfg = out/'pulse.json'
    cfg.write_text(json.dumps(dict(fclk_mhz=25, commands=[
        dict(cmd='load', core=0, bin=str(image)), dict(cmd='clock', core=0, style='fixed', div_int=500),
        dict(cmd='poke', name='sfr_config', value=0),
        dict(cmd='monitor', signal='gpio_out'), dict(cmd='monitor', signal='gpio_dir'),
        dict(cmd='start', cores=[0]), dict(cmd='run', cycles=5000)])))
    trace = subprocess.run([simulator, cfg], cwd=out, check=True, capture_output=True, text=True, timeout=120).stdout
    (out/'official-pulse.log').write_text(trace)
    assert '-> PASS' in trace and 'core0 trap' not in trace and '[done]' in trace
    changes = []
    for line in trace.splitlines():
        if line.startswith('[mon] cyc='):
            m = re.fullmatch(r'\[mon\] cyc=\d+ \((\d+) ps\)  (gpio_out|gpio_dir): 0x([0-9a-fA-F]{8}) -> 0x([0-9a-fA-F]{8})', line)
            assert m, line
            changes.append((int(m[1]), m[2], int(m[3], 16), int(m[4], 16)))
    drive = 1 << 21
    assert len(changes) == 34 and changes[0][1:] == ('gpio_dir', 0, drive), changes
    edges = changes[1:]
    for i, (time, port, old, new) in enumerate(edges):
        assert (port, old, new) == ('gpio_out', drive if i % 2 else 0, 0 if i % 2 else drive)
        if i:
            assert time - edges[i-1][0] == 40_000 * (144 if i % 2 else 167)
    return dict(model='official BIO APB simulation', fclk_hz=25_000_000, divider=500,
                snapped_outputs=False, complete_periods=(len(edges)-1)//2, data_edges=len(edges),
                oe_edges=1, high_fclk_cycles=144, low_fclk_cycles=167)


def check_checkpoint_orbit(executable, image, measured):
    """Check every pad transition until the official bridge repeats a digital state."""
    seen, edges = {}, []
    with subprocess.Popen([executable, image, '0'], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          text=True) as bridge:
        try:
            for line in bridge.stdout:
                if not line.startswith('STATE '):
                    continue
                _, key, oe, data, read_pc = line.split()
                assert int(read_pc) == -1
                t = len(seen)
                pads = (int(oe), int(data))
                if not edges or edges[-1][1] != pads:
                    edges.append((t, pads))
                if key in seen:
                    first = seen[key]
                    break
                assert t < 16000, 'no digital recurrence within the half-clock budget'
                seen[key] = t
                bridge.stdin.write(f'{key} 0\n')
                bridge.stdin.flush()
            else:
                raise ValueError('official bridge ended before loop closure')
        finally:
            bridge.stdin.close()
        assert bridge.wait(timeout=10) == 0
    mask = 1 << 21
    assert [pins for _, pins in edges[:2]] == [(0, 0), (mask, 0)]
    high, low = measured['high_fclk_cycles'], measured['low_fclk_cycles']
    for i, (when, pads) in enumerate(edges[2:]):
        assert pads == (mask, 0 if i % 2 else mask)
        if i:
            assert when - edges[i+1][0] == 2 * (high if i % 2 else low)
    assert t - first >= 2 * (high + low) and (t - first) % (2 * (high + low)) == 0
    return dict(model='projected official digital checkpoint after APB start, core 0 only, fixed external inputs, no host traffic',
                bridge_sha256=hashlib.sha256(executable.read_bytes()).hexdigest(),
                first_half_clock=first, repeated_at_half_clock=t, physical='NOT_TESTED')


def inspect(cli, listing, dest, row):
    result = subprocess.run([cli, 'spec', listing, '-o', dest/'spec'], capture_output=True,
                            text=True, timeout=180)
    if result.returncode:
        row.update(report='ERROR', reason=result.stderr.strip())
        return
    report = json.loads((dest/'spec/report.json').read_bytes())
    functions = report['functions']
    row.update(report='PASS', features=[f['kind'] for f in functions['features'].values()],
               residual_items=len(functions['residual']),
               whole=sum(c['coverage']=='CONDITIONAL_WHOLE'
                         for c in report['semiconductor_selection']['specialist_ics']))
    deploy = subprocess.run([cli, 'deploy', listing, '-o', dest/'core'], capture_output=True,
                            text=True, timeout=180)
    row['sample_core'] = 'GENERATED' if not deploy.returncode else 'REJECTED'
    if deploy.returncode:
        row['reason'] = deploy.stderr.splitlines()[0].split(' For a supported')[0]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('bio_sim', 'cli', 'out'):
        parser.add_argument(name, type=Path)
    parser.add_argument('--state-bridge', type=Path, help='official Verilated RTL checkpoint bridge')
    args = parser.parse_args()
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    subprocess.run(['git', '-C', args.bio_sim, 'archive', '-o', out/'source.tar', BIO_SIM_REVISION, 'sw'], check=True)
    subprocess.run(['tar', '-xf', 'source.tar'], cwd=out, check=True)
    results = {}
    for c in sorted((out/'sw').glob('*/main.c')):
        name = c.parent.name
        row = results[name] = {}
        compiled = subprocess.run([sys.executable, '-m', 'ziglang', 'build', f'-Dmodule={name}'],
                                  cwd=out/'sw', capture_output=True, text=True, timeout=180)
        (out/f'{name}.log').write_text(compiled.stdout + compiled.stderr)
        if compiled.returncode:
            row['build'] = 'ERROR'
            continue
        image = (c.parent/f'{name}.bin').read_bytes()
        row.update(build='PASS', bytes=len(image), sha256=hashlib.sha256(image).hexdigest())
        listing = c.parent/f'{name}.dis'
        row['listing_matches_binary'] = listing_image(listing)==image
        # Numeric objdump of the linked bytes, including relocations.
        elf = c.parent/'linked.o'
        subprocess.run(['riscv64-linux-gnu-objcopy','-I','binary','-O','elf32-littleriscv',
                        '-B','riscv','--rename-section','.data=.text,alloc,load,readonly,code,contents',
                        c.parent/f'{name}.bin',elf],check=True)
        canonical = c.parent/'numeric.dis'
        with canonical.open('w') as output:
            subprocess.run(['riscv64-linux-gnu-objdump','-dz','-M','numeric,no-aliases',elf],
                           check=True,stdout=output)
        for label, listing in [('official',c.parent/f'{name}.dis'), ('numeric',canonical)]:
            row[label] = {}
            inspect(args.cli.resolve(), listing, out/name/label, row[label])
        if name == 'blink':
            row['observed_waveform'] = check_stock_pulse_train(out/name/'official/spec/report.json',
                c.parent/f'{name}.bin', (args.bio_sim/'build/bio_sim').resolve(), out/name)
            if args.state_bridge:
                row['digital_orbit'] = check_checkpoint_orbit(args.state_bridge.resolve(),
                    c.parent/f'{name}.bin', row['observed_waveform'])
        if name == 'test-ws2812':
            r = json.loads((out/name/'official/spec/report.json').read_bytes())
            assert r['machine_sha256'] == row['sha256']
            row['linked_image'] = r['linked_image']
            assert row['official']['residual_items'] and not row['official']['whole']
            assert r['source_assessment']['all_outputs_recognized'] is False
        if name == 'invert':
            row['settled_data_oe'] = check_stock_inverter(out/name/'official/spec/report.json',
                c.parent/'invert.bin', (args.bio_sim/'build/bio_sim').resolve(), out/name)
    (out/'results.json').write_text(json.dumps(results, indent=2)+'\n')


if __name__ == '__main__':
    main()
