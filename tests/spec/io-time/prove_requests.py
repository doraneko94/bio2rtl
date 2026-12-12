"""Independent HC register/decoder/count pin-table induction at two nonoverlapping phases."""
import argparse
from copy import deepcopy
import json
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'decomposition'))
from prove_words import module

COUNTER, BANK, DECODER = 'SN74HC193N', 'SN74HC273N', 'SN74HC139N'
CMP = "CD74HC688E"
Q = {CMP:(19,), COUNTER:(3,2,6,7), BANK:(2,5,6,9,12,15,16,19), DECODER:(4,5,6,7,12,11,10,9)}
D = {COUNTER:(15,1,10,9), BANK:(3,4,7,8,13,14,17,18)}
POWER = {CMP:20, COUNTER:16, BANK:20, DECODER:16}


def circuit(path, config, edge_only=False):
    report = json.loads(path.read_bytes())
    tr = report['functions']['evidence']['word_transfer']
    req = config['counter_ports']
    width = len(req['output_gpios_lsb_first'])
    word = req['state_word']
    rows = config['assignments']
    assert 0 < len(rows) <= 9 and len({r['unit'] for r in rows}) == len(rows)
    parts = [(r['device'], {int(k):v for k,v in r['pins'].items()}) for r in rows]
    drivers = {}
    for j,(kind,pins) in enumerate(parts):
        size = POWER[kind]
        assert set(pins)==set(range(1,size+1)) and (pins[size],pins[size//2])==('3V3','GND')
        for pin in Q[kind] + ((12,13) if kind==COUNTER else ()):
            n=pins[pin]
            if n!='NC':
                assert n not in drivers
                drivers[n]=(j,pin)
    seed=sum(v<<(32*i) for i,v in enumerate(tr['initial']))
    ones=sum(b['ones']<<(32*i) for i,b in enumerate(tr['invariant'][:19]))
    vary=sum((b['possible']^b['ones'])<<(32*i) for i,b in enumerate(tr['invariant'][:19]))
    # Establish the same projected width independently from the unrestricted
    # word transfer. The prior step proves closure from an arbitrary member.
    upper=((1<<32)-(1<<width))<<(32*word)
    assert not (seed & upper) and not (ones & upper)
    vary &= ~upper
    oe=tr['initial'][17]
    body=[module(path,'original'), 'module proof(input [607:0] any_state,input [31:0] last,raw,post,spare,input first,output ok);',
          f"wire [607:0] seed=608'h{seed:x},any_old=(any_state & 608'h{vary:x}) | 608'h{ones:x},old,next_word;",
          'original prep({last,any_old},old);wire [607:0] before_q=first ? seed : old; original step({raw,before_q},next_word);']
    checks=[f"next_word[544+:32]==32'h{oe:x}",f"before_q[544+:32]==32'h{oe:x}"]
    if width<32:
        checks.extend([f"before_q[{32*word+width}+:{32-width}]==0",f"next_word[{32*word+width}+:{32-width}]==0"])
    counters=[j for j,(k,_) in enumerate(parts) if k==COUNTER]
    # Establish significance from the two terminal connections, independent of instance names.
    ranks={}
    def rank(j, seen):
        assert j not in seen
        if parts[j][1][5]=="3V3": return 0
        source=drivers[parts[j][1][5]]
        return 0 if parts[source[0]][0]==DECODER else 1+rank(source[0],seen|{j})
    for j in counters:
        ranks[j]=rank(j,set())
    assert sorted(ranks.values())==list(range(len(counters)))
    pos={j:4*ranks[j] for j in counters}
    for j in counters:
        lo=pos[j]
        bits=[f'before_q[{32*word+b}]' if b<width else f'spare[{b}]' for b in range(lo,lo+4)]
        body.append(f"wire [3:0] q{j}={{{','.join(reversed(bits))}}};")

    def signal(n,active,trail=(),sampled=False):
        if n in ('3V3','GND','STROBE_n','INIT_CLEAR'):
            return "1'b"+str(int(n=='3V3' or (n=='STROBE_n' and not active)))
        if n not in drivers:
            assert n.startswith('GPIO')
            bit=int(n[4:])
            request=req['up_gpio'] if req['up_gpio'] is not None else req['down_gpio']
            if edge_only and sampled and bit==request:
                return f'(raw[{bit}] && !last[{bit}])'
            return ('raw' if sampled else 'post')+f'[{bit}]'
        assert n not in trail
        j,pin=drivers[n]
        kind,p=parts[j]
        wire=lambda i:signal(p[i],active,(*trail,n),sampled)
        if kind==CMP:
            a=[2,4,6,8,11,13,15,17]; b=[3,5,7,9,12,14,16,18]
            return '('+' || '.join([wire(1)]+[f'({wire(x)}!={wire(y)})' for x,y in zip(a,b)])+')'
        if kind==DECODER:
            ix=Q[kind].index(pin)
            g,a,b=(1,2,3) if ix<4 else (15,14,13)
            return f'({wire(g)} || ({{{wire(b)},{wire(a)}}}!=2\'d{ix%4}))'
        if kind==BANK:
            assert p[1]=='3V3' and p[11]=='SAMPLE'
            return signal(p[D[kind][Q[kind].index(pin)]],False,(*trail,n),True)
        if pin in Q[kind]:
            return f'q{j}[{Q[kind].index(pin)}]'
        clk,limit=(5,15) if pin==12 else (4,0)
        return f'({wire(clk)} || q{j}!=4\'d{limit})'

    def count_net(j, n):
        return signal(parts[j][1][n],True)
    for j in counters:
        p=parts[j][1]
        assert p[14]=='INIT_CLEAR'
        # Verify inactive clocks high and no load outside the strobe.
        checks.extend(signal(p[n],False) for n in (5,4,11))
        up,down,ld=[count_net(j,k) for k in (5,4,11)]
        # An arbitrary input change inside the active strobe must not change a clock.
        checks.extend(f"(({net})==({net.replace('post[','raw[')}))" for net in (up,down,ld))
        data='{'+','.join(count_net(j,k) for k in reversed(D[COUNTER]))+'}'
        checks += [f'({up} || {down})', f'({ld} || ({up} && {down}))']
        body.append(f"wire [3:0] d{j}=!{ld} ? {data} : !{up} ? q{j}+4'd1 : !{down} ? q{j}-4'd1 : q{j};")
        for bit in range(min(4,width-pos[j])):
            checks.append(f'd{j}[{bit}]==next_word[{32*word+pos[j]+bit}]')
    for pad in range(32):
        if oe>>pad&1:
            j,p=drivers[f'GPIO{pad}']
            assert parts[j][0]==BANK
            checks.append(f'{signal(f"GPIO{pad}",False)}==before_q[{512+pad}]')
            checks.append(f'next_word[{512+pad}]==next_word[{32*word+req["output_gpios_lsb_first"].index(pad)}]')
    body.append('assign ok=('+') && ('.join(checks)+'); endmodule')
    return '\n'.join(body)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('report',type=Path);p.add_argument('yosys');p.add_argument('out',type=Path)
    a=p.parse_args(); a.out.mkdir(parents=True,exist_ok=True)
    cfg,=[v for v in json.loads(a.report.read_bytes())['allocation']['configurations']
          if v.get('counter_ports',{}).get('mode')=='sampled_requests']
    def swap(design,kind,pa,pb,unit=0):
        pins=[v['pins'] for v in design['assignments'] if v['device']==kind][unit]
        pins[pa],pins[pb]=pins[pb],pins[pa]
    edits={'up_down':lambda d:swap(d,DECODER,'5','6'),
           'simultaneous':lambda d:swap(d,DECODER,'7','6'),
           'cascade':lambda d:swap(d,COUNTER,'4','5',1),
           'held_request':lambda d:swap(d,DECODER,'1','15'),
           'publication':lambda d:swap(d,BANK,'2','6')}
    if cfg['counter_ports'].get('stop_at_zero'):
        edits['up_down']=lambda d:swap(d,COUNTER,'4','5')
        edits['simultaneous']=lambda d:swap(d,DECODER,'7','5')
        edits['zero_comparison']=lambda d:next(r for r in d['assignments'] if r['device']==CMP)['pins'].update({'2':'GND'})
    req=cfg['counter_ports']
    pin=req['up_gpio'] if req['up_gpio'] is not None else req['down_gpio']
    edits['asynchronous_request_during_strobe']=lambda d:next(r for r in d['assignments'] if r['device']==DECODER)['pins'].update({'2':f'GPIO{pin}'})
    for name in ['original','drop_held_level',*edits]:
        d=deepcopy(cfg)
        if name in edits: edits[name](d)
        v=a.out/(name+'.v')
        try: v.write_text(circuit(a.report,d,edge_only=name=='drop_held_level'))
        except (KeyError,ValueError,AssertionError):
            if name=='original': raise
            print(name,'invalid wiring rejected');continue
        expected='-verify' if name=='original' else '-falsify'
        subprocess.run([a.yosys,'-Q','-q','-p',f'read_verilog {v.name}; prep -top proof -flatten; check -assert; sat -prove ok 1 {expected}'],cwd=a.out,check=True)
        print(name,'PASS' if name=='original' else 'counterexample')
if __name__=='__main__':main()
