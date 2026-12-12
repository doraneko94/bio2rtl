"""Compose numbered phase-source reachability with independent numbered datapath SAT miters."""
import argparse
from collections import Counter
from copy import deepcopy
import json
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / 'io-time'))
import prove_requests as counters
import prove_serial as serial

DECADE, NAND, AND, POR = 'CD74HC4017E', 'SN74HC132N', 'SN74HC08N', 'MCP100T-300I/TT'
PINS = (3, 2, 4, 7, 10, 1, 5, 6, 9, 11)
GATES = ((1, 2, 3), (4, 5, 6), (9, 10, 8), (12, 13, 11))
SYNC = 'SN74HC161N'
SHIFT4 = 'CD74HC194E'
NAND2 = 'SN74HC00N'


def partition(cfg):
    """Reconstruct power, feedback, CP, MR and the measured output waveforms from pins."""
    rows = cfg['assignments']
    assert len(rows) == cfg['chip_count'] <= 9
    assert len({r['unit'] for r in rows}) == len(rows)
    assert Counter(r['device'] for r in rows) == cfg['devices']
    chips = {}
    drivers = {}
    def drive(net, operation):
        if net != 'NC':
            assert net not in drivers and net not in ('3V3','GND')
            drivers[net] = operation
    data = []
    for row in rows:
        kind = row['device']
        p = {int(k): v for k, v in row['pins'].items()}
        if kind not in (POR, NAND, DECADE, AND):
            data.append(deepcopy(row))
            continue
        assert kind not in chips
        chips[kind] = p
        size = {POR:3, NAND:14, AND:14, DECADE:16}[kind]
        assert set(p) == set(range(1, size+1))
        plus, gnd = (2, 3) if kind == POR else (size, size//2)
        assert (p[plus], p[gnd]) == ('3V3', 'GND')
        if kind == POR:
            drive(p[1], ('ready',))
        elif kind == DECADE:
            for index, pin in enumerate(PINS):
                drive(p[pin], ('decode', index))
            assert p[12] == 'NC'
        else:
            for a, b, y in GATES:
                drive(p[y], (kind, p[a], p[b]))
                if p[y] == 'NC':
                    assert p[a] == p[b] == 'GND'
    # Check physical outputs across the partition as well as within each half.
    driven=set(drivers)
    data_outputs={**counters.Q, counters.COUNTER:counters.Q[counters.COUNTER]+(12,13),
                  serial.SHIFT:serial.SHIFT_Q+(9,), SYNC:(14,13,12,11,15),
                  SHIFT4:(15,14,13,12), NAND2:(3,6,8,11)}
    for row in data:
        for pin in data_outputs[row['device']]:
            net=row['pins'][str(pin)]
            if net!='NC':
                assert net not in driven and net not in ('3V3','GND')
                driven.add(net)
    phase = chips[DECADE]
    cfgclass = cfg['phase_control']['class']
    local = cfgclass == 'autonomous'
    required = [] if local else ['REF_CLK']
    assert cfg['required_external_clock_signals'] == required
    assert {POR,NAND,DECADE} <= set(chips) <= {POR,NAND,DECADE,AND}
    if any(r['device']==serial.SHIFT for r in data): assert AND in chips
    sense = 'REF_CLK'
    if local:
        res, = [c for c in cfg['external_components'] if c.get('ohms')]
        cap, = [c for c in cfg['external_components'] if c['part']=='timing capacitor']
        assert res['ohms'] > 0 and cap['capacitance_nf'] > 0
        assert res['quantity'] == cap['quantity'] == 1 and cap['to'] == 'GND'
        sense = cap['from']
        assert sense not in drivers and {res['from'],res['to']} == {phase[14],sense}
    def voltage(net, state, ready, threshold, save=True, trail=()):
        if net in ('3V3','GND'): return net=='3V3'
        if net == sense: return threshold
        if net == 'save_clock': return save
        assert net not in trail
        op, *args = drivers[net]
        if op == 'decode': return state == args[0]
        if op == 'ready': return ready
        a, b = [voltage(x,state,ready,threshold,save,(*trail,net)) for x in args]
        return not (a and b) if op == NAND else (a and b)
    ports = cfg['phase_control']['data_binding']
    shifting = ports['mode']=='sampled_shift_and_store'
    names = ['SAMPLE', 'SAVE_n','SHIFT_n'] if shifting else ['SAMPLE','STROBE_n']
    def expected(slot):
        return [slot==2,slot!=4,slot!=7] if shifting else [slot==2,slot!=5]
    # The decade is a five-stage Johnson counter; successive valid codes
    # differ at one stage, including the 9->0 transition.
    johnson=[0]
    for _ in range(10):
        q=johnson[-1]
        johnson.append(((q<<1)&31) | (1-(q>>4)))
    assert johnson[-1]==0 and len(set(johnson[:-1]))==10
    assert all((a^b).bit_count()==1 for a,b in zip(johnson,johnson[1:]))
    # Exercise reset from every running phase, both clock levels and both save requests.
    for slot in range(10):
        for level in (False,True):
            assert voltage(phase[15],slot,False,level)
            assert voltage(phase[14],slot,False,level)
            for ready in (False, True):
                assert not voltage(phase[13],slot,ready,level)
                for r in data:
                    p=r['pins']
                    if r['device'] == counters.BANK:
                        assert voltage(p['1'],slot,ready,level)==ready
                        assert voltage(p['11'],slot,ready,level)==(slot==2), f'publication clock at slot {slot}'
                    elif r['device'] == counters.COUNTER:
                        assert voltage(p['14'],slot,ready,level)==(not ready)
                    elif r['device'] in (SYNC, SHIFT4):
                        assert voltage(p['1'],slot,ready,level)==ready
                    elif r['device']==serial.SHIFT:
                        assert voltage(p['10'],slot,ready,level)==ready
                        for save in (False,True):
                            assert voltage(p['12'],slot,ready,level,save)==(ready and save)
    # Abstract a real threshold crossing at the passive RC node. The next crossing
    # has the direction of the previous output; the delay and its bounds are analog.
    # With an external reference, toggle that one input independently.
    state, level, clk = 0, local, True
    assert [voltage(n,state,False,level) for n in names] == expected(0)
    clk = voltage(phase[14],state,True,level)
    trace=[]
    boundary=(state,level,clk)
    for half_period in range(40):
        assert not voltage(phase[15],state,True,level)
        actual=[voltage(n,state,True,level) for n in names]
        assert actual == expected(state), f'slot {state}: {names} actual {actual}, expected {expected(state)}'
        before = clk
        level = clk if local else not level
        clk = voltage(phase[14],state,True,level)
        assert clk != before
        if clk:
            state=(state+1)%10
            trace.append((state,[voltage(n,state,True,level) for n in names]))
        if half_period % 20 == 19:
            assert (state,level,clk)==boundary
    assert [q for q,_ in trace[:20]] == list(range(1,10))+[0]+list(range(1,10))+[0]
    # All active-low control inputs have been proved disabled in reset Q0. At
    # 595 reset release the decoded save clock is high (no active SAVE). The
    # AND edge therefore captures the previously cleared shift bank before Q2.
    for r in data:
        p = r['pins']
        if r['device'] == counters.BANK: p['1']='3V3'
        elif r['device']==serial.SHIFT: p.update({'10':'INIT_CLEAR_n','12':'save_clock'})
        elif r['device'] in (SYNC, SHIFT4): p['1']='INIT_CLEAR_n'
    serial_data = shifting or ports['mode']=='sampled_consensus'
    return dict(assignments=data,**{'shift_ports' if serial_data else 'counter_ports':ports}),trace[:10]


def terminal(path,cfg):
    """Bind the two comparator operands, all enables, carry wires and publication independently."""
    rows=cfg['assignments']
    ports=cfg['counter_ports']
    state_word=ports['state_word']
    r=json.loads(path.read_bytes())['functions']['evidence']['word_transfer']
    limit=ports['terminal']
    mask=r['initial'][17]
    assert r['initial'][state_word]==0 and r['initial'][16]&mask==0 and mask==1<<ports['terminal_gpio']
    pins=[{int(k):v for k,v in row['pins'].items()} for row in rows]
    drivers={}
    ff=[]
    ff_pins=(14,13,12,11)
    for i,(row,p) in enumerate(zip(rows,pins)):
        kind=row['device']
        allpins=16 if kind==SYNC else counters.POWER[kind]
        assert set(p)==set(range(1,allpins+1)) and (p[allpins],p[allpins//2])==('3V3','GND')
        for n in (ff_pins+(15,) if kind==SYNC else counters.Q[kind]):
            net=p[n]
            if net!='NC':
                assert net not in drivers
                drivers[net]=(i,kind,n)
        if kind==SYNC: ff.append(i)
    def sig(net,trail=()):
        if net in ('3V3','GND'):return "1'b"+str(int(net=='3V3'))
        assert net not in trail
        if net not in drivers:
            assert net.startswith('GPIO') and net[4:].isdigit()
            return f'raw[{net[4:]}]'
        i,k,n=drivers[net];p=pins[i]
        val=lambda pin:sig(p[pin],(*trail,net))
        if k==SYNC:
            if n==15:return f'({val(10)} && (&q{i}))'
            return f'q{i}[{ff_pins.index(n)}]'
        if k==counters.DECODER:
            iy=counters.Q[k].index(n); g,a,b=(1,2,3) if iy<4 else (15,14,13)
            return f"({val(g)} || ({{{val(b)},{val(a)}}} != 2'd{iy%4}))"
        if k==counters.BANK:
            assert (p[11],p[1])==('SAMPLE','3V3')
            return val(counters.D[k][counters.Q[k].index(n)])
        assert k==counters.CMP
        return '('+' || '.join([val(1)]+[f'({val(a)}!={val(b)})' for a,b in zip([2,4,6,8,11,13,15,17],[3,5,7,9,12,14,16,18])])+')'
    # Establish word order from actual carry wiring rather than report order.
    def rank(i,path=()):
        assert i not in path
        ent=pins[i][10]
        if ent=='3V3':return 0
        j,k,n=drivers[ent];assert k==SYNC and n==15
        return rank(j,(*path,i))+1
    seq=sorted(ff,key=rank)
    assert [rank(i) for i in seq]==list(range(len(seq)))
    body=[counters.module(path,'original'),'module proof(input [607:0] prior,input [31:0] raw,last,input first,output ok);']
    seed=sum(v<<(32*i) for i,v in enumerate(r['initial']))
    vary=sum((v['possible']^v['ones'])<<(32*i) for i,v in enumerate(r['invariant'][:19]))
    ones=sum(v['ones']<<(32*i) for i,v in enumerate(r['invariant'][:19]))
    body+= [f"wire [607:0] pre=(prior&608'h{vary:x})|608'h{ones:x},old,state=first?608'h{seed:x}:old,d;",
            'original prev({last,pre},old); original step({raw,state},d);',
            f'wire [31:0] count=state[{32*state_word}+:32], newcount=d[{32*state_word}+:32];']
    for k,i in enumerate(seq):
        body.append(f'wire [3:0] q{i}=count[{4*k}+:4];')
    for i in seq:
        p=pins[i]
        assert p[1]=='INIT_CLEAR_n' and p[2]=='STROBE_n'
        word="{"+','.join(sig(p[n]) for n in (6,5,4,3))+"}"
        body.append(f"wire [3:0] d{i}=!{sig(p[9])} ? {word} : ({sig(p[7])} && {sig(p[10])})?q{i}+4'd1:q{i};")
    new='{' + ','.join(f'd{i}' for i in reversed(seq))+'}'
    pad=ports['terminal_gpio']; out=f'GPIO{pad}'
    assert drivers[out][1]==counters.BANK
    # Sequential relation includes the staged terminal indication. Base and
    # closure on the full D word are checked, including inaccessible upper bits.
    body.append(f"assign ok=(count>{limit}) || (({new}==newcount) && newcount<={limit} && ({sig(out)}==(count=={limit})) && (d[{512+pad}]==(newcount=={limit})) && d[544+:32]==32'h{mask:x}); endmodule")
    return '\n'.join(body)


def consensus(path,cfg):
    """Evaluate the two acquisition phases, including old/new publication, from pin tables."""
    ports=cfg['shift_ports']; w=ports['retained_history_bits']
    hist,held=ports['history_word'],ports['held_word']
    pad=ports['output_gpio']
    tr=json.loads(path.read_bytes())['functions']['evidence']['word_transfer']
    seed=sum(v<<(32*i) for i,v in enumerate(tr['initial']))
    assert tr['initial'][hist]==tr['initial'][held]==0 and tr['initial'][17]==1<<pad and tr['initial'][16]&(1<<pad)==0
    vary=sum((v['possible']^v['ones'])<<(32*i) for i,v in enumerate(tr['invariant'][:19]))
    ones=sum(v['ones']<<(32*i) for i,v in enumerate(tr['invariant'][:19]))
    body=[counters.module(path,'original'),'module proof(input [607:0] prior,input [31:0] raw,last,post,input first,output ok);',
          f"wire [607:0] pre=(prior&608'h{vary:x})|608'h{ones:x},old,state=first?608'h{seed:x}:old,d;",
          'original prev({last,pre},old); original step({raw,state},d);']
    chips=[(r['device'],{int(k):v for k,v in r['pins'].items()}) for r in cfg['assignments']]
    drivers={}
    Q4=(15,14,13,12)
    outs={SHIFT4:Q4,NAND2:(3,6,8,11),counters.CMP:(19,),counters.BANK:counters.Q[counters.BANK]}
    for i,(k,p) in enumerate(chips):
        n={SHIFT4:16,NAND2:14,counters.CMP:20,counters.BANK:20}[k]
        assert set(p)==set(range(1,n+1)) and (p[n],p[n//2])==('3V3','GND')
        for pin in outs[k]:
            if p[pin]!='NC':
                assert p[pin] not in drivers
                drivers[p[pin]]=(i,k,pin)
    def offset(i,trail=()):
        assert i not in trail
        j,k,n=drivers[chips[i][1][2]]
        if k==counters.BANK: return 0
        assert k==SHIFT4 and n==Q4[-1]
        return 4+offset(j,(*trail,i))
    def sig(net,post_sample=False,trail=()):
        if net in ('3V3','GND'): return "1'b"+str(int(net=='3V3'))
        if net not in drivers:
            assert net.startswith('GPIO') and net[4:].isdigit()
            return ('post' if post_sample else 'raw')+f'[{net[4:]}]'
        assert net not in trail
        i,k,n=drivers[net];p=chips[i][1]
        wire=lambda idx:sig(p[idx],post_sample,(*trail,net))
        if k==SHIFT4: return f'state[{32*hist+offset(i)+Q4.index(n)}]'
        if k==NAND2:
            a,b,_=next(g for g in GATES if g[2]==n)
            return f'!({wire(a)} && {wire(b)})'
        if k==counters.CMP:
            return '('+' || '.join([wire(1)]+[f'({wire(a)}!={wire(b)})' for a,b in zip([2,4,6,8,11,13,15,17],[3,5,7,9,12,14,16,18])])+')'
        assert (p[11],p[1])==('SAMPLE','3V3')
        if post_sample:
            return sig(p[counters.D[k][counters.Q[k].index(n)]],False)
        assert net=='held'
        return f'state[{32*held}]'
    checks=[]
    claimed=[]
    for i,(k,p) in enumerate(chips):
        if k==SHIFT4:
            assert (p[1],p[11],p[9],p[10])==('INIT_CLEAR_n','STROBE_n','3V3','GND')
            for b in range(min(4,w-offset(i))):
                target=offset(i)+b
                value=sig(p[2] if b==0 else p[Q4[b-1]],True)
                checks.append(f'({value}==d[{32*hist+target}])')
                claimed.append(target)
    assert sorted(claimed)==list(range(w))
    for net in ('held',f'GPIO{pad}'):
        assert drivers[net][1]==counters.BANK
    checks.extend([f"({sig('held',True)}==d[{32*held}])",f"({sig('GPIO'+str(pad),True)}==state[{32*held}])",
                   f"(d[{512+pad}]==d[{32*held}])",f"(d[544+:32]==32'h{1<<pad:x})"])
    body.append('assign ok='+' && '.join(checks)+'; endmodule')
    return '\n'.join(body)


def check(path, cfg, yosys, folder, label):
    data, trace=partition(cfg)
    if data.get('shift_ports',{}).get('mode')=='sampled_consensus':
        v=consensus(path,data)
    elif 'shift_ports' in data:
        v=serial.miter(path,data,False)
    elif data['counter_ports']['mode']=='sampled_terminal':
        v=terminal(path,data)
    else:
        v=counters.circuit(path,data)
    folder.mkdir(exist_ok=True,parents=True)
    (folder/(label+'.v')).write_text(v)
    solve=subprocess.run([yosys,'-Q','-p',f'read_verilog {label}.v; prep -top proof -flatten; check -assert; sat -prove ok 1 -verify'],cwd=folder,capture_output=True,text=True)
    (folder/(label+'.log')).write_text(solve.stdout+solve.stderr)
    assert solve.returncode==0, solve.stderr[-400:]
    return trace


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('report',type=Path);p.add_argument('yosys');p.add_argument('work',type=Path)
    a=p.parse_args()
    for c in json.loads(a.report.read_bytes())['allocation']['configurations']:
        kind=c.get('phase_control',{}).get('class')
        if kind in ('autonomous','common_clock'):
            trace=check(a.report,c,a.yosys,a.work,kind)
            print(kind,'PASS',trace)
