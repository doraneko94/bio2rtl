"""Compare every routed Xschem cell terminal to mapped SPICE by instance and terminal name."""
import argparse,json
from pathlib import Path

def validate(mapped, routed, library):
    spice=mapped.read_text().splitlines()
    schematic=routed.read_text().splitlines()
    assert not any('IS MISSING' in line.upper() for line in schematic), 'unresolved symbol'
    def cells(lines):
        result = {}
        for line in lines:
            fields = line.split()
            if not fields or not fields[0].lower().startswith('xgpio_cell_'):
                continue
            name = fields[0].lower()
            assert name not in result, f'duplicate instance {name}'
            result[name] = fields[-1], fields[1:-1]
        return result
    def aliases(lines):
        ties = {}
        for line in lines:
            fields = line.split()
            if fields and fields[0].lower().startswith('vportalias'):
                name, a, b, volts = fields
                assert float(volts) == 0 and name.lower() not in ties, line
                ties[name.lower()] = sorted((a, b))
        return ties

    assert aliases(spice) == aliases(schematic), 'missing or incorrect external port tie'
    source,target=cells(spice),cells(schematic)
    assert source and source.keys()==target.keys(), 'missing or extra cell'
    subckts={a[1]:[p.upper() for p in a[2:]] for line in schematic if (a:=line.split()) and a[0].lower()=='.subckt'}
    # All top ports and supplies have fixed identities. Internal Xschem net names are arbitrary.
    top = next(line.split()[1:] for line in spice if line.startswith('.subckt '))
    header = next(i for i, line in enumerate(schematic) if line.startswith('**.subckt '))
    routed_top = schematic[header].split()[1:]
    for line in schematic[header + 1:]:
        if not line.startswith('*+'):
            break
        routed_top.extend(line[2:].split())
    assert top == routed_top, 'top-level port or pin-order mismatch'
    ports = top[1:]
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
