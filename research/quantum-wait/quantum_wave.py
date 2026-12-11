"""Read core 0 from the stock fst2vcd output, sampling both sides of fclk edges."""
from collections import defaultdict
import csv
from pathlib import Path

TOP = 'TOP.bio_bdma_wrapper.'
BIO = TOP + 'bio_bdma.'
MACH = BIO + 'mach[0].'
CORE = MACH + 'core.'
REG = CORE + 'cpuregs.'
RAM = MACH + 'imem.gen_RAM_SP_1024_32.m.'
SIGNALS = {
    'fclk': TOP+'fclk', 'core_clk': CORE+'clk', 'en': BIO+'en_sync',
    'resetn': CORE+'resetn', 'quantum': BIO+'quantum', 'penable': BIO+'penable',
    'counter': MACH+'clk_divider.div_counter', 'div_reset': MACH+'clk_divider.reset', 'stall': BIO+'stall',
    'pc': CORE+'reg_pc', 'cpu_state': CORE+'cpu_state', 'launch': CORE+'launch_next_insn',
    'dbg_valid': CORE+'dbg_valid_insn', 'trap': CORE+'trap',
    'fetch': CORE+'mem_instr', 'addr': CORE+'mem_addr', 'valid': CORE+'mem_valid',
    'valid_d': BIO+'mem_valid_d', 'ready': CORE+'mem_ready', 'dead': BIO+'dead_cycle',
    'wr': REG+'quanta_wr', 'rd': REG+'quanta_rd', 'halt': REG+'quanta_halt',
    'wen': REG+'wen', 'wa': REG+'waddr', 'ren1': REG+'ren1', 'ra1': REG+'raddr1',
    'ren2': REG+'ren2', 'ra2': REG+'raddr2', 'cen': RAM+'cen', 'ram_a': RAM+'a',
    'ram_q': RAM+'q', 'fifo_wr': CORE+'regfifo_wr', 'fifo_data': CORE+'regfifo_wdata',
    'gpio_out': TOP+'gpio_out',
}
CORE0_MASK = {'en', 'quantum', 'penable', 'stall', 'valid_d', 'dead'}


def changes(lines):
    """Group simultaneous VCD changes before checking either clock."""
    wanted = {v: k for k, v in SIGNALS.items()}
    aliases = defaultdict(list)
    found = set()
    scope = []
    for line in lines:
        fields = line.split()
        if not fields:
            continue
        if fields[0] == '$scope':
            scope.append(fields[2])
        elif fields[0] == '$upscope':
            scope.pop()
        elif fields[0] == '$var':
            name = wanted.get('.'.join(scope+[fields[4]]))
            if name:
                aliases[fields[3]].append(name)
                found.add(name)
        elif fields[0] == '$enddefinitions':
            break
    if missing := SIGNALS.keys() - found:
        raise ValueError(f'Missing wave signals: {missing}')
    delta = {}
    timestamp = 0
    for raw in lines:
        line = raw.strip()
        if line.startswith('#'):
            if delta:
                yield timestamp, delta
            delta = {}
            timestamp = int(line[1:])
        elif line.startswith('b'):
            word, code = line[1:].split()
            if code in aliases:
                for key in aliases[code]:
                    delta[key] = int(word, 2) if all(c in '01' for c in word) else None
        elif line and line[0] in '01xz':
            for key in aliases.get(line[1:], ()):
                delta[key] = int(line[0]) if line[0] in '01' else None
    if delta:
        yield timestamp, delta


def sample(lines, limit):
    values = {}
    edges = []
    last_ram_a = None
    for time, delta in changes(lines):
        old = values.copy()
        values.update({k: (v & 1 if k in CORE0_MASK and v is not None else v)
                       for k, v in delta.items()})
        if old.get('fclk') != 0 or values['fclk'] != 1:
            continue
        previous_ram_a = last_ram_a
        if old.get('cen') == 0:
            last_ram_a = old['ram_a']
        if not old['en']:
            if edges:
                raise ValueError('Unexpected core disable')
            continue
        pre = dict(old, cycle=len(edges), ps=time, last_ram_a=previous_ram_a,
                   core_rise=int(old['core_clk']==0 and values['core_clk']==1))
        edges.append(pre)
        if len(edges) == limit:
            break
    if len(edges) != limit:
        raise ValueError('Trace ended before observation budget')
    return edges


