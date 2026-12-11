"""Replay the previously frozen oracle and official post-link check for the extra cohort."""
import argparse
import importlib.util
import json
import os
from shutil import which
import sys
from pathlib import Path

import reference

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / 'acceptance'))
from build import build_images
from observe import compare_pads
from targets import compare_samples, run


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('bio_sim', 'simulator', 'cli', 'out'):
        p.add_argument(name, type=Path)
    p.add_argument('--targets', action='store_true', help='Build the ULX3S bitstream and map and prove TR-1um')
    p.add_argument('--suite', type=Path, default=HERE, help='Frozen assembly, independent reference.py and manifest')
    a = p.parse_args()
    suite = a.suite.resolve()
    oracle = reference
    if suite != HERE:
        spec = importlib.util.spec_from_file_location('frozen_oracle', suite/'reference.py')
        oracle = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(oracle)
    WIDTH, stimulus, outputs = oracle.WIDTH, oracle.stimulus, oracle.outputs
    out = a.out.resolve()
    build_images(suite, a.bio_sim, out, WIDTH, stimulus(), outputs)
    rebuilt = json.loads((out / 'manifest.json').read_bytes())
    frozen = json.loads((suite / 'manifest.json').read_bytes())
    if rebuilt['cases'] != frozen['cases']:
        raise ValueError('Rebuilt BIO or expected pad sequence differs from the frozen manifest')
    failures = []
    for name, width in WIDTH.items():
        folder = out / name
        settings = ['schema="bio2rtl-project-v1.1"', f'name="{name}"', 'program="program.dis"',
                    'io=[' + ','.join(f'{{name="PAD{i}",gpio={i}}}' for i in [*range(8),*range(16,16+width)]) + ']',
                    '[clock]', 'mode="sample-equivalent"', 'source="time_ref"', '[timing]',
                    'quantum_sampled=true', 'bio_clock_hz=25000000', 'quantum_divider_raw=33554432',
                    'gpio_sync_bypass_mask=0', 'tolerance_ps=0']
        (folder/'project.toml').write_text('\n'.join(settings)+'\n')
        vals = list(outputs(name))
        result = {'official_pads':compare_pads(folder, a.simulator.resolve(), stimulus(), vals, width)}
        result['spec'] = run(folder,'selection',[a.cli.resolve(),'spec','program.dis','-o','spec'])
        deployment = [a.cli.resolve(), 'deploy', 'program.dis', '-c', 'project.toml', '-o', 'deploy']
        if a.targets:
            deployment.extend(['--board','ulx3s-85'])
        result['deploy'] = run(folder, 'deployment', deployment)
        if result['deploy']['status'] == 'PASS':
            result['sampled_pads'] = compare_samples(folder,folder/'deploy/core.sv',width,stimulus(),vals)
            checker=HERE.parent/'circuits/prove_architecture.py'
            result['induction']=run(folder,'induction',[sys.executable,checker,os.environ.get('BIO2RTL_PROOF_YOSYS') or which('yosys') or 'yosys','spec','--functional','--sample-rtl',folder/'deploy/core.sv'],150)
        if a.targets:
            if result['deploy']['status'] == 'PASS':
                board = folder / 'deploy/ulx3s-85'
                result['ulx3s'] = run(board, 'tools', ['bash', 'build.sh'], 120)
                if result['ulx3s']['status'] == 'PASS':
                    result['ulx3s']['routed_mhz'] = json.loads((board/'route.json').read_bytes())['fmax']
            result['tr1um'] = run(folder, 'mapped', [a.cli.resolve(), 'build', 'program.dis',
                                  '-c', 'project.toml', '--build-dir', 'tr1um'], 60)
            if result['tr1um']['status'] == 'PASS':
                proof = json.loads((folder/'tr1um/sampled_proof.json').read_bytes())
                result['tr1um'].update({k:proof[k] for k in ('status','total_cells','area_um2','scope')})
        (folder/'results.json').write_text(json.dumps(result,indent=2)+'\n')
        print(name,result,flush=True)
        if any(x['status'] != 'PASS' for x in result.values()):
            failures.append(name)
    if failures:
        raise SystemExit(f"Unproved cases: {failures}")


if __name__ == '__main__':
    main()
