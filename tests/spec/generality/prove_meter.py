"""Prove the emitted C update against the meter arithmetic, including saturation."""
import argparse
import json
import subprocess
from pathlib import Path

p=argparse.ArgumentParser()
p.add_argument("cbmc",type=Path)
p.add_argument("results",type=Path)
args=p.parse_args()
out=args.results.resolve()
for case,report_dir,pad in [("meter",out/"meter",16),
        ("c-meter",out/"practical/pulse_width/analysis",12)]:
    r=json.loads((report_dir/"report.json").read_text())
    feature,=r["functions"]["features"].values()
    assert feature["kind"]=="pulse_width" and feature["width"]==32
    count=feature["evidence"]["current_register"]
    last=feature["evidence"]["last_register"]
    c=next(c for c in r["allocation"]["configurations"] if c.get("implementation","").startswith("CPU sampled") and c["devices"]=={"RP2040":1})
    work=out/"meter-proofs"/case
    work.mkdir(parents=True,exist_ok=True)
    (work/"generated.c").write_bytes((report_dir/c["pico_sdk_startup_c"]).read_bytes())
    (work/"check.c").write_text(f'''#include <assert.h>
#define BIO_HOST_TEST
#include "generated.c"
extern uint32_t nondet(void);
int main(void) {{
    assert(w{count} == 0 && w{last} == 0 && bio_output() == 0);
    uint32_t before = nondet(), saved = nondet(), staged = nondet() & (255u << {pad});
    uint32_t in = nondet(), expected_count = 0, expected_last = saved;
    w{count}=before; w{last}=saved; w16=staged;
    assert(bio_output()==staged);
    if (in & 8u) expected_last=0;
    else if (in & 1u) {{
#ifdef WRAP_MUTANT
        expected_count=before+1u;
#else
        expected_count=before + (before != UINT32_MAX);
#endif
    }} else if (before) expected_last=before;
    bio_step(in);
    assert(w{count}==expected_count);
    assert(w{last}==expected_last);
    assert(bio_output()==(((expected_last >> (8u*((in>>1)&3u))) & 255u) << {pad}));
    return 0;
}}
''')
    for mutant in (False,True):
        log=work/("mutation.log" if mutant else "proof.log")
        cmd=[args.cbmc.resolve(),"check.c","--bounds-check","--pointer-check"]
        if mutant: cmd+=["-DWRAP_MUTANT","--trace"]
        with log.open("w") as handle:
            result=subprocess.run(cmd,cwd=work,stdout=handle,stderr=subprocess.STDOUT)
        expected=10 if mutant else 0
        assert result.returncode==expected,(log,result.returncode)
        assert ("VERIFICATION FAILED" if mutant else "VERIFICATION SUCCESSFUL") in log.read_text()
    print(case,"base, universal one-sample update, readout, wrap counterexample passed")

# Independently chosen inputs at every sample, including interrupted frames,
# wrap, and simultaneous data/control changes in the composed examples.
import shutil
from evaluate import HERE
cases=[("live-duty","variable_duty",4,17),
       ("serial-rx","spi_rx",7,34),
       ("encoder-duty","encoder_pwm",8,17),
       ("gated-pwm","pwm_width",10,17)]
for name,case,index,bound in cases:
    work=out/"meter-proofs"/name
    work.mkdir(parents=True,exist_ok=True)
    folder=out/"practical"/case/"analysis"
    report=json.loads((folder/"report.json").read_text())
    c=next(c for c in report["allocation"]["configurations"] if c.get("implementation","").startswith("CPU sampled"))
    shutil.copyfile(folder/c["pico_sdk_startup_c"],work/"generated.c")
    shutil.copyfile(HERE/"programs.c",work/"reference.c")
    harness="""#include <assert.h>
#define BIO_HOST_TEST
#include "generated.c"
#define HOST
#define CASE CASE_NUMBER
#include "reference.c"
extern uint32_t nondet(void);
int main(void) {
    uint32_t previous = 0;
    for (unsigned tick=0; tick<SAMPLES; ++tick) {
        uint32_t input=nondet();
        assert(bio_output()==previous);
        previous=reference_step(input);
        bio_step(input);
    }
    assert(bio_output()==previous);
}
"""
    (work/"check.c").write_text(harness.replace("CASE_NUMBER",str(index)).replace("SAMPLES",str(bound)))
    with (work/"proof.log").open("w") as log:
        subprocess.run([args.cbmc.resolve(),"check.c","--unwind",str(bound+1),"--unwinding-assertions",
                        "--bounds-check","--pointer-check"],cwd=work,stdout=log,stderr=subprocess.STDOUT,
                       check=True,timeout=300)
    print(name,bound,"independently symbolic input samples passed",flush=True)