def measure(edges):
    pulses = [r['cycle'] for r in edges if r['quantum']]
    quantum_steps = sorted(set(b-a for a,b in zip(pulses, pulses[1:])))
    writes, releases, starts = [], [], []
    waits = []
    pending = None
    for row in edges:
        n = row['cycle']
        if row['halt'] and (n == 0 or not edges[n-1]['halt'] or
                            (row['wr'], row['rd'], row['pc']) !=
                            (edges[n-1]['wr'], edges[n-1]['rd'], edges[n-1]['pc'])):
            starts.append(n)
        if row['wr'] and pending is None:
            pending = n
        if row['core_rise'] and row['resetn']:
            if row['fifo_wr'] & 1:
                writes.append([n,row['fifo_data']])
            if row['halt']:
                releases.append(n)
                if row['wr']:
                    assert pending is not None
                    waits.append([pending,n])
                    pending = None
    grant_rows = [edges[n] for n in releases]
    fetch_miss = next((r['cycle'] for r in grant_rows if r['rd'] and r['valid']
                       and r['fetch'] and not r['ready']), None)
    # Compare two full, successive divider periods at the same sampled phase.
    # Only the recorded control/datapath projection is claimed to repeat.
    keys = tuple(k for k in edges[0] if k not in ('cycle','ps'))
    repeats = None
    read_grants = [r['cycle'] for r in grant_rows if r['rd'] and r['fetch'] and r['valid']]
    for a,b,c in zip(read_grants,read_grants[1:],read_grants[2:]):
        if b-a==c-b and all(all(x[k]==y[k] for k in keys)
                            for x,y in zip(edges[a:b],edges[b:c])):
            repeats=[a,b,c]
            break
    episodes = []
    for row in edges:
        if row['rd'] and (not episodes or episodes[-1][2] is not None):
            episodes.append([row['cycle'], None, None])
        if episodes and episodes[-1][2] is None:
            if row['rd'] and row['core_rise'] and episodes[-1][1] is None:
                episodes[-1][1] = row['cycle']
            if not row['rd']:
                episodes[-1][2] = row['cycle']
    return {
        'read_windows':episodes,
        'first_read_fetch_miss':fetch_miss, 'repeated_projection':repeats,
        'fclk_edges':len(edges), 'quantum_pulses':len(pulses),
        'pulse_spacings':quantum_steps, 'first_quantum':pulses[0] if pulses else None,
        'retired':sum(r['core_rise'] and r['resetn'] and r['dbg_valid']
                      and (r['launch'] or r['trap']) for r in edges),
        'gpio_changes':sum(a['gpio_out']!=b['gpio_out'] for a,b in zip(edges,edges[1:])),
        'fifo_writes':writes, 'write_windows':waits,
        'unfinished_write_start':pending, 'wait_assertions':starts, 'grant_edges':releases,
        'all_grants_on_quantum':all(r['quantum'] for r in grant_rows),
        'last_pc':edges[-1]['pc'], 'last_fetch_address':edges[-1]['addr'],
        'read_grants_ready_dead':[[r['cycle'],r['pc'],r['addr'],r['valid'],r['ready'],r['dead']]
                                  for r in grant_rows if r['rd']],
    }


def save_excerpt(path, edges, centers):
    selected = {i for c in centers for i in range(max(0,c-2),min(len(edges),c+4))}
    with Path(path).open('w') as f:
        writer = csv.DictWriter(f, ['cycle','ps','core_rise',*SIGNALS,'last_ram_a'], lineterminator='\n')
        writer.writeheader()
        writer.writerows(edges[i] for i in sorted(selected))

def save_vcd(path, lines, start, end):
    """Lossless projection of original half-step timestamp changes in a continuous window."""
    values = {}
    codes = {k:f'v{i}' for i,k in enumerate(SIGNALS)}
    words = {'pc':32, 'addr':32, 'cpu_state':8, 'counter':24, 'wa':6, 'ra1':6, 'ra2':6,
             'ram_a':10, 'ram_q':32, 'fifo_wr':4, 'fifo_data':32, 'gpio_out':32}
    with Path(path).open('w') as f:
        f.write('$timescale 1ps $end\n$scope module core0 $end\n')
        for k,code in codes.items():
            f.write(f'$var wire {words.get(k,1)} {code} {k} $end\n')
        f.write('$upscope $end\n$enddefinitions $end\n')
        started = False
        for time,delta in changes(lines):
            if time > end:
                break
            delta = {k: (v&1 if v is not None and k in CORE0_MASK else v) for k,v in delta.items()}
            if time < start:
                values.update(delta)
                continue
            changed = {k:v for k,v in delta.items() if v!=values.get(k)}
            values.update(delta)
            if not started:
                changed = values
                started = True
            if changed:
                f.write(f'#{time}\n')
                for k,v in sorted(changed.items()):
                    bits = 'x' if v is None else format(v,'b')
                    f.write(f'b{bits} {codes[k]}\n')
