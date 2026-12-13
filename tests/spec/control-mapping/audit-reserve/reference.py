"""Two independent request lines. Latch the last single rising source (1 or 2).
A collision leaves that ID intact and latches bit 2. Acknowledge dominates and
clears ID and collision. Until acknowledge, collisions block all ID writes.
"""
import random
WIDTH={'arbiter_log':3}

def stimulus():
    rng=random.Random(17593)
    return [0,3,0,1,4,1,0,2,0,3,0,2,7,3,0]+[rng.randrange(8) for _ in range(233)]

def outputs(name):
    assert name=='arbiter_log'
    old=ident=error=0
    for v in stimulus():
        requests=(v & ~old) & 3
        if v & 4:
            ident=error=0
        elif requests==3:
            error=4
        elif not error and requests:
            ident=requests
        yield ident|error
        old=v
