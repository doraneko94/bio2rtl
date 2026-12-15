"""Drive the same settled level sequence into the official BIO, board RTL and IC pin models."""
import argparse
import csv
import json
import os
from pathlib import Path
import re
import subprocess

HERE = Path(__file__).resolve().parent
DATA = [16, 17, 18, 19, 23, 24, 26, 27]
MASK = sum(1 << b for b in DATA)


def sequence():
    rows = []
    level = [1, 0, 0]
    def change(index, v):
        level[index] = v
        rows.append(tuple(level))
    def count(n):
        for _ in range(n):
            change(0, 0)
            change(0, 1)
    def pulse(index):
        change(index, 1)
        change(index, 0)
    pulse(2)
    count(6)
    pulse(1)
    count(3)
    pulse(1)
    count(1)
    pulse(2)  # saved nine and running ten
    # Capture each single-bit value to detect swaps anywhere on the eight
    # data lanes. FF and 00 alone cannot expose an exchange of two high bits.
    for value in range(1, 256):
        count(1)
        if value & (value - 1) == 0:
            pulse(1)
    pulse(1)
    count(1)
    pulse(1)
    pulse(1)
    change(2, 1)
    change(0, 0)
    change(1, 1)
    change(2, 0)  # non-idle levels held through reset release
    change(0, 1)
    change(1, 0)
    pulse(1)
    count(1)
    pulse(1)
    prev = (1, 0, 0)
    q = saved = 0
    for c, h, rst in rows:
        if rst:
            q = saved = 0
        else:
            if prev[0] and not c:
                q = (q + 1) % 256
            if not prev[1] and h:
                saved = q
        yield c, h, rst, saved
        prev = (c, h, rst)


def bio(sim, out, rows, q):
    # Four 50 us sample intervals per row, at the specified integer divider.
    start, dwell = 4 * q, 4 * q
    events = []
    for i, row in enumerate(rows):
        for pin, value in enumerate(row[:3], 1):
            if i == 0 or rows[i-1][pin-1] != value:
                events.append(dict(cycle=start+i*dwell, pin=pin, value=value))
    commands = [dict(cmd='load', core=0, bin=str(HERE/'program.bin')),
                dict(cmd='clock', core=0, style='fixed', div_int=q, div_frac=0),
                dict(cmd='poke', name='sfr_config', value=0),
                dict(cmd='monitor', signal='gpio_out'), dict(cmd='monitor', signal='gpio_dir'),
                dict(cmd='inject', events=events), dict(cmd='start', cores=[0]),
                dict(cmd='run', cycles=start+(len(rows)+1)*dwell)]
    config = out/f'apb-Q{q}.json'
    config.write_text(json.dumps(dict(fclk_mhz=q*0.02, commands=commands)))
    proc = subprocess.run([sim, config], cwd=out, capture_output=True, text=True, timeout=600, check=True)
    assert '[selftest]' in proc.stdout and '-> PASS' in proc.stdout and 'core0 trap' not in proc.stdout
    monitors = re.findall(r'\[mon\] cyc=(\d+) .*? (gpio_out|gpio_dir): 0x\w+ -> 0x(\w+)',proc.stdout)
    assert monitors
    pins = dict(gpio_out=0, gpio_dir=0)
    cursor = 0
    for i, (*_, want) in enumerate(rows):
        while cursor < len(monitors) and int(monitors[cursor][0]) < start+(i+1)*dwell:
            _, signal, value = monitors[cursor]
            pins[signal] = int(value,16)
            cursor += 1
        actual = sum(((pins['gpio_out'] >> p) & 1) << j for j,p in enumerate(DATA))
        assert (actual,pins['gpio_dir']) == (want,MASK), ('BIO',i,actual,want,pins)


def circuit_test(out, rows, config, iverilog, vvp):
    # Pin names and D/Q chip order below come independently from the TI pin tables.
    # Connect the model solely via the mapper's numbered terminals.
    net = {'3V3':"1'b1",'GND':"1'b0",'NC':''}
    net.update({f'GPIO{p}':v for p,v in zip([1,2,3],['c','h','r'])})
    for i,p in enumerate(DATA):
        net[f'GPIO{p}']=f'physical[{i}]'
    # Pin count, VCC and ground from the package drawing. HDL logic alone
    # cannot detect an open supply pin.
    chips = {'SN74HC393N':(14,14,7), 'SN74HC273N':(20,20,10), 'SN74HC04N':(14,14,7)}
    wires, instances = set(), []
    for i, part in enumerate(config['assignments']):
        kind, pins = part['device'], part['pins']
        count, vcc, ground = chips[kind]
        assert set(map(int,pins)) == set(range(1,count+1))
        assert pins[str(vcc)] == '3V3' and pins[str(ground)] == 'GND'
        if kind == 'SN74HC04N':
            assert all(pins[str(j)] == 'GND' for j in (3,5,9,11,13))
            assert all(pins[str(j)] == 'NC' for j in (4,6,8,10,12))
        args=[]
        for j in range(1,count+1):
            name=pins[str(j)]
            if name not in net:
                if not re.fullmatch(r'[A-Za-z_]\w*',name):
                    raise ValueError(name)
                wires.add(name)
            args.append(net.get(name,name))
        instances.append(f'{kind} u{i}('+','.join(args)+');')
    tb = """`timescale 1ns/1ps
module tb;
reg clk=0,c=1,h=0,r=0; always #20 clk=!clk;
wire [7:0] led,physical;
counter fpga(.clk(clk),.COUNT(c),.CAPTURE(h),.RESET(r),.led(led));

initial begin
    repeat(5000) @(negedge clk);
"""
    for i,(c,h,r,want) in enumerate(rows):
        tb+=f"    {{c,h,r}}=3'b{c}{h}{r}; repeat(5000) @(negedge clk); if (led!==8'd{want} || physical!==8'd{want}) $fatal(1,\"row {i} fpga=%h IC=%h\",led,physical);\n"
    tb+='    $display("PASS"); $finish; end\n'
    tb+='wire '+','.join(sorted(wires))+';\n' if wires else ''
    tb+='\n'.join(instances)+'\nendmodule\n'
    (out/'tb.sv').write_text(tb)
    cmd = [iverilog]
    if os.environ.get('IVERILOG_BASE'):
        cmd+=['-B',os.environ['IVERILOG_BASE']]
    subprocess.run([*cmd,'-g2012','-s','tb','-o','test.vvp','tb.sv',HERE/'ic_models.sv',
                    out/'core.sv'],cwd=out,check=True)
    result=subprocess.check_output([vvp,'test.vvp'],cwd=out,text=True,timeout=90)
    assert 'PASS' in result


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('fpga',type=Path,help='output directory of fpga/build.sh')
    p.add_argument('sim',type=Path,help='official bio-sim build/bio_sim')
    args=p.parse_args()
    out=args.fpga.resolve()
    report=json.loads((out/'spec/report.json').read_text())
    cfg, = [c for c in report['allocation']['configurations']
            if c.get('implementation')=='Edge-clocked counter with parallel capture']
    rows=list(sequence())
    with (out/'sequence.csv').open('w') as f:
        wr=csv.writer(f, lineterminator='\n');wr.writerow(['COUNT','CAPTURE','RESET','DATA']);wr.writerows(rows)
    bio(args.sim.resolve(), out, rows,256)
    bio(args.sim.resolve(), out, rows,17500)
    circuit_test(out,rows,cfg,os.environ.get('IVERILOG','iverilog'),os.environ.get('VVP','vvp'))
    print(f'{len(rows)} settled observations matched across official BIO, ULX3S wrapper and numbered ICs')
