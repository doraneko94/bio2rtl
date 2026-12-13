"""Held-out pin semantics. Frozen after the selection, transfer and timing changes."""
import argparse
from pathlib import Path
import random
import model
from model import digest
PINS={"reload_timer_4bit_alt":(6,16,5),"rolling_population_6":(3,16,3),
      "serial_compare_reverse":(13,16,1),"dual_open_drain_exchange_alt":(7,16,2)}
def samples(name,seed=20261213):
    if name=="serial_compare_reverse":
        yield from model.samples("serial_threshold_ge_8bit",seed)
        return
    if name=="dual_open_drain_exchange_alt":
        yield from model.samples("dual_open_drain_exchange",seed)
        return
    if name=="reload_timer_4bit_alt":
        for p in range(16):
            yield 32
            for _ in range(18): yield from [p,p|16]
    else:
        for h in range(64):
            for bit in [0,1]:
                yield 4
                for i in range(5,-1,-1):
                    d=(h>>i)&1
                    yield from [d,d|2]
                yield from [bit,bit|2]
    rng=random.Random(seed)
    yield from (rng.randrange(1<<PINS[name][0]) for _ in range(96))

def evaluate(name,inputs):
    if name=="dual_open_drain_exchange_alt":
        yield from model.evaluate("dual_open_drain_exchange",inputs)
        return
    last=q=rx=threshold=0
    history=[]
    for word in inputs:
        edge=word&~last
        last=word
        if name=="reload_timer_4bit_alt":
            if word&32:q=0
            elif edge&16:q=(word&15) if q==15 else q+1
            out=q+16*(q==15)
        elif name=="rolling_population_6":
            if word&4:history=[]
            elif edge&2:history=(history+[word&1])[-6:]
            out=sum(history)
        elif name=="serial_compare_reverse":
            if not word&16:q=0
            elif edge&8:q=int((word>>5&255)<threshold)
            if edge&4:threshold=rx
            if edge&2:rx=(2*rx+(word&1))%256
            out=q
        else:raise ValueError(name)
        yield word,out<<16,((1<<PINS[name][2])-1)<<16

if __name__=='__main__':
    import sys
    from freeze import freeze
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('sim',type=Path);p.add_argument('out',type=Path)
    a=p.parse_args()
    freeze(a.sim,a.out,sys.modules[__name__])
