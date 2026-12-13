"""Open-drain readback with a pull-up on 16 and a monitor output on 17.
At T-2 the bank visible at the pad still belongs to the preceding publication.
A staging write to OE between operand reads cannot change this frozen word.
"""
import json

published = 0
staged = 0x20000
samples = [(0x10000 | x) for x in [0,1,1,0,0,1,0,1] * 4]
data, oe, sense = [], [], []
for x in samples:
    resolved = x & ~published
    sense.append(resolved)
    published = staged
    staged = 0x20000 | ((x & 1) << 16)
    data.append(2 if resolved & 0x10000 else 0)
    oe.append(staged)
print(json.dumps(dict(input=samples,data=data,oe=oe,sense=sense,sense_mask=0x100ff)))
