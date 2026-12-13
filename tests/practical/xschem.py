"""Compare every routed Xschem cell terminal to mapped SPICE by instance and terminal name."""
import argparse,json
from pathlib import Path

def validate(mapped, routed, library):
    spice=mapped.read_text().splitlines()
    schematic=routed.read_text().splitlines()
    assert not any('IS MISSING' in line.upper() for line in schematic), 'unresolved symbol'
    def top_body(lines, start, end):
        headers=[i for i,line in enumerate(lines) if line.lower().startswith(start+' ')]
        assert headers, 'missing core header'
        body=[]
        for line in lines[headers[0]+1:]:
            if line.lower().split()[:1]==[end]:
                return body
            fields=line.split()
            if fields and fields[0][0] not in ('*','+'):
                body.append(fields)
        raise AssertionError('unterminated core')

    def elements(body):
        cells,ties={},{}
        names=set()
        for fields in body:
            name=fields[0].lower()
            assert name not in names, f'duplicate element {name}'
            names.add(name)
            if name.startswith('x'):
                assert fields[-1] in library, f'unknown cell {fields[-1]}'
                cells[name]=fields[-1],fields[1:-1]
            elif name.startswith('vportalias'):
                _,a,b,value=fields
                assert float(value)==0 and a!=b, fields
                ties[name]=sorted((a,b))
            else:
                raise AssertionError(f'unexpected core element {name}')
        return cells,ties

    source,expected_ties=elements(top_body(spice,'.subckt','.ends'))
    target,routed_ties=elements(top_body(schematic,'**.subckt','**.ends'))
    assert expected_ties==routed_ties, 'missing or incorrect external port tie'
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
