"""Replay a full official APB boot and the corresponding emitted RTL."""
import argparse
import json
import os
from pathlib import Path
import subprocess

HERE = Path(__file__).resolve().parent


def check_trace(trace, rec, vec):
    assert all(pads == [0, 0] for _, pads in trace['pre_start_pins'])
    r, q = trace['last_divider_reset'], trace['period']
    ticks = [t for t in trace['ticks'] if t['aclk'] > r]
    early, first = ticks[:2]
    assert early['aclk'] == r+2 and early['stage'] == [0, 0] and not early['parked']
    assert first['aclk'] == r+q+3 and first['parked']
    assert first['stage'] == rec['seed'][16:18] and first['published'] == [0, 0]
    assert first['mask'] == rec['seed'][18]
    assert all(value == seed for _, value, seed in first['live_actual_seed'])
    direction = vec.get('oe', [rec['initial_drive_mask']]*len(vec['input']))
    data, oe = first['stage']
    published = [0, 0]
    for i, x in enumerate(vec['input']):
        t=ticks[i+1]
        assert t['aclk'] == r+(i+1)*q+3 and t['parked']
        assert t['sync2'] & 255 == x
        assert t['stage'] == [data, oe] and t['published'] == published
        published = [data, oe]
        data, oe = vec['data'][i]<<16, direction[i]
    assert ticks[len(vec['input'])+1]['stage'] == [data, oe]


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for key in ['observer','imem','deployment','vectors','out']:
        p.add_argument(key,type=Path)
    p.add_argument('--variant',type=int,choices=range(3),default=0)
    args=p.parse_args()
    d=args.deployment
    recpath=d/'tr1um/sampled_proof.json'
    rec=json.loads(recpath.read_text())
    if not rec['sampled_divider_restart']:
        raise ValueError('expected a deployment with the divider-restart contract')
    out=args.out.resolve()
    out.mkdir(parents=True,exist_ok=True)
    vec=json.loads(args.vectors.read_text())
    tracefile=out/'trace.json'
    with (out/'host.log').open('w') as log:
        subprocess.run([args.observer,args.imem,recpath,args.vectors,tracefile,
                        str(rec['period_clocks']),str(args.variant)],check=True,stdout=log)
    trace=json.loads(tracefile.read_text())
    iv=[os.getenv('IVERILOG','iverilog')]
    if 'IVERILOG_BASE' in os.environ:
        iv+=['-B',os.environ['IVERILOG_BASE']]
    subprocess.run([*iv,'-g2012','-s','pads_tb','-o',out/'replay',d/'core.sv',HERE/'pads_tb.sv'],check=True)
    subprocess.run([os.getenv('VVP','vvp'),out/'replay','+edges='+str(tracefile)+'.edges',
                    '+origin='+str(trace['origin']),'+restart='+str(trace['last_divider_reset'])],check=True)
    check_trace(trace,rec,vec)
    ticks=[t for t in trace['ticks'] if t['parked']]
    result=dict(period=trace['period'],variant=args.variant,samples=len(vec['input']),
                observed_aclk=trace['end_aclk']-trace['origin'],host=trace['host'],
                last_divider_reset=trace['last_divider_reset'],effective_resets=trace['core_reset_aclk_pending_dead'],
                first_park=trace['first_park'],first_functional_snap=ticks[0],next_snap=ticks[1],
                finite_pin_comparison='PASS',live_seed_at_first_wait='PASS',hardware='NOT_TESTED')
    (out/'result.json').write_text(json.dumps(result,indent=2)+'\n')


if __name__ == '__main__':
    main()
