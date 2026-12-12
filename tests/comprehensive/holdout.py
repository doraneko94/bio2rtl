"""Second cohort, frozen after the sampled GPIO fix. Aliases share the external reference."""
import argparse
import json
from pathlib import Path
import random
from reference import PINS as ORIGINAL, digest, evaluate as original_eval, samples as original_samples

ALIASES = {'serial_limit_alarm_alt':'serial_limit_alarm','wide_accumulator_alt':'wide_signed_accumulator',
           'open_drain_handshake_alt':'open_drain_handshake'}
PINS = {name:ORIGINAL[parent] for name,parent in ALIASES.items()}
PINS.update(reload_timer_12bit=(14,16,13),majority_history_7=(3,16,1))

def samples(name, seed=20261213):
    if name in ALIASES:
        yield from original_samples(ALIASES[name],seed)
        return
    if name=='reload_timer_12bit':
        yield 8192
        for preset in (0,1,4094,4095):
            for i in range(4099):
                yield preset
                yield preset | 4096
    else:
        for word in range(128):
            yield 4
            for i in reversed(range(7)):
                bit=(word>>i)&1
                yield from (bit, bit|2, bit)
    rng=random.Random(seed)
    for _ in range(257):
        yield rng.getrandbits(PINS[name][0])

def evaluate(name,pins):
    if name in ALIASES:
        yield from original_eval(ALIASES[name],pins)
        return
    q=old=0
    history=[0]*7
    for x in pins:
        if name=='reload_timer_12bit':
            if x&8192: q=0
            elif x&~old&4096: q=x%4096 if q==4095 else q+1
            yield x,(q|((q==4095)<<12))<<16,8191<<16
        else:
            if x&4: history=[0]*7
            elif x&~old&2: history=history[1:]+[x&1]
            yield x,int(sum(history)>=4)<<16,1<<16
        old=x

if __name__=='__main__':
    from freeze import freeze
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('bio_sim',type=Path)
    p.add_argument('out',type=Path)
    a=p.parse_args()
    result=freeze(a.bio_sim,a.out,PINS,evaluate,samples)
    (a.out/'manifest.json').write_text(json.dumps(result,indent=2)+'\n')
