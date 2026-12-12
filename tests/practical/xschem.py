"""Compare every routed Xschem cell terminal to mapped SPICE by instance and terminal name."""
import argparse,json,re
from pathlib import Path

def validate(mapped, routed, library):
    spice=mapped.read_text().splitlines()
    schematic=routed.read_text().splitlines()
    assert not any('IS MISSING' in line.upper() for line in schematic), 'unresolved symbol'
    def cells(lines):
        return {a[0].lower(): (a[-1],a[1:-1]) for line in lines
                if (a:=line.split()) and a[0].lower().startswith('xgpio_cell_')}
    source,target=cells(spice),cells(schematic)
    assert source and source.keys()==target.keys(), 'missing or extra cell'
    subckts={a[1]:[p.upper() for p in a[2:]] for line in schematic if (a:=line.split()) and a[0].lower()=='.subckt'}
    # All top ports and supplies have fixed identities. Internal Xschem net names are arbitrary.
    ports=next(line.split()[2:] for line in spice if line.startswith('.subckt '))
    assert len(ports)==len(set(ports)), 'duplicate top port'
    formal={p:p for p in ports}
    reverse=formal.copy()
    pins=0
    for name,(kind,connections) in source.items():
        actual,signals=target[name]
        assert actual==kind and len(signals)==len(connections), name
        mp=dict(zip((p.upper() for p in library[kind]),connections,strict=True))
        xp=dict(zip(subckts[kind],signals,strict=True))
        assert mp.keys()==xp.keys(), (kind,mp,xp)
        for pin,v in mp.items():
            w=xp[pin]
            assert formal.setdefault(v,w)==w and reverse.setdefault(w,v)==v,(name,pin,v,w)
            pins+=1
    return dict(cells=len(source),checked_terminals=pins,port_count=len(ports),hierarchy=sorted(subckts),status="PASS")

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mapped",type=Path);parser.add_argument("routed",type=Path)
    a=parser.parse_args()
    lib=json.loads((Path(__file__).resolve().parents[2]/'technology/tr1um_cell_spice_pins.json').read_text())['cells']
    print(json.dumps(validate(a.mapped,a.routed,lib),indent=2))
