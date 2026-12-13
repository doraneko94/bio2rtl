"""External pin specification. One input word per Quantum, output (DATA, OE) at end of transfer."""
import hashlib
import random
import struct

# Input pad count, first output pad, output width. Handshake BUS is pad 4.
PINS = {
    "programmable_reload_timer": (10, 16, 9),
    "serial_limit_alarm": (13, 16, 1),
    "signed_hysteresis": (10, 16, 1),
    "majority_history_5": (3, 16, 1),
    "dual_pulse_timestamp": (4, 16, 13),
    "serial_crc16": (4, 16, 16),
    "wide_signed_accumulator": (14, 16, 9),
    "variable_shift_engine": (22, 24, 8),
    "open_drain_handshake": (5, 16, 1),
    "dual_lane_nonlinear_filter": (10, 16, 16),
    "dual_lane_nonlinear_filter_long": (10, 16, 16),
}
MASK32 = 2**32 - 1

def signed(n, bits):
    return (n % (1 << bits) ^ (1 << (bits-1))) - (1 << (bits-1))

def lane(state, nibble, mode, lane_index, rounds):
    delta = max(-3, min(5, signed(nibble, 4)))
    state = (state + (-delta if mode else delta)) & MASK32
    for _ in range(rounds):
        mixed = state ^ (signed(state, 32) >> 3)
        state = (5 * mixed + (11, 17)[lane_index]) & MASK32
    return state

def samples(name, seed=20261213):
    rng = random.Random(seed)
    input_bits = PINS[name][0]
    def pulse(data, clock):
        return (data, data | clock, data)

    if name == "programmable_reload_timer":
        yield 512
        for preset in (0,1,254,255):
            for i in range(258):
                yield from pulse(preset if i >= 200 else 127, 256)
    elif name == "serial_limit_alarm":
        for threshold in range(256):
            for bit in range(7,-1,-1):
                # SAMPLE while shifting uses the last committed value.
                yield from pulse(((threshold >> bit) & 1) | (threshold << 5) | 8, 2)
            yield 0
            yield 4
            for measurement in range(256):
                yield measurement << 5
                yield (measurement << 5) | 8
    elif name == "signed_hysteresis":
        for old in (0,1):
            for value in range(256):
                yield from pulse(127 if old else 128, 256)
                yield from pulse(value, 256)
    elif name == "majority_history_5":
        for pattern in range(32):
            yield 4
            for shift in range(4,-1,-1):
                yield from pulse((pattern >> shift) & 1,2)
    elif name == "dual_pulse_timestamp":
        yield 8
        for i in range(8200):
            yield int(4091 <= i < 4104 or 4120 <= i < 8194) | (2 if 4091 <= i < 4120 else 0) | ((i % 2)*4)
    elif name == "serial_crc16":
        for frame in (b'123456789', bytes(12), bytes([255]*12), bytes([0xaa,0x55]), rng.randbytes(37)):
            yield 4
            for byte in frame:
                for bit in range(7,-1,-1):
                    yield from pulse((byte >> bit) & 1, 2)
            yield 8
    elif name == "wide_signed_accumulator":
        for value, step in [(0xffffffff,1),(0,255),(2**64-1,1),(2**63-1,1),(2**63,255)]:
            yield 8192
            for byte in value.to_bytes(8,'big'):
                yield from pulse(byte | 256,512)
            yield from pulse(step,512)
            yield from (page << 10 for page in range(8))
    elif name == "variable_shift_engine":
        for mode in range(1,4):
            for shift in (0,1,15,16,31,32,33,63,128,255):
                for byte in bytes.fromhex('815aa573'):
                    yield from pulse(byte,1<<20)
                yield from pulse((mode<<16)|(shift<<8),1<<20)
                yield from (page << 18 for page in range(4))
    elif name == "open_drain_handshake":
        # Bit 4 models a released external pull-up (1) or an external low (0).
        for data in (0,2):
            for peer in (0,16):
                yield from [8,0,1|data|peer,1|peer,*([1|peer]*15),5|peer,5|peer,1,0,1|data,8,0]
    else:
        yield 512
        for value in range(256):
            yield value
            yield value | 256
    for _ in range(257):
        yield rng.getrandbits(input_bits)

