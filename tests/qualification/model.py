"""Pad-level specifications. Each row represents a Quantum and carries DATA and OE."""
import hashlib
import random
import struct

PINS = {
    "reload_timer_6bit": (8,16,7),
    "variable_limit_timer_10bit": (22,22,10),
    "rolling_population_9": (3,16,5),
    "rare_escape_counter": (3,16,9),
    "latched_compare_4bit": (10,16,3),
    "serial_threshold_ge_8bit": (13,16,1),
    "dual_open_drain_exchange": (7,16,2),
    "push_pull_turnaround": (5,16,1),
    "dual_rotate_filter": (10,16,16),
    "dual_rotate_filter_long": (10,16,16),
    "port_alias_fanout": (3,16,8),
}

def samples(name, seed=20261213):
    rng = random.Random(seed)
    def pulse(word, clk):
        return (word, word | clk)
    if name == "reload_timer_6bit":
        for preset in range(64):
            yield 128
            for _ in range(64):
                yield from pulse(preset,64)
            yield 192
    elif name == "variable_limit_timer_10bit":
        for limit in [0,1,511,512,1023]:
            for preset in [0,1,510,511,512,1022,1023]:
                yield 1<<21
                yield from pulse(preset,1<<20)
                for offset in [-1,0,1]:
                    word = (limit<<10) | max(0,min(1023,preset+offset))
                    yield from pulse(word,1<<20)
    elif name == "rolling_population_9":
        for hist in range(512):
            for d in range(2):
                yield 4
                for i in range(8,-1,-1):
                    yield from pulse((hist>>i)&1,2)
                yield from pulse(d,2)
    elif name == "rare_escape_counter":
        yield 4
        for i in range(260):
            yield from pulse(2 if i==258 else 0,1)
    elif name == "latched_compare_4bit":
        for pair in range(256):
            yield pair
            yield from pulse(pair | 512,256)
    elif name == "serial_threshold_ge_8bit":
        for threshold in range(256):
            for i in range(7,-1,-1):
                yield from pulse(16 | (threshold>>i&1),2)
            yield 16
            yield 16|4|8
            for value in range(256):
                yield from pulse(16 | (value<<5),8)
    elif name == "dual_open_drain_exchange":
        for mask in range(4):
            for peer_low in range(4):
                word=(mask<<1) | ((3^peer_low)<<5)
                yield from [16,word,word|1]+[word|1]*5+[word|9,word|1,word]
    elif name == "push_pull_turnaround":
        for tx in range(2):
            for peer in range(2):
                word=tx*2+peer*16
                yield from [8,word,word|1,word^2,word,word|4,word|1,word]
    elif name.startswith("dual_rotate_filter"):
        yield 512
        yield from range(512)
    elif name == "port_alias_fanout":
        yield from [4,0,3,0,2,3,1,7,3]
    yield from (rng.randrange(1<<PINS[name][0]) for _ in range(96))

def lane(state, sample, mode, rounds, k):
    mask=0xffffffff
    delta=(sample&7)-(sample&8)
    v=(state+(-delta if mode else delta))&mask
    for _ in range(rounds):
        arithmetic=((v^(1<<31))-(1<<31))>>7
        rotated=((v<<5)|(v>>27))&mask
        v=((rotated^(arithmetic&mask))+2*v+k)&mask
    return v

def evaluate(name, words):
    _,start,width=PINS[name]
    q=hist=rx=threshold=phase=drive=tx=last=0
    lanes=[0,0]
    for x in words:
        edges=x&~last
        last=x
        fixed_oe=((1<<width)-1)<<start
        data=0
        if name == "reload_timer_6bit":
            if x&128: q=0
            elif edges&64: q=(x&63) if q==63 else q+1
            value=q+64*(q==63)
        elif name == "variable_limit_timer_10bit":
            if x&(1<<21): q=0
            elif edges&(1<<20): q=(x&1023) if q>=((x>>10)&1023) else q+1
            value=q
        elif name == "rare_escape_counter":
            if x&4: q=0
            elif edges&1:
                if q<255: q+=1
                elif q==256: q=0
                elif x&2: q=256
            value=q
        elif name == "rolling_population_9":
            if x&4: hist=0
            elif edges&2: hist=(2*hist+(x&1))%512
            population=hist.bit_count()
            value=population + 16*(population>=5)
        elif name == "latched_compare_4bit":
            a,b=x&15,(x>>4)&15
            if not x&512: q=0
            elif edges&256: q=(1 if a<b else 2 if a==b else 4)
            value=q
        elif name == "serial_threshold_ge_8bit":
            if not x&16: q=0
            elif edges&8: q=int(((x>>5)&255)>=threshold)
            if edges&4: threshold=rx
            if edges&2: rx=(2*rx+(x&1))%256
            value=q
        elif name == "dual_open_drain_exchange":
            x &= ~(drive<<5)
            if x&16: phase=drive=q=0
            elif phase==0 and x&1: phase,drive=1,(x>>1)&3
            elif phase==1: phase,q=2,(x>>5)&3
            elif phase==2 and x&8: phase,drive=3,0
            elif phase==3 and not x&1: phase=0
            fixed_oe|=drive<<5
            value=q
        elif name == "push_pull_turnaround":
            if drive: x=(x&~16)|(tx<<4)
            if x&8: phase=drive=q=tx=0
            elif phase==0 and x&1: phase,q,tx=1,(x>>4)&1,(x>>1)&1
            elif phase==1: phase,drive=2,1
            elif phase==2 and x&4: phase,drive=3,0
            elif phase==3 and not x&1: phase=0
            data=(drive*tx)<<4
            fixed_oe|=drive<<4
            value=q
        elif name.startswith("dual_rotate_filter"):
            for i,k in enumerate([17,29]):
                lanes[i]=0 if x&512 else lane(lanes[i],(x>>(4*i))&15,x&256,
                                               48 if name.endswith("_long") else 4,k)
            value=((lanes[0]>>11)&255)|(((lanes[1]>>11)&255)<<8)
        elif name == "port_alias_fanout":
            if x&4: q=0
            elif edges&2: q=x&1
            value=[0xcc,0xc3][q]
        else: raise ValueError(name)
        yield x,(value<<start)|data,fixed_oe

def digest(rows):
    return hashlib.sha256(b''.join(struct.pack('<III',*r) for r in rows)).hexdigest()
