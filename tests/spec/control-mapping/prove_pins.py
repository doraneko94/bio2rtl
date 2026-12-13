"""Independent TI pin-table replay against the original unsliced BIO word transfer.

Base: external clear (and, for the 590, a real zero capture before observation).
Step: allow arbitrary prior state satisfying the compiler bit invariant. Execute
one prior BIO transfer to establish history, then compare a settled pin update.
"""
import argparse
from copy import deepcopy
import json
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'decomposition'))
from prove_words import module

UP = 'SN74HC193N'
EN = 'SN74HC161N'
REG = 'SN74HC590AN'
SHIFT = 'SN74HC165N'
MUX = 'SN74HC157N'
INV = 'SN74HC04N'
Q = {UP: (3,2,6,7), EN: (14,13,12,11), REG: (15,1,2,3,4,5,6,7)}
D = {UP: (15,1,10,9), EN: (3,4,5,6)}
Y = (4,7,9,12)
A = (2,5,11,14)
B = (3,6,10,13)
WIDTH = {UP:16, EN:16, REG:16, MUX:16, INV:14, SHIFT:16}
METHODS = {'Cascaded counter with decoded external control','Counter with separate storage clock','Parallel-load serial cascade'}


def circuit(report, config):
    data = json.loads(report.read_text())
    transfer = data['functions']['evidence']['word_transfer']
    packages = config['assignments']
    assert 0 < len(packages) <= 9 and len({a['unit'] for a in packages}) == len(packages)
    old = transfer['initial']
    seed = sum(v << (32*i) for i,v in enumerate(old))
    known = sum(b['ones'] << (32*i) for i,b in enumerate(transfer['invariant'][:19]))
    var = sum((b['possible'] ^ b['ones']) << (32*i) for i,b in enumerate(transfer['invariant'][:19]))
    assert (seed & ~var) == known
    body = [module(report,'original'),
            'module m(input [607:0] any_state,input [31:0] last,now,input first,output ok,legal);',
            f"wire [607:0] seed=608'h{seed:x},any_old=(any_state & 608'h{var:x}) | 608'h{known:x};",
            'wire [607:0] last_d,after; original previous({last,any_old},last_d);',
            'wire [607:0] before_q=first ? seed : last_d; original current_step({now,before_q},after);']
    drivers, present, rules, compare, base, units = {}, set(), [], [], [], []
    for j,a in enumerate(packages):
        k = a['device']
        p = {int(i):n for i,n in a['pins'].items()}
        size=WIDTH[k]
        assert set(p)==set(range(1,size+1)) and (p[size],p[size//2])==('3V3','GND')
        if k==SHIFT:
            outpins=(9,7)
        elif k in Q:
            outpins=Q[k]+{UP:(12,13),EN:(15,),REG:(9,)}[k]
        else:
            outpins=Y if k==MUX else (2,4,6,8,10,12)
        for t in outpins:
            name=p[t]
            if name=='NC':
                continue
            assert name not in drivers and name not in ('GND','3V3','INIT_CLEAR','INIT_CLEAR_n')
            drivers[name]=(j,t)
        units.append((k,p))
        present.update(p[t] for t in p if t not in outpins)
    # Time 0 and 1 are the old and new external pin levels. The 193 terminal
    # pulse is evaluated before the count changes, just as on the rising edge.
    def net(n,time):
        if n in ('GND','3V3','INIT_CLEAR','INIT_CLEAR_n'):
            return "1'b"+str(int(n in ('3V3','INIT_CLEAR_n')))
        if n in drivers:
            j,t=drivers[n]
            return f'u{j}p{t}t{time}'
        assert n.startswith('GPIO') and n[4:].isdigit(), n
        return f'{("last","now")[time]}[{int(n[4:])}]'
    for n in present:
        net(n,0)
    for j,(k,p) in enumerate(units):
        if k not in Q:
            continue
        oldbits=[]
        for pin in reversed(Q[k]):
            n=p[pin]
            if n=='NC':
                oldbits.append("1'b0")
            else:
                assert n.startswith('GPIO'), n
                oldbits.append(f'before_q[{512+int(n[4:])}]')
        body.append(f"wire [{len(Q[k])-1}:0] q{j}={{{','.join(oldbits)}}};")
    shifts={}
    tail='GND'
    while True:
        stage=next(((j,p) for j,(k,p) in enumerate(units) if k==SHIFT and p[10]==tail),None)
        if stage is None:
            break
        j,p=stage
        assert j not in shifts
        pos=8*len(shifts)
        shifts[j]=pos
        start=32*config['shift_ports']['state_word']+pos
        body.append(f'wire [7:0] q{j}=before_q[{start}+:8];')
        tail=p[9]
    assert len(shifts)==sum(k==SHIFT for k,_ in units)
    for time in (0,1):
        for j,(k,p) in enumerate(units):
            get=lambda pin:net(p[pin],time)
            signals={}
            if k==SHIFT:
                signals={9:f'q{j}[7]',7:f'!q{j}[7]'}
            elif k==INV:
                signals={b:'~'+get(a) for a,b in ((1,2),(3,4),(5,6),(9,8),(11,10),(13,12))}
            elif k==MUX:
                signals={y:f'{get(15)} ? 0 : ({get(1)} ? {get(b)} : {get(a)})' for a,b,y in zip(A,B,Y)}
            elif k==UP:
                signals={12:f'({get(5)} | !(&q{j}))',13:f'({get(4)} | (|q{j}))'}
            elif k==EN:
                signals={15:f'({get(10)} & (&q{j}))'}
            for t,expr in signals.items():
                body.append(f'wire u{j}p{t}t{time}={expr};')
    clock_ports=config.get('counter_ports')
    if clock_ports:
        clock=clock_ports['clock_gpio']
        rules.append(f'(!first || last[{clock}]=={clock_ports["previous_clock_level"]})')
        if clock_ports['mode']=='direction':
            ctrl=clock_ports['control_gpio']
            rules.append(f'(last[{ctrl}]==now[{ctrl}] || (last[{clock}] && now[{clock}]))')
    elif shifts:
        ports=config['shift_ports']
        clk=ports['clock_gpio']
        ld=ports['load_gpio']
        rules.extend([f'(!first || last[{clk}]=={ports["history"]})',
                      f'(last[{ld}]==now[{ld}] || last[{clk}]==now[{clk}])'])
    else:
        for pin,initial in config['startup_clock_levels']:
            rules.append(f'(!first || last[{pin}]=={initial})')
    # Power-up state is arbitrary. These pin checks establish the setup
    # sequence which seeds the physical zero state used in the base miter.
    # Loading the 590 output bank requires a second, real register clock.
    if shifts:
        info=config['shift_ports']
        for j in shifts:
            _,p=units[j]
            assert p[2]==f"GPIO{info['clock_gpio']}" and p[15]=='GND'
            load_net=f"GPIO{info['load_gpio']}"
            if info['load_active_high']:
                assert p[1] in drivers, 'missing active-high load inverter'
                dj,dp=drivers[p[1]]
                assert units[dj][0]==INV and dp==2 and units[dj][1][1]==load_net
            else:
                assert p[1]==load_net
        assert units[min(shifts,key=shifts.get)][1][10]=='GND'
        # A common edge moves one arbitrary initial bit out of the connected
        # chain. After 8*packages pulses its arbitrary prefix is empty.
    mask=0
    for j,(k,p) in enumerate(units):
        if k==SHIFT:
            get=lambda pin:net(p[pin],1)
            clock=get(2)
            assert p[15]=='GND'
            load='{'+','.join(get(t) for t in (6,5,4,3,14,13,12,11))+'}'
            serial='{'+f'q{j}[6:0],'+get(10)+'}'
            expr=f'!{get(1)} ? {load} : (!{net(p[2],0)} && {clock}) ? {serial} : q{j}'
            body.append(f'wire [7:0] newq{j}={expr};')
            start=32*config['shift_ports']['state_word']+shifts[j]
            compare.append(f'newq{j}==after[{start}+:8]')
            if p[9].startswith('GPIO'):
                pad=int(p[9][4:])
                mask |= 1<<pad
                compare.append(f'newq{j}[7]==after[{512+pad}]')
            continue
        if k not in Q:
            continue
        get=lambda pin:net(p[pin],1)
        rise=lambda pin:f'(!{net(p[pin],0)} && {get(pin)})'
        if k in D:
            parallel='{'+','.join(get(t) for t in reversed(D[k]))+'}'
        if k==UP:
            up,down=rise(5),rise(4)
            clear=clock_ports['clear_high_gpio']
            assert p[14]==('INIT_CLEAR' if clear is None else f'GPIO{clear}')
            expr=f'{get(14)} ? 0 : !{get(11)} ? {parallel} : ({up} && {get(4)}) ? q{j}+1 : ({down} && {get(5)}) ? q{j}-1 : q{j}'
        elif k==EN:
            expr=f'!{get(1)} ? 0 : !{rise(2)} ? q{j} : !{get(9)} ? {parallel} : ({get(7)} && {get(10)}) ? q{j}+1 : q{j}'
            clr=clock_ports['clear_high_gpio']
            if clr is None:
                assert p[1]=='INIT_CLEAR_n'
            else:
                # Startup signal must physically clear every nibble.
                base.append(f'(!now[{clr}] || !{get(1)})')
        else:
            c=config['counter_state_word']
            body.append(f'wire [7:0] hidden=before_q[{32*c}+:8];')
            expr=f'{rise(13)} ? hidden : q{j}'
            body.append(f'wire [7:0] count_next=!{get(10)} ? 0 : ({rise(11)} && !{get(12)}) ? hidden+1 : hidden;')
            compare.append(f'count_next==after[{32*c}+:8]')
            features=data['functions']['features']
            counter=next(f for f in features.values() if f['evidence'].get('word')==c and 'clear_gpio' in f['evidence'])
            clear=counter['evidence']['clear_gpio']
            count,cap=(pair[0] for pair in config['startup_clock_levels'])
            cap_edge=f'(!last[{cap}] && now[{cap}])'
            count_edge=f'(!last[{count}] && now[{count}])'
            run=f'now[{clear}]' if not counter['evidence']['clear_active_high'] else f'!now[{clear}]'
            old_run=run.replace('now','last')
            rules += [f'!({cap_edge} && ({count_edge} || !({run}) || !({old_run})))',
                      f'(({run})==({old_run}) || !{count_edge})']
            base.append(f'(({run})=={get(10)})')
            assert p[13]==f'GPIO{cap}'
            assert p[14]=='GND' and p[10] not in ('GND','3V3') and p[13].startswith('GPIO')
        w=len(Q[k])
        body.append(f'wire [{w-1}:0] newq{j}={expr};')
        for bit,t in enumerate(Q[k]):
            n=p[t]
            if n=='NC':
                continue
            pad=int(n[4:])
            assert mask & (1<<pad)==0
            mask |= 1<<pad
            compare.append(f'newq{j}[{bit}]==after[{512+pad}]')
    assert mask==old[17] and old[16]&mask==0
    compare.append(f"after[544+:32]==32'h{mask:x}")
    body += ['assign legal='+ ' && '.join(rules)+';',
             'assign ok=('+ ' && '.join(base or ['1'])+') && (!legal || ('+' && '.join(compare)+')); endmodule']
    return '\n'.join(body)


def verify(folder, config, yosys, out, fault=None):
    out.mkdir(parents=True,exist_ok=True)
    design=circuit(folder/'report.json',config)
    if fault:
        old,new=fault
        assert old in design
        design=design.replace(old,new,1)
    (out/'m.v').write_text(design)
    ys='read_verilog -sv -noautowire m.v; prep -flatten -top m; check -assert; sat -timeout 40 -prove ok 1 -verify'
    # Require reachable witnesses for both initialization and continuation.
    for first in (0,1):
        ys+=f'; sat -timeout 40 -set first {first} -prove legal 0 -falsify'
    with (out/'proof.log').open('w') as f:
        result=subprocess.run([yosys,'-p',ys],cwd=out,stdout=f,stderr=subprocess.STDOUT)
    if result.returncode and 'proof did fail!' not in (out/'proof.log').read_text():
        raise RuntimeError(f'Unresolved solver/tool failure in {out}')
    return result.returncode==0


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('report',type=Path)
    parser.add_argument('yosys',type=Path)
    parser.add_argument('out',type=Path)
    args=parser.parse_args()
    configs=json.loads((args.report/'report.json').read_text())['allocation']['configurations']
    config=next(c for c in configs if c.get('implementation') in METHODS)
    if not verify(args.report,config,args.yosys.resolve(),args.out):
        raise SystemExit('Pin miter failed; inspect proof.log')
    # Mutate the actual numbered connections, then require rejection or SAT counterexample.
    groups={a['device'] for a in config['assignments']}
    changes=[]
    if UP in groups:
        changes=[(UP,0,5,'count_down'),(UP,1,5,'3V3'),(UP,0,11,'GND')]
    if EN in groups:
        changes=[(EN,0,7,'3V3'),(EN,1,10,'3V3'),(EN,0,1,'3V3')]
    if REG in groups:
        changes=[(REG,0,13,'GND'),(REG,0,10,'3V3'),(REG,0,12,'3V3')]
    if SHIFT in groups:
        changes=[(SHIFT,0,15,'3V3'),(SHIFT,1,10,'GND'),(SHIFT,0,1,'3V3'),(SHIFT,0,11,'GND')]
    changes.extend([('duplicate',0,0,''),('output',0,0,'NC')])
    for index,(k,j,p,netname) in enumerate(changes):
        mutant=deepcopy(config)
        if k=='duplicate':
            mutant['assignments'].append(mutant['assignments'][0])
        elif k=='output':
            row=next(a for a in mutant['assignments'] if a['device'] in Q or (a['device']==SHIFT and a['pins']['9'].startswith('GPIO')))
            row['pins'][str(9 if row['device']==SHIFT else Q[row['device']][0])]=netname
        else:
            [a for a in mutant['assignments'] if a['device']==k][j]['pins'][str(p)]=netname
        try:
            accepted=verify(args.report,mutant,args.yosys.resolve(),args.out/f'mutant{index}')
        except AssertionError:
            accepted=False
        if accepted:
            raise SystemExit(f'Undetected changed binding {changes[index]}')
    if SHIFT in groups:
        j=next(index for index,a in enumerate(config['assignments']) if a['device']==SHIFT and a['pins']['10']=='GND')
        if verify(args.report,config,args.yosys.resolve(),args.out/'shift-direction',
                  (f"{{q{j}[6:0],1'b0}}",f"{{1'b0,q{j}[7:1]}}")):
            raise SystemExit('Incorrect shift wiring accepted')
    if REG in groups:
        # Publishing the new count at every count edge destroys capture/hold.
        if verify(args.report,config,args.yosys.resolve(),args.out/'publication',
                  (' ? hidden : q',' ? count_next : hidden /* bypass hold */ + 0*q')):
            raise SystemExit('Bypassed capture register accepted')
    print(f'{config["devices"]}: settled-event induction PASS; {len(changes)} changed bindings rejected')

if __name__=='__main__':
    main()
