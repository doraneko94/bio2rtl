"""Compare the unchanged 36-input startup fixtures and isolated repairs under their original host."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tarfile

HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parents[1]/'spec/selection'))
from quantum import module, repair

def prepare(cohort, cli, bio_sim, objects):
    suites = {'development':'decomposition', 'held-out':'cover/independent',
              'independent':'circuits/independent'}
    # Restore the exact published bytes. Use the existing independent C stimulus,
    # host transaction, loader and pin comparison for all 36 originals.
    with tarfile.open('docs/baseline/bio2spec-cover-evidence.tar.xz') as archive:
        for group in suites:
            for num in range(1,13):
                for filename in ['program.dis','program.bin']:
                    member=f'{group}/{num}/{filename}'
                    out=cohort/member
                    out.parent.mkdir(parents=True,exist_ok=True)
                    out.write_bytes(archive.extractfile(member).read())
        for member in archive.getnames():
            if member.startswith('probes/') and member.endswith('/result.json'):
                out=cohort/member
                out.parent.mkdir(parents=True,exist_ok=True)
                out.write_bytes(archive.extractfile(member).read())
    for group,suite in suites.items():
        subprocess.run([sys.executable,'tests/spec/decomposition/cohort_rtl.py',cli,cohort/group,
                        bio_sim,objects,'--suite',HERE.parents[1]/'spec'/suite],check=True)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for k in ['bio_sim','cohort','replay','out']:
        p.add_argument(k,type=Path)
    p.add_argument('--prepare',nargs=2,metavar=('BIO2RTL','VERILATOR_OBJECTS'),type=Path)
    a=p.parse_args()
    if a.prepare:
        prepare(a.cohort,a.prepare[0],a.bio_sim,a.prepare[1])
    sw=a.bio_sim.resolve()/'sw'
    sys.path.insert(0,str(sw))
    checker=module('scanner',sw/'bio_errata_check.py')
    patcher=module('patcher',sw/'clang2rustasm.py')
    records=[]
    for case in sorted((a.cohort/'probes').iterdir()):
        if not (case/'result.json').exists():
            continue
        suite,num=case.name.rsplit('-',1)
        src=a.cohort/suite/num
        original=(src/'program.bin').read_bytes()
        bank=(src/'imem.bin').read_bytes()
        assert bank.startswith(original)
        found=checker.scan_linked_code(original,len(original))
        for variant in ['original','repaired']:
            dst=a.out/case.name/variant
            dst.mkdir(parents=True,exist_ok=True)
            code=original
            if variant=='repaired':
                # An unconditional local JAL x0 can be replaced by a same-size
                # always-taken branch, keeping byte addresses and all registers.
                jump=[pc for pc,w,_ in found if w & 4095 == 0x06f]
                if jump:
                    code=bytearray(original)
                    for pc in jump:
                        w=int.from_bytes(code[pc:pc+4],'little')
                        delta=((w>>31)*-(1<<20)) + (((w>>12)&255)<<12) + (((w>>20)&1)<<11) + (((w>>21)&1023)<<1)
                        assert -4096<=delta<=4094 and delta%2==0
                        beq=0x63 | ((delta>>12&1)<<31) | ((delta>>5&63)<<25) | ((delta>>1&15)<<8) | ((delta>>11&1)<<7)
                        code[pc:pc+4]=beq.to_bytes(4,'little')
                    code=bytes(code)
                else:
                    code=repair(dst,src/'program.bin',found,patcher)
            image=dst/'imem.bin'
            image.write_bytes(code+bank[len(code):])
            assert len(image.read_bytes())==len(bank)
            (dst/'text.bin').write_bytes(code)
            listing=subprocess.check_output(['riscv64-linux-gnu-objdump','-D','-b','binary',
                                           '-m','riscv:rv32','-M','numeric,no-aliases','text.bin'],cwd=dst,text=True)
            (dst/'text.dis').write_text(listing)
            issues=checker.scan_linked_code(code,len(code))
            if variant=='repaired' and issues: raise ValueError(issues)
            check=subprocess.run([a.replay,image,dst/'pins.json',src/'rtl-reference.so'],
                                 capture_output=True,text=True)
            if check.returncode and 'pin mismatch at half-clock' not in check.stderr:
                raise RuntimeError(check.stderr)
            records.append(dict(case=case.name,variant=variant,program_sha256=hashlib.sha256(code).hexdigest(),
                                bank_sha256=hashlib.sha256(image.read_bytes()).hexdigest(),
                                bytes=len(code),post_link_issues=issues,Q=256,
                                pins='FAIL' if check.returncode else 'PASS',difference=check.stderr.strip()))
    if len(records)!=12:
        raise ValueError('expected six frozen failures and six repaired comparisons')
    (a.out/'summary.json').write_text(json.dumps(records,indent=2)+'\n')

if __name__=='__main__':
    main()
