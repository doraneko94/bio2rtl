"""Check physical lane wiring and compose it with the frozen BIO nets.

The physical package pin orders below come from the pin tables independently
of the allocator. Yosys compares the reconstructed state bits at the cut.
"""
import argparse
import json
from pathlib import Path
import subprocess
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'circuits'))
from prove import module

def check(folder,yosys):
    report=folder/'report.json'
    r=json.loads(report.read_text())
    cuts=r['functions'].get('circuits',{})
    regs={s['word']:s for s in cuts.get('storage',[])}
    formulas=set()
    pins=dict(D=[3,4,7,8,13,14,17,18],Q=[2,5,6,9,12,15,16,19],A=[2,5,11,14],B=[3,6,10,13],Y=[4,7,9,12])
    for cfg in r['allocation']['configurations']:
        if cfg.get('implementation')!='Catalog subgraph cover':continue
        assert cfg['status']=='PARTIAL MATCH' and cfg['unassigned']
        assert len({a['state_word'] for a in cfg['assignments']})==len(cfg['assignments'])
        for a in cfg['assignments']:
            word=a['state_word']; reg=regs[word]; root=a['root']
            old=f'state[{32*word}+:32]'
            if a['method']=='enabled_register':
                assert (a['clock_pin'],a['clear_n_pin'],a['mux_select_pin'],a['mux_enable_n_pin'])==(11,1,1,15)
                lane_bits=0
                for lane in a['lanes']:
                    q,f=lane['q_to_mux_feedback_pin']; y,d=lane['mux_out_to_d_pin']; bit=lane['bit']
                    assert pins['Q'].index(q)==pins['D'].index(d)
                    j=pins['Y'].index(y)
                    data=f"n{a['write_data_net']}[{bit}]";prev=f'state[{32*word+bit}]'
                    if f==pins['A'][j]: av,bv=prev,data; assert lane['new_data_to_mux_pin']==pins['B'][j]
                    else: av,bv=data,prev; assert f==pins['B'][j] and lane['new_data_to_mux_pin']==pins['A'][j]
                    formulas.add(f"(n{root}[{bit}] == (n{a['select_net']} ? {bv} : {av}))")
                    lane_bits|=1<<bit
                assert lane_bits==reg['variable_mask']
            elif a['method']=='serial shift and parallel publication':
                # QA receives SER, QB receives old QA, etc. Decode the emitted binding.
                pad=[15,1,2,3,4,5,6,7]; logical=a['parallel_pins_lsb_first'];old_bit={pin:i for i,pin in enumerate(logical)}
                guard=' && '.join(('' if high else '!')+f'n{g}' for g,high in a['write_when']) or "1'b1"
                for bit,q in enumerate(logical):
                    lane=pad.index(q)
                    new=(f'state[{608+a["serial_gpio"]}]' if lane==0 else f'state[{32*word+old_bit[pad[lane-1]]}]')
                    formulas.add(f"(n{root}[{bit}]==(({guard})?{new}:state[{32*word+bit}]))")
            else:
                assert a['method']=='hardware phase and compare channel'
                top=a['settings'].get('ARR',a['settings'].get('PER'))
                k=a['ticks_per_setting']
                assert top+1==k*(1<<reg['variable_mask'].bit_count())
                assert a['settings']['CNT_at_first_compare']==(reg['initial']+1)%((top+1)//k)*k
                for ch in a.get('channels',[a]):
                    threshold=ch['threshold_net']
                    # Check the exposed compare for all phase and static in-range settings.
                    formulas.add(f"(n{threshold}>{a['setting_range'][1]} || (n{ch['root']} == ((({old}+1)&32'h{reg['variable_mask']:x}) < n{threshold})))")
    if not formulas:return 0
    body=module(report,'m').replace('output [607:0] result','output ok').split('assign result[')[0]
    invariant=r['functions']['evidence']['word_transfer']['invariant']
    pre=[]
    for i,b in enumerate(invariant[:19]):
        mask=(~(b['ones']^b['possible']))&0xffffffff
        if mask:pre.append(f"((state[{i*32}+:32] & 32'h{mask:x})==32'h{b['ones']:x})")
    (folder/'binding-miter.v').write_text(body+'assign ok=!('+' && '.join(pre)+') || ('+' && '.join(sorted(formulas))+'); endmodule\n')
    with (folder/'binding-proof.log').open('w') as log:
        subprocess.run([yosys,'-p','read_verilog -sv binding-miter.v; prep -top m; techmap; opt; sat -prove ok 1 -verify'],cwd=folder,stdout=log,stderr=subprocess.STDOUT,check=True)
    return len(formulas)
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('yosys',type=Path);p.add_argument('reports',nargs='+',type=Path);a=p.parse_args()
    for folder in a.reports:print(folder,check(folder,a.yosys.resolve()),flush=True)
