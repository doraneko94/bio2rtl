"""Replay unchanged listings, post-link checked repairs and a deliberate x20 read on the pinned BIO RTL."""
import argparse
import ctypes
from hashlib import sha256
import importlib.util
import json
import os
from pathlib import Path
import re
import subprocess
import sys

def run(*args, **kwargs):
    return subprocess.run(args, check=True, **kwargs)

def text(*args):
    return subprocess.check_output(args, text=True)

def module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    obj = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(obj)
    return obj

def assemble(directory, assembly):
    (directory/'program.S').write_text(assembly)
    pre = 'riscv64-linux-gnu-'
    run(pre+'as','-march=rv32i','-mabi=ilp32','program.S','-o','unit.o',cwd=directory)
    run(pre+'ld','--no-relax','-m','elf32lriscv','-Ttext=0','-e','_start','unit.o','-o','program.elf',cwd=directory)
    run(pre+'objcopy','-O','binary','-j','.text','program.elf','code.bin',cwd=directory)
    (directory/'program.dis').write_text(subprocess.check_output([pre+'objdump','-d','-M','numeric,no-aliases','program.elf'],cwd=directory,text=True))
    return (directory/'code.bin').read_bytes()

def repair(directory, raw, issues, patcher):
    # Re-link all PC-relative branch and jump destinations after expanding immediate operands.
    listing=text('riscv64-linux-gnu-objdump','-D','-b','binary','-m','riscv:rv32','-M','numeric,no-aliases',raw)
    rows=[]
    for line in listing.splitlines():
        m=re.match(r'\s*([0-9a-f]+):\s+([0-9a-f]{8})\s+(\w+)\s+(.*)',line)
        if not m: continue
        pc,word,op,operands=m.groups()
        rows.append((int(pc,16),int(word,16),op,operands.split('#')[0].strip()))
    assert len(rows)*4==raw.stat().st_size
    bad={i[0] for i in issues}
    code=['.text','.option norvc','.global _start','_start:']
    for pc,word,op,args in rows:
        code.append(f'old_{pc}:')
        if pc in bad:
            seq,n=patcher.apply_errata_patches([(op+' '+args,None)])
            assert n==1
            code.extend(instr for instr,_ in seq if instr)
        elif (word&127) in (0x63,0x6f):
            base,addr=args.rsplit(',',1)
            code.append(f'{op} {base},old_{int(addr,16)}')
        else:
            code.append(f'{op} {args}')
    return assemble(directory,'\n'.join(code)+'\n')

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ('upstream','cohort','replay','cli','output'): p.add_argument(arg,type=Path)
    a=p.parse_args()
    upstream,cohort,replay,cli,out=[getattr(a,n).resolve() for n in ('upstream','cohort','replay','cli','output')]
    out.mkdir(parents=True,exist_ok=True)
    sw=upstream/'sw';sys.path.insert(0,str(sw))
    checker=module('main_check',sw/'bio_errata_check.py')
    patcher=module('main_patch',sw/'clang2rustasm.py')
    file=out/'pr9-checker.py'
    file.write_text(text('git','-C',upstream,'show','pr9:sw/bio_errata_check.py'))
    other=module('pr9_check',file)
    pr_tool=out/'pr9-patcher.py'
    pr_tool.write_text(text('git','-C',upstream,'show','pr9:sw/clang2rustasm.py'))
    pending_patcher=module('pr9_patch',pr_tool)
    records=[]
    for suite,n in [('development',5),('held-out',2),('held-out',4),('independent',7),('explicit',0)]:
        name=f'{suite}-{n}'
        for variant in (['legitimate','write_only_control'] if suite=='explicit' else ['original','repaired','pr9_repaired']):
            folder=out/name/variant;folder.mkdir(parents=True,exist_ok=True)
            if suite=='explicit':
                assembly=(Path(__file__).parent/'explicit_wait.S').read_text()
                if variant=='write_only_control': assembly=assembly.replace('addi x7,x20,0','addi x7,x0,0')
                code=assemble(folder,assembly)
                f=folder/'oracle.so'
                run('cc','-shared','-fPIC','-x','c','-','-o',f,input=b'const unsigned boot_probe_sample_pc=16,reference_mask=4096; unsigned reference_step(unsigned x){return (x&1)<<12;}')
                padding=b'\x01\xa0'*((4096-len(code))//2)
            else:
                case=cohort/suite/str(n);raw=case/'program.bin';original=raw.read_bytes()
                imem=(case/'imem.bin').read_bytes();assert imem.startswith(original)
                f=cohort/'probes'/name/'reference.so'
                if variant=='original':
                    code=original;(folder/'program.dis').write_bytes((case/'program.dis').read_bytes())
                else:
                    active,fix=(other,pending_patcher) if variant=="pr9_repaired" else (checker,patcher)
                    code=repair(folder,raw,active.scan_linked_code(original,len(original)),fix)
                    pc=ctypes.c_uint.in_dll(ctypes.CDLL(str(f)), 'boot_probe_sample_pc').value
                    symbols={line.split()[2]:int(line.split()[0],16) for line in text('riscv64-linux-gnu-nm',folder/'program.elf').splitlines() if len(line.split())==3}
                    relocated=symbols[f'old_{pc}']
                    assert code[relocated:relocated+4]==original[pc:pc+4]
                    if relocated!=pc:
                        shim=folder/'observer.so'
                        run('cc','-shared','-fPIC','-x','c','-','-x','none','-Wl,--no-as-needed',f,'-o',shim,input=f'const unsigned boot_probe_sample_pc={relocated};'.encode())
                        f=shim
                padding=imem[len(code):];assert imem[len(original):]==b'\x01\xa0'*((len(imem)-len(original))//2)
            image=folder/'imem.bin';image.write_bytes(code+padding)
            checks={k:c.scan_linked_code(code,len(code)) for k,c in [('main',checker),('pr9',other)]}
            assert bool(checks['main'])==(variant=='original')
            run(cli,'spec',folder/'program.dis','-o',folder/'spec',stdout=subprocess.DEVNULL)
            report=json.loads((folder/'spec/report.json').read_bytes())
            # Use the compiler's instruction model for an independent retirement/control-flow analysis.
            record=dict(case=name,variant=variant,sha256=sha256(code).hexdigest(),checks=checks,
                        bytes=len(code),source_model=report['functions']['model'],source_waits=(report['functions']['evidence'] or {}).get('sample_entry_reachability'),
                        timing=report['instruction_timing'].get('status') if report.get('instruction_timing') else None,traces={})
            for q in (255,256,257):
                path=folder/f'q{q}.json'
                run(replay,image,path,f,env={**os.environ,'BIO_PROBE_QUANTUM':str(q)},stdout=subprocess.DEVNULL)
                row=json.loads(path.read_bytes())
                if q==256:
                    record['q256_requested_pc_address_ready_dead']=row['requested_pre_core_edge_pc_address_ready_dead']
                    record['q256_pc_prefix']=row['pc_transitions_prefix'][:10]
                record['traces'][q]={k:v for k,v in row.items() if isinstance(v,(int,float)) and k not in ('reference_hz',)}
            if suite!='explicit':
                checked=folder/'strict.json'
                result=subprocess.run([replay,image,checked,case/'rtl-reference.so'],text=True,capture_output=True)
                record['independent_pads_q256']=json.loads(checked.read_bytes()) if result.returncode==0 else {'status':'FAIL','difference':result.stderr.strip()}
            records.append(record)
            print(name,variant,[v['visits'] for v in record['traces'].values()],flush=True)
    (out/'study.json').write_text(json.dumps(records,indent=2)+'\n')

if __name__=='__main__':main()
