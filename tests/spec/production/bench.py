"""3.3 V pattern vectors and sampled pad capture qualification (test-only)."""
import argparse
from bisect import bisect_right
import csv
import json
import hashlib
import os
from pathlib import Path
import random

INPUT_BITS = {"meter":4, "hold6":7, "parallel":2, "hold":9, "pulse":1, "serial":2, "tally":2}
OUTPUT_BITS = {"meter":8, "hold6":6, "parallel":9, "hold":8, "pulse":1, "serial":4, "tally":5}
HEADER = "sample_ns,publish_ns,input,output".split(",")

class Reference:
    """Board-ordered pins. In the CPU images the input bus occupies GP0 upwards."""
    def __init__(self, case):
        self.case, self.prev, self.a, self.b, self.output = case, 0, 0, 0, 0

    def step(self, x):
        old = self.output
        rising, falling = ~self.prev & x, self.prev & ~x
        if self.case == "hold":
            if rising & 1: self.output = x >> 1 & 255
        elif self.case == "hold6":
            if falling & 1: self.output = x >> 1 & 63
        elif self.case == "meter":
            if x & 8:
                self.a = self.b = 0
            elif x & 1:
                self.a = min(0xffffffff, self.a + 1)
            else:
                if self.a: self.b = self.a
                self.a = 0
            self.output = (self.b >> (8 * ((x >> 1) & 3))) & 255
        elif self.case == "serial":
            if rising & 1:
                self.a = (self.a << 1 | (x >> 1 & 1)) & 15
                self.b = (self.b + 1) % 4
                if self.b == 0: self.output = self.a
        elif self.case == "parallel":
            self.a = (self.a + (falling & 1)) & 15
            self.b = (self.b + ((falling >> 1) & 1)) & 15
            self.output = self.a | self.b << 4 | (~self.output & 256)
        elif self.case == "tally":
            self.a = 0 if x & 2 else min(31, self.a + (falling & 1))
            self.output = self.a
        elif self.case == "pulse":
            self.a += falling & 1
            self.output = int(self.a == 3)
            if self.output: self.a = 0
        self.prev = x
        return old