def evaluate(name, pins):
    """The bench resolves BUS from the external peer and the previous output enable."""
    old = q = output = receive = setting = valid = phase = 0
    history = [0]*5
    start = [None,None]
    widths = [0,0]
    states = [0,0]
    crc = 0xffff
    driving = False
    _, first, width = PINS[name]
    for external in pins:
        x = external & ~16 if name == 'open_drain_handshake' and driving else external
        rising = x & ~old
        if name == 'programmable_reload_timer':
            if x & 512: q=0
            elif rising & 256: q = (x & 255) if q == 255 else q+1
            output = q | ((q == 255) << 8)
        elif name == 'serial_limit_alarm':
            if x & 16: output=0
            elif rising & 8: output=int(((x>>5)&255) > setting)
            if rising & 4: setting=receive
            if rising & 2: receive=(receive*2+(x&1))%256
        elif name == 'signed_hysteresis':
            v = signed(x,8)
            if x & 512: output=0
            elif rising & 256:
                if v>=24: output=1
                elif v<=-32: output=0
        elif name == 'majority_history_5':
            if x & 4: history = [0]*5
            elif rising & 2: history = history[1:] + [x&1]
            output = int(sum(history)>=3)
        elif name == 'dual_pulse_timestamp':
            if x & 8:
                q=valid=0
                start=[None,None]
                widths=[0,0]
            else:
                for i in range(2):
                    if rising & (1<<i): start[i]=q
                    elif old & ~x & (1<<i) and start[i] is not None:
                        widths[i]=(q-start[i])%4096
                        valid |= 1<<i
                        start[i]=None
                q=(q+1)%4096
            i=(x>>2)&1
            output=widths[i] | (((valid>>i)&1)<<12)
        elif name == 'serial_crc16':
            if x & 4: crc=0xffff
            elif rising & 2:
                feedback=(crc>>15)^(x&1)
                crc=((crc*2)%65536) ^ (0x1021 if feedback else 0)
            if rising & 8: output=crc
        elif name == 'wide_signed_accumulator':
            if x & 8192: q=0
            elif rising & 512:
                q = (q*256+(x&255) if x&256 else q+signed(x,8)) % 2**64
            output=((q>>(8*((x>>10)&7)))&255) | ((q>>63)<<8)
        elif name == 'variable_shift_engine':
            if x & (1<<21): q=0
            elif rising & (1<<20):
                s=(x>>8)&31
                mode=(x>>16)&3
                if mode==0: q=(q*256+(x&255))&MASK32
                elif mode==1: q=q>>s
                elif mode==2: q=(signed(q,32)>>s)&MASK32
                else: q=((q<<s)|(q>>(32-s)))&MASK32
            output=(q>>(8*((x>>18)&3)))&255
        elif name == 'open_drain_handshake':
            if x&8: phase,driving,output=0,False,0
            elif phase==0 and x&1: phase,driving=1,bool(x&2)
            elif phase==1: phase,output=2,(x>>4)&1
            elif phase==2 and x&4: phase,driving=3,False
            elif phase==3 and not x&1: phase=0
        else:
            for i in range(2):
                states[i] = 0 if x&512 else lane(states[i],x>>(4*i),x&256,i,91 if name.endswith('_long') else 3)
            output=((states[0]>>9)&255) | (((states[1]>>9)&255)<<8)
        old=x
        yield x, output<<first, (((1<<width)-1)<<first)|(16 if driving else 0)

def digest(rows):
    return hashlib.sha256(b''.join(struct.pack('<III',*row) for row in rows)).hexdigest()
