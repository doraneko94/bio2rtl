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
    assert first['aclk'] == r+q+3 and first['parked'] and first['pc'] == rec['wait_pc']
    assert first['stage'] == rec['seed'][16:18] and first['published'] == [0, 0]
    assert first['mask'] == rec['seed'][18]
    assert all(value == seed for _, value, seed in first['live_actual_seed'])
    direction = vec.get('oe', [rec['initial_drive_mask']]*len(vec['input']))
    data, oe = first['stage']
    published = [0, 0]
    for i, x in enumerate(vec['input']):
        t=ticks[i+1]
        assert t['aclk'] == r+(i+1)*q+3 and t['parked']
        sense_mask = vec.get('sense_mask', 255)
        assert t['sync2'] & sense_mask == vec.get('sense', vec['input'])[i] & sense_mask
        assert t['stage'] == [data, oe] and t['published'] == published
        published = [data, oe]
        data, oe = vec['data'][i]<<16, direction[i]
    final = ticks[len(vec['input'])+1]
    assert final['aclk'] == r+(len(vec['input'])+1)*q+3 and final['parked']
    assert final['stage'] == [data, oe] and final['published'] == published


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for key in ['observer','imem','deployment','vectors','out']:
        p.add_argument(key,type=Path)
    p.add_argument('--variant',type=int,choices=range(4),default=0)
    args=p.parse_args()
    d=args.deployment
    recpath=d/'tr1um/sampled_proof.json'
    rec=json.loads(recpath.read_text())
    if not rec['sampled_divider_restart']:
        raise ValueError('expected a deployment with the divider-restart contract')
    out=args.out.resolve()
    out.mkdir(parents=True,exist_ok=True)
    result_path = out/'result.json'
    result_path.unlink(missing_ok=True)
    vec=json.loads(args.vectors.read_text())
    tracefile=out/'trace.json'
    with (out/'host.log').open('w') as log:
        subprocess.run([args.observer,args.imem,recpath,args.vectors,tracefile,
                        str(rec['period_clocks']),str(args.variant)],check=True,stdout=log)
    trace=json.loads(tracefile.read_text())
    proof=json.loads((d/'report.json').read_text())['startup']
    reset=trace['core_reset_aclk_pending_dead'][-3:]
    assert len(reset)==3 and reset[0][0]+2==reset[1][0]+1==reset[2][0]
    assert reset[2][1:]==[0, 0, False]
    pc_zero=trace['first_pc_zero_operand']
    assert 0 < pc_zero < trace['first_park']
    assert trace['first_park']-pc_zero <= proof['pc_zero_to_first_park_advancing_clocks_upper_bound']
    assert pc_zero-trace['last_divider_reset'] <= trace['period']+2-proof['pc_zero_to_first_park_advancing_clocks_upper_bound']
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
                first_pc_zero_operand=pc_zero,imem0_words_checked=trace['imem0_words_checked_at_load_and_end'],
                first_park=trace['first_park'],first_functional_snap=ticks[0],next_snap=ticks[1],
                finite_pin_comparison='PASS',live_seed_at_first_wait='PASS',hardware='NOT_TESTED')
    result_path.write_text(json.dumps(result,indent=2)+'\n')


if __name__ == '__main__':
    main()
