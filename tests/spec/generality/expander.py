"""Rebuild the public expander with a different register map, ID and address."""
from pathlib import Path
import argparse
import json
from evaluate import ROOT, compile_bio, analyze

p=argparse.ArgumentParser()
p.add_argument("cli",type=Path)
p.add_argument("out",type=Path)
p.add_argument("bio_sim",type=Path)
args=p.parse_args()
folder=args.out.resolve()
folder.mkdir(parents=True,exist_ok=True)
source=(ROOT/"examples/i2c_gpio_2bit/bio_sim/main.c").read_text()
for old,new in [("I2C_ADDRESS 0x42","I2C_ADDRESS 0x24"),("REG_DIR   0x00","REG_DIR   0x01"),
                ("REG_OUT   0x01","REG_OUT   0x00"),("value = 0x20;","value = 0x3c;")]:
    assert source.count(old)==1
    source=source.replace(old,new)
(folder/"expander.c").write_text(source)
compile_bio(folder/"expander.c",folder,["-I"+str(args.bio_sim.resolve()/"sw/include")])
r,_,row=analyze(args.cli.resolve(),folder)
print(row)
(folder/"evaluation.json").write_text(json.dumps(row,indent=2)+"\n")

# Run the maintained BIO-specific code-generation and errata pass in an
# isolated directory. Keep the raw RV32 result as a separate observation.
import os
import shutil
from evaluate import run
sw=args.bio_sim.resolve()/"sw"
official=folder/"toolchain"
project=official/"target_io"
project.mkdir(parents=True,exist_ok=True)
for file in ["build.zig","bio_errata_check.py","clang2rustasm.py","map_regs.py"]:
    shutil.copyfile(sw/file,official/file)
shutil.copytree(sw/"include",official/"include",dirs_exist_ok=True)
(project/"main.c").write_text(source)
zig=os.environ.get("ZIG") or shutil.which("zig") or "python-zig"
with (official/"toolchain.log").open("w") as log:
    run([zig,"build","-Dmodule=target_io"],official,stdout=log,stderr=log)
for ext in ["dis","bin"]:
    shutil.copyfile(project/("target_io."+ext),project/("program."+ext))
report,_,result=analyze(args.cli.resolve(),project)
print("bio-sim toolchain",result)
(project/"evaluation.json").write_text(json.dumps(result,indent=2)+"\n")
# A recognized result must match the changed program. An unsupported result
# must retain the concrete obstruction and cannot yield a complete design.
for observation, evidence, limitation in [(row, r, "phantom_fifo_read"),
        (result, report, "non-constant GPIO effect")]:
    if "i2c_target" in observation["features"]:
        props=next(f["evidence"]["properties"] for f in evidence["functions"]["features"].values()
                   if f["kind"]=="i2c_target")
        assert (props["address_7bit"],props["direction_register"],props["output_register"])==(0x24,1,0)
    else:
        assert any(limitation in s for s in observation["residual"]),observation
        assert not observation["conditional"]
