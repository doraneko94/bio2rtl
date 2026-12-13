"""Count actual mapped instances by the destination of each register and logic cone."""
from collections import Counter,defaultdict
import json,sys
from pathlib import Path

def breakdown(path):
    m=json.loads(path.read_bytes())['modules']['sampled_loop']
    cells=m['cells']
    clocks=dict(sync1='input synchronizers',sync2='input synchronizers',phase='divider',
                elapsed='first-snapshot inhibit',published='pin publication',published_oe='pin publication')
    labels={wire:category for n,category in clocks.items() for wire in m['netnames'].get(n,{}).get('bits',[]) if type(wire)==int}
    drivers={wire:name for name,cell in cells.items() for p,w in cell['connections'].items() if cell['port_directions'][p]=='output' for wire in w}
    ownership=defaultdict(set);ff=Counter()
    def mark(wire,role):
        name=drivers.get(wire)
        if name is None or role in ownership[name] or cells[name]['type']=='DFFR':return
        ownership[name].add(role)
        for p,bits in cells[name]['connections'].items():
            if cells[name]['port_directions'][p]=='input':
                for pin in bits:mark(pin,role)
    for name,cell in cells.items():
        if cell['type']!='DFFR':continue
        outputs=[w for p,bits in cell['connections'].items() if cell['port_directions'][p]=='output' for w in bits]
        roles={labels[w] for w in outputs if w in labels}
        role=next(iter(roles)) if len(roles)==1 else 'other state'
        ff[role]+=1;ownership[name].add(role)
        for p in ('D','RST'):
            for wire in cell['connections'][p]:mark(wire,role)
    for p in ('data','oe'):
        for w in m['ports'][p]['bits']:mark(w,'pin publication')
    costs=Counter(next(iter(ownership[n])) if len(ownership[n])==1 else ('shared logic' if ownership[n] else 'other') for n in cells)
    return dict(registers_by_named_state=ff,non_overlapping_cells_by_fanout=costs,
                description='Named mapped register outputs and combinational fan-in. A gate feeding multiple roles is counted once as shared logic. No POR, pads or oscillator included.')

if __name__=='__main__':print(json.dumps(breakdown(Path(sys.argv[1])),indent=2))
