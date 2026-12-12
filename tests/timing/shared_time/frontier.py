"""Compare the emitted serial binding with capacity-limited ASAP schedules."""
from collections import Counter, defaultdict
import json
from pathlib import Path
import sys


def estimate(schedule, units_per_op):
    stages = schedule['stages']
    produced = {row['node'] for row in stages}
    ready, occupancy, last = {}, defaultdict(Counter), {}
    for row in stages:
        operands = row['args']
        if any(v in produced and v not in ready for v in operands):
            raise ValueError('operand is used before its producer completes')
        cycle = max((ready.get(v, 0) for v in operands), default=0)
        op = row['op']
        while units_per_op and occupancy[cycle][op] >= units_per_op:
            cycle += 1
        occupancy[cycle][op] += 1
        result = row['node']
        if result in ready:
            raise ValueError('duplicate definition')
        for operand in operands:
            if operand in ready:
                assert ready[operand] <= cycle
                last[operand] = max(last.get(operand, 0), cycle)
        ready[result] = cycle+1
    end = max(ready.values(), default=0)
    for root in schedule['roots'].values():
        if root in ready:
            last[root] = end
    delta = Counter()
    for n, start in ready.items():
        # The source remains valid until the consuming edge. A simultaneous
        # write may reuse that register only after its old value has been read.
        delta[start] += 1
        delta[last[n]+1] -= 1
    words = peak = 0
    for i in sorted(delta):
        words += delta[i]
        peak = max(peak, words)
    return dict(operator_edges=end, minimum_spacing=end+2, temporary_words=peak,
                peak_issue=max((sum(ops.values()) for ops in occupancy.values()), default=0),
                peak_units={op:max(ops[op] for ops in occupancy.values()) for op in schedule['operators']})


if __name__ == '__main__':
    plan = json.loads(Path(sys.argv[1]).read_bytes())
    print(json.dumps({n:estimate(plan,k) for n,k in [('dependency_lower_bound',0),
                    ('one_per_type',1),('two_per_type',2)]}, indent=2))
