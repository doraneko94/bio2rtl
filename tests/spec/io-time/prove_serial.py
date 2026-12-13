"""Compare numbered 595, 139 and 273 pins to both complete BIO next-state words."""
from copy import deepcopy
from pathlib import Path
import argparse
import json
import subprocess
from prove_requests import BANK, DECODER, Q, D, POWER, module

SHIFT='SN74HC595N'
SHIFT_Q=(15,1,2,3,4,5,6,7)


def miter(path,cfg,exchange):
    rows=cfg['assignments']
    assert len({r['unit'] for r in rows})==len(rows)<=9
    tr=json.loads(path.read_bytes())['functions']['evidence']['word_transfer']
    ports=cfg['shift_ports']; r,h=ports['shift_word'],ports['capture_word']
    w=len(ports['output_gpios_lsb_first'])
    kinds=[r['device'] for r in rows]
    assert kinds.count(SHIFT)==kinds.count(DECODER)==1
    chips=[{int(k):v for k,v in row['pins'].items()} for row in rows]
    outputs={**Q,SHIFT:SHIFT_Q+(9,)}
    drivers={}
    for i,(kind,p) in enumerate(zip(kinds,chips)):
        size=16 if kind==SHIFT else POWER[kind]
        assert (p[size],p[size//2])==('3V3','GND') and set(p)==set(range(1,size+1))
        for n in outputs[kind]:
            if p[n]!='NC':
                assert p[n] not in drivers
                drivers[p[n]]=(i,n)
    ones=sum(b['ones']<<(32*i) for i,b in enumerate(tr['invariant'][:19]))
    vary=sum((b['possible']^b['ones'])<<(32*i) for i,b in enumerate(tr['invariant'][:19]))
    seed=sum(v<<(32*i) for i,v in enumerate(tr['initial']))
    body=[module(path,'original'),'module proof(input [607:0] any_state,input [31:0] last,raw,input first,input [15:0] spare,output ok);',
          f"wire [607:0] old,next_word,seed=608'h{seed:x},any_old=(any_state&608'h{vary:x})|608'h{ones:x},before_q=first?seed:old;",
          'original prior({last,any_old},old); original next_transfer({raw,before_q},next_word);']
    def bit(b): return w-1-b if ports['direction']=='right' else b
    for name,reg,extra in [('shift0',r,0),('save0',h,8)]:
        word=[f'before_q[{32*reg+bit(b)}]' if b<w else f'spare[{b+extra}]' for b in reversed(range(8))]
        body.append(f"wire [7:0] {name}={{{','.join(word)}}};")
    def sig(n,phase,trail=()):
        if n in ('GND','3V3','SAVE_n','SHIFT_n'):return "1'b"+str(int(n not in ('GND',phase)))
        if n not in drivers:
            assert n.startswith('GPIO') and n[4:].isdigit()
            return f'raw[{n[4:]}]'
        assert n not in trail
        idx,pin=drivers[n];p=chips[idx];kind=kinds[idx]
        wire=lambda k:sig(p[k],phase,(*trail,n))
        if kind==SHIFT: return f'save0[{SHIFT_Q.index(pin)}]'
        if kind==BANK:
            assert (p[11],p[1])==('SAMPLE','3V3')
            return wire(D[BANK][Q[BANK].index(pin)])
        y=Q[DECODER].index(pin);g,a,b=(1,2,3) if y<4 else (15,14,13)
        return f"({wire(g)} || ({{{wire(b)},{wire(a)}}} != 2'd{y%4}))"

    p=chips[kinds.index(SHIFT)]
    assert (p[10],p[13],p[9])==('INIT_CLEAR_n','GND','NC')
    checks=[sig(p[k],None) for k in (11,12)]
    phases=['SAVE_n','SHIFT_n']
    if exchange: phases.reverse()
    for j,phase in enumerate(phases):
        sh=sig(p[11],phase);cap=sig(p[12],phase)
        checks.append(f'({sh} || {cap})')
        body.append(f"wire [7:0] shift{j+1}={sh} ? shift{j} : {{shift{j}[6:0],{sig(p[14],phase)}}}, save{j+1}={cap} ? save{j} : shift{j};")
    for b in range(w):
        checks.extend([f'shift2[{b}]==next_word[{32*r+bit(b)}]',f'save2[{b}]==next_word[{32*h+bit(b)}]'])
    mask=tr['initial'][17]
    for b,pad in enumerate(ports['output_gpios_lsb_first']):
        assert kinds[drivers[f'GPIO{pad}'][0]]==BANK
        checks.extend([f'{sig(f"GPIO{pad}",None)}==before_q[{512+pad}]',f'save2[{bit(b)}]==next_word[{512+pad}]'])
    checks.extend([f"before_q[544+:32]==32'h{mask:x}",f"next_word[544+:32]==32'h{mask:x}"])
    body.append('assign ok=('+') && ('.join(checks)+'); endmodule')
    return '\n'.join(body)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('report',type=Path);p.add_argument('yosys');p.add_argument('out',type=Path)
    a=p.parse_args();a.out.mkdir(parents=True,exist_ok=True)
    cfg,=[v for v in json.loads(a.report.read_bytes())['allocation']['configurations']
          if v.get('shift_ports',{}).get('mode')=='sampled_shift_and_store']
    for test in ('original','exchange_phases','miswire_data','swap_clocks'):
        c=deepcopy(cfg)
        chip=next(r['pins'] for r in c['assignments'] if r['device']==SHIFT)
        if test=='miswire_data':chip['14']='GND'
        if test=='swap_clocks':chip['11'],chip['12']=chip['12'],chip['11']
        v=a.out/(test+'.v');v.write_text(miter(a.report,c,test=='exchange_phases'))
        cmd=f'read_verilog {v.name}; prep -top proof -flatten; check -assert; sat -prove ok 1 '
        subprocess.run([a.yosys,'-Q','-q','-p',cmd+('-verify' if test=='original' else '-falsify')],cwd=a.out,check=True)
        print(test,'PASS' if test=='original' else 'counterexample')
if __name__=='__main__':main()