def stimulus(case, path, sample_ns, seed):
    # Choose times with integer arithmetic; a random transition can flip many inputs.
    mask = (1 << INPUT_BITS[case])-1
    rng = random.Random(seed)
    now = 0
    with path.open("w", newline="") as f:
        w = csv.writer(f)
        w.writerow(("time_ns","input"))
        if case == "tally":
            # Force saturation, then acknowledge together with a falling input.
            for data in [1, 0] * 36 + [1, 2, 0]:
                w.writerow((now, hex(data)))
                now += 4 * sample_ns
        for width in [8*sample_ns,4*sample_ns,2*sample_ns,sample_ns+1,sample_ns,max(1,sample_ns//2), max(1,sample_ns//4)]:
            for edge in range(96):
                data = (rng.randrange(mask+1) & ~1) | (edge & 1)
                w.writerow((now,hex(data)))
                now += width
            for _ in range(40):
                w.writerow((now,hex(rng.randrange(mask+1))))
                now += rng.randint(1, 5*width)

def verify(case, path):
    reference = Reference(case)
    previous = -1
    error_count, samples, bracket_max, intervals = 0, 0, 0, []
    first = None
    with path.open(newline="") as f:
        inp = csv.DictReader(f)
        if inp.fieldnames != HEADER: raise ValueError("Expected columns "+",".join(HEADER))
        for record in inp:
            t, pub, x, observed = (int(record[key],0) for key in HEADER)
            if t <= previous or pub < t or x < 0 or x >= 1 << INPUT_BITS[case]:
                raise ValueError("Unordered/invalid sample; split traces at each reset")
            if previous >= 0: intervals.append(t-previous)
            previous = t
            expected = reference.step(x)
            if expected != observed:
                error_count += 1
                if first is None: first = dict(sample=samples,expected=expected,observed=observed)
            bracket_max = max(bracket_max, pub-t)
            samples += 1
    if samples < 2: raise ValueError("At least two sample brackets required")
    return dict(samples=samples, mismatches=error_count, first_mismatch=first,
                observed_inter_marker_ns=[min(intervals),max(intervals)], largest_capture_bracket_ns=bracket_max,
                guaranteed_rate_hz=None)

def decode(case, path, target, aperture, settle, pwm_strobe=False):
    """Convert change-only physical GP bitmap records. Reject uncertain samples."""
    with path.open(newline="") as f:
        inp = csv.DictReader(f)
        if inp.fieldnames != ["time_ns","gpio"]:
            raise ValueError("Expected change records time_ns,gpio with GPn in bit n")
        points = [(int(r["time_ns"],0),int(r["gpio"],0)) for r in inp]
    times = [t for t,_ in points]
    if not times or times[0] < 0 or any(a>=b for a,b in zip(times,times[1:])):
        raise ValueError("Need strictly increasing capture timestamps")
    if pwm_strobe and case != "hold6": raise ValueError("Unsupported PWM strobe pin map")
    marker = 1 if pwm_strobe else 1 << 22
    offset = int(pwm_strobe)
    inputs = (1<<INPUT_BITS[case])-1
    outputs = (1<<OUTPUT_BITS[case])-1
    start = None
    rises = []
    changes = [t for (t,v),(_,prev) in zip(points[1:],points) if ((v^prev)>>offset)&inputs]
    if points[0][1]&marker: raise ValueError("Start capture with marker low before reset release")
    rows=[]
    for i, (t,v) in enumerate(points[1:],1):
        if not ((v ^ points[i-1][1]) & marker): continue
        if v & marker:
            start = t
            rises.append(t)
            if pwm_strobe:
                # Until settle has elapsed the PIO can still be acquiring data.
                end = t + settle
                left = bisect_right(changes, t-aperture-1)
                if end > times[-1] or (left < len(changes) and changes[left] <= end):
                    raise ValueError("Incomplete or ambiguous PIO strobe acquisition")
                snapshot = points[bisect_right(times,end)-1][1] >> offset
                rows.append((t,end,snapshot & inputs,(snapshot>>INPUT_BITS[case]) & outputs))
                start=None
        elif not pwm_strobe:
            if start is None: raise ValueError("Missing initial sample marker")
            left = bisect_right(changes,start-aperture-1)
            if left<len(changes) and changes[left]<=t:
                raise ValueError(f"Input changed inside aperture of sample {len(rows)} at {t} ns")
            if t+settle > times[-1]: raise ValueError("Capture ended before output settled")
            snapshot = points[bisect_right(times,t+settle)-1][1]
            rows.append((start,t,v&inputs,(snapshot>>INPUT_BITS[case])&outputs))
            start=None
    if start is not None or len(rows)<2: raise ValueError("Incomplete marker capture")
    if any(row[1]+(0 if pwm_strobe else settle)>=r for row,r in zip(rows,rises[1:])):
        raise ValueError("Output observation overlaps next sample")
    with target.open("w",newline="") as f:
        w=csv.writer(f); w.writerow(HEADER); w.writerows(rows)

if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("operation",choices=["stimulus","decode","check"])
    p.add_argument("case",choices=INPUT_BITS)
    p.add_argument("path",type=Path)
    p.add_argument("--sample-ns",type=int,default=1_000_000)
    p.add_argument("--seed",type=int,default=20261210)
    p.add_argument("--decoded",type=Path)
    p.add_argument("--aperture-ns",type=int,default=50)
    p.add_argument("--settle-ns",type=int,default=50)
    p.add_argument("--pwm-strobe",action="store_true",help="Use the hold6 PWM0A rising edge on GP0; inputs start at GP1")
    p.add_argument("--record",type=Path,help="Save a named physical test with the qualified build manifest")
    p.add_argument("--manifest",type=Path)
    p.add_argument("--instrument")
    p.add_argument("--resolution-ns",type=int)
    p.add_argument("--max-gap-ns",type=int,help="Maximum observed sample interval allowed by this test")
    args=p.parse_args()
    if args.operation=="stimulus":
        if args.sample_ns < 4: p.error("sample interval must be at least 4 ns")
        stimulus(args.case,args.path,args.sample_ns,args.seed)
    elif args.operation=="decode":
        if not args.decoded or min(args.aperture_ns,args.settle_ns)<0: p.error("Supply --decoded and nonnegative capture windows")
        decode(args.case,args.path,args.decoded,args.aperture_ns,args.settle_ns,args.pwm_strobe)
    else:
        result=verify(args.case,args.path)
        gap = result["observed_inter_marker_ns"][1]
        if args.max_gap_ns is not None and args.max_gap_ns < 1: p.error("Expected a positive gap limit")
        failed = bool(result["mismatches"]) or (args.max_gap_ns is not None and gap > args.max_gap_ns)
        if args.record:
            if not args.manifest or not args.instrument or not args.resolution_ns or args.resolution_ns<1 or not args.max_gap_ns:
                p.error("Recording requires a manifest, instrument, positive resolution and maximum gap")
            manifest = json.loads(args.manifest.read_text())
            if manifest["case"] != args.case: p.error("Wrong reference for firmware manifest")
            result.update(schema="bio2spec-bench-v1", status="FAIL" if failed else "PASS",
                          max_gap_ns=args.max_gap_ns, resolution_ns=args.resolution_ns, instrument=args.instrument,
                          manifest=os.path.relpath(args.manifest.resolve(),args.record.resolve().parent),
                          decoded_capture=os.path.relpath(args.path.resolve(),args.record.resolve().parent),
                          capture_sha256=hashlib.sha256(args.path.read_bytes()).hexdigest(),
                          firmware_sha256=manifest["firmware_sha256"], machine_sha256=manifest["machine_sha256"])
            args.record.write_text(json.dumps(result,indent=2)+"\n")
        print(json.dumps(result,indent=2))
        raise SystemExit(int(failed))
