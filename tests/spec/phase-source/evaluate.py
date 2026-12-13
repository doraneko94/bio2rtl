"""Run the normal CLI, numbered phase/word proofs, frozen stimuli and targeted faults."""
import argparse
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import subprocess
import sys

from freeze import CASES, WIDTH
from prove import HERE, DECADE, NAND, AND, SYNC, check
sys.path.insert(0,str(HERE.parent / 'acceptance'))
from targets import compare_samples

KNOWN = {'sample-route':['travel','credit'], 'control-mapping':['inventory','serial_panel'],
         'acceptance':['watchdog','contacts','interval_alarm','dose_remaining','pulse_peak']}


def mutations(path,cfg,solver,work):
    result={}
    def pin(device,num,net):
        def change(c):
            next(r for r in c['assignments'] if r['device']==device)['pins'][str(num)]=net
        return change
    def swap(device,a,b):
        def change(c):
            v=next(r['pins'] for r in c['assignments'] if r['device']==device)
            v[str(a)],v[str(b)]=v[str(b)],v[str(a)]
        return change
    def omit(c):
        c['devices'].pop(DECADE)
        c['chip_count']-=1
    def overlapping(c):
        row=next(r['pins'] for r in c['assignments'] if r['device']==NAND)
        row.update({'12':'phase_first','13':'phase_first'})
    def second_pulse(c):
        # Decode another valid count. The spare Schmitt gate inverts Q7; a
        # fourth actual logic package combines both active-low windows.
        dec=next(r['pins'] for r in c['assignments'] if r['device']==DECADE)
        dec['6']='extra_slot'
        gate=next(r['pins'] for r in c['assignments'] if r['device']==NAND)
        gate.update({'8':'tick5_n','12':'extra_slot','13':'extra_slot','11':'tick7_n'})
        wires={str(i):'GND' for i in range(1,15)}
        wires.update({'14':'3V3','1':'tick5_n','2':'tick7_n','3':'STROBE_n','6':'NC','8':'NC','11':'NC'})
        c['devices'][AND]=1;c['chip_count']+=1
        c['assignments'].append(dict(unit=AND+'#1',device=AND,pins=wires))
    def feedback(c):
        next(v for v in c['external_components'] if 'ohms' in v)['from']='GND'
    changes={'stuck_phase_reset':pin(DECADE,15,'3V3'), 'omit_phase_ic_from_bom':omit,
             'extra_clock_edge_during_request':pin(DECADE,14,'SAMPLE'),
             'publish_one_slot_early':swap(DECADE,2,4),'broken_oscillator_feedback':feedback}
    binding=cfg['phase_control']['data_binding']['mode']
    if binding=='sampled_shift_and_store':
        changes.update(overlapping_save_shift=overlapping,
                       swap_save_shift=swap(DECADE,10,6),
                       uninitialized_store=pin(AND,2,'3V3'))
    elif binding=='sampled_terminal':
        changes.update(count_through_terminal=pin(SYNC,7,'3V3'),skip_restart=pin(SYNC,9,'3V3'))
    elif binding=='sampled_consensus':
        changes.update(shift_before_decision=pin('CD74HC194E',11,'SAMPLE'),
                       wrong_comparison=pin('CD74HC688E',2,'GND'))
    else:
        changes.update(missing_strobe=pin(NAND,9,'GND'), extra_count=pin('SN74HC193N',5,'PHASE_CLK'))
    if binding=='sampled_requests' and cfg['chip_count']<9:
        changes['second_physical_count_window']=second_pulse
    for key,change in changes.items():
        d=deepcopy(cfg);change(d)
        try:
            check(path,d,solver,work,key)
        except (KeyError,ValueError,AssertionError) as error:
            log=work/(key+'.log')
            if log.exists():
                assert 'proof did fail' in log.read_text(),log
                result[key]='SAT_COUNTEREXAMPLE'
            else: result[key]='INVALID_NETLIST_OR_PHASE_TRACE' + (': '+str(error) if error.args else '')
            continue
        raise AssertionError(f'missed {key}')
    return result


def run(cli,path,out,models):
    out.mkdir(parents=True,exist_ok=True)
    args=[cli,'spec',path,'-o',out]
    if models: args.append('--emit-models')
    subprocess.run(['/usr/bin/time','-f','%e %M','-o',out/'cli.time',*args],check=True)
    return json.loads((out/'report.json').read_bytes())


def screen(report):
    selected=report['semiconductor_selection']
    whole=[c for c in selected['specialist_ics'] if c['coverage']=='CONDITIONAL_WHOLE']
    return dict(whole=[dict(method=c['method'],parts=c['devices'],ic=c['packages']) for c in whole],
                mcu=[dict(part=c['part'],status=c['status'],attempts=[
                    dict(method=a['method'],clock_hz=a['clock_hz'],cycles=a['cycles'],ceiling_hz=a['sample_ceiling_hz'])
                    for a in c['attempts'] if a['conditional']]) for c in selected['microcontrollers']],
                partial=[dict(method=c['method'],parts=c['devices'],unassigned=c['outstanding'])
                         for c in selected['specialist_ics'] if c['coverage']=='PARTIAL'])


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('cli',type=Path);p.add_argument('base',type=Path)
    p.add_argument('yosys');p.add_argument('out',type=Path)
    args=p.parse_args()
    out=args.out.resolve()
    vectors=json.loads((HERE/'vectors.json').read_bytes())
    records={}
    for directory,names in {**KNOWN,'phase-source':CASES}.items():
        for name in names:
            source=HERE.parent/directory/'listings'/(name+'.dis')
            folder=out/name
            old=run(args.base.resolve(),source,folder/'base',False)
            new=run(args.cli.resolve(),source,folder, directory=='phase-source')
            assert old['machine_sha256']==new['machine_sha256']
            seconds,rss=(folder/'cli.time').read_text().split()
            info=dict(image_sha256=new['machine_sha256'],before=screen(old),after=screen(new),
                      search_nodes=new['allocation']['search_nodes'],seconds=float(seconds),peak_kib=int(rss),phase=[])
            for cfg in new['allocation']['configurations']:
                kind=cfg.get('phase_control',{}).get('class')
                if kind not in ('autonomous','common_clock'):continue
                work=folder/'proof'
                trace=check(folder/'report.json',cfg,args.yosys,work,kind)
                scope=dict(kind=kind,ic=cfg['chip_count'],parts=cfg['devices'],external_clock=cfg['required_external_clock_signals'],
                    assignments=cfg['assignments'],board_parts=cfg['board_parts'],passives=cfg['external_components'],
                    trace=trace,word_induction='PASS',controller_cycle_and_restart='PASS',physical='UNKNOWN',hardware='NOT_TESTED')
                if kind=='autonomous' and directory!='phase-source':
                    scope['negatives']=mutations(folder/'report.json',cfg,args.yosys,work)
                info['phase'].append(scope)
            if directory=='phase-source':
                width=WIDTH[CASES.index(name)]
                info['finite']=compare_samples(folder,folder/'sampled-circuits.sv',width,vectors['inputs'],vectors['outputs'][name])
                assert info['finite']['status']=='PASS'
            info['artifacts']={f:hashlib.sha256((folder/f).read_bytes()).hexdigest() for f in ('report.json','report.html','architecture.svg')}
            records[name]=info
            (out/'results.json').write_text(json.dumps(records,indent=2)+'\n')
            print(name,[c['ic'] for c in info['phase']],flush=True)

if __name__=='__main__': main()
