"""Measure topological gate depth between clocked storage/ports in the mapped ASIC."""
import json
import sys
from collections import defaultdict, deque
from pathlib import Path


def depth(module):
    cells=module['cells']
    source={}
    sinks=[]
    followers=defaultdict(list)
    pending={}
    pins={}
    for name,port in module['ports'].items():
        for bit in port['bits']:
            if isinstance(bit,int):
                if port['direction']=='input': source[bit]=(0,name,None)
                else: sinks.append((name,bit))
    for name,cell in cells.items():
        ports=cell['connections']
        inputs={b for pin,bits in ports.items() if cell['port_directions'][pin]=='input' for b in bits if isinstance(b,int)}
        outputs=[b for pin,bits in ports.items() if cell['port_directions'][pin]=='output' for b in bits if isinstance(b,int)]
        if cell['type']=='DFFR':
            for b in outputs:source[b]=(0,'DFFR.Q',None)
            sinks.extend((f'DFFR.{pin}',b) for pin,bits in ports.items() if cell['port_directions'][pin]=='input' for b in bits if isinstance(b,int))
        else:
            pins[name]=(inputs,outputs)
    ready=deque()
    for name,(inputs,_) in pins.items():
        waits=inputs-source.keys()
        pending[name]=len(waits)
        if not waits:ready.append(name)
        for b in waits:followers[b].append(name)
    visited=0
    while ready:
        name=ready.popleft();visited+=1
        inputs,outputs=pins[name]
        best=max(inputs,key=lambda b: (source[b][0],b),default=None)
        level=1+(source[best][0] if best is not None else 0)
        for b in outputs:
            source[b]=(level,cells[name]['type'],best)
            for n in followers[b]:
                pending[n]-=1
                if not pending[n]: ready.append(n)
    assert visited==len(pins),'undriven input or combinational cycle'
    end,bit=max(sinks,key=lambda item:source[item[1]][0])
    gates=source[bit][0]; chain=[]
    while bit is not None:
        _,kind,bit=source[bit]
        chain.append(kind)
    return dict(gates=gates,start=chain[-1],end=end,cell_sequence=chain[-2::-1],
                scope='Longest combinational gate-count path in mapped.json; all register outputs and primary inputs are boundaries. No delay library.')


if __name__=='__main__':
    print(json.dumps(depth(json.loads(Path(sys.argv[1]).read_bytes())['modules']['sampled_loop']),indent=2))
