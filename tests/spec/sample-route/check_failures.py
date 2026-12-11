"""Exercise the public mode boundary and reject a broken deployed publication register."""
import argparse
import json
from pathlib import Path
import subprocess
import sys


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('cli','yosys','out'):
        p.add_argument(name,type=Path)
    a=p.parse_args()
    root=Path(__file__).resolve().parents[3]
    listing=root/'tests/spec/acceptance/listings/position.dis'
    project=(root/'docs/sample-deployment/position.toml').read_text()
    out=a.out.resolve()
    out.mkdir(parents=True)
    def deploy(name, settings, message, *flags):
        cfg=out/(name+'.toml')
        cfg.write_text(settings)
        res=subprocess.run([a.cli.resolve(),'deploy',listing,'-c',cfg,'-o',out/name,*flags],capture_output=True,text=True)
        if message:
            assert res.returncode and message in res.stderr,(name,res.stderr)
        else:
            res.check_returncode()
    deploy('time',project.replace('sample-equivalent','timing-equivalent'),'independent timing proof')
    deploy('cycle',project.replace('sample-equivalent','cycle-equivalent'),'independent timing proof')
    deploy('missing_pad',project.replace('{name="PAD1",gpio=1},',''),'absent from the project')
    deploy('wrong_frequency',project.replace('25000000','24000000'),'oscillator','--board','ulx3s-85')
    deploy('clean',project,None)
    subprocess.run([a.cli.resolve(),'spec',listing,'-o',out/'spec'],check=True,stdout=subprocess.DEVNULL)
    def position_candidate(directory):
        r=json.loads((directory/'report.json').read_bytes())
        return [p for p in r['semiconductor_selection']['functional_substitutions']
                if p.get('function')=='up_down_counter' and p.get('part')=='SN74HC193N']
    candidates=position_candidate(out/'spec')
    assert len(candidates)==1 and candidates[0]['packages']==3 and candidates[0]['classification']=='PARTIAL_IMPLEMENTATION'
    sys.path.insert(0,str(root/'tests/spec/selection'))
    from quantum import assemble
    altered=out/'different_step'
    altered.mkdir()
    program=(root/'tests/spec/acceptance/position.S').read_text()
    assert program.count('addi x8,x8,-1')==1
    assemble(altered,program.replace('addi x8,x8,-1','addi x8,x8,2'))
    subprocess.run([a.cli.resolve(),'spec',altered/'program.dis','-o',altered/'spec'],check=True,stdout=subprocess.DEVNULL)
    assert not position_candidate(altered/'spec')
    peak_source = (root / 'tests/spec/acceptance/pulse_peak.S').read_text()
    def peak_bounds(name, source):
        folder = out / name
        folder.mkdir()
        assemble(folder, source)
        subprocess.run([a.cli.resolve(), 'spec', folder / 'program.dis', '-o', folder / 'spec'],
                       check=True, stdout=subprocess.DEVNULL)
        report = json.loads((folder / 'spec/report.json').read_bytes())
        bounds = report['functions']['evidence']['word_transfer'].get('initialized_state_bounds', [])
        return {b['word']: b['maximum'] for b in bounds}
    original = peak_bounds('bounded_peak', peak_source)
    assert original[8] == original[9] == 255
    assert peak_source.count('li x9,0') == 1 and peak_source.count('addi x8,x8,1') == 1
    bad_seed = peak_bounds('peak_initial_256', peak_source.replace('li x9,0','li x9,256'))
    assert bad_seed.get(9, 2**32 - 1) >= 256
    # A two-count step from zero can skip 255. Both the duration and the
    # downstream peak can reach 256 through an allowed finite input trace.
    escape = peak_bounds('skipped_saturation', peak_source.replace('addi x8,x8,1','addi x8,x8,2'))
    assert all(escape.get(word, 2**32 - 1) >= 256 for word in (8, 9))
    core=(out/'clean/core.sv').read_text()
    needle='pad_oe <= state['
    assert core.count(needle)==1
    damaged=out/'damaged.sv'
    damaged.write_text(core.replace(needle,'pad_oe <= ~state['))
    checker=root/'tests/spec/circuits/prove_architecture.py'
    res=subprocess.run([sys.executable,checker,a.yosys.resolve(),out/'spec','--functional','--sample-rtl',damaged],capture_output=True,text=True)
    log=(out/'spec/architecture-pads.log').read_text()
    assert res.returncode and ('model found: FAIL' in log or 'proof did fail' in log)
    print(json.dumps(dict(rejected=['strict time','strict cycle','missing input','wrong oscillator','inverted published OE','non-unit counter step','out-of-range initial peak','skipped saturation and downstream bound'])))


if __name__=='__main__':
    main()
