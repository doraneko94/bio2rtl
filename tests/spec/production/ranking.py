"""Change only the host clock of the existing variable-duty image."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("cli", type=Path)
p.add_argument("listing", type=Path)
p.add_argument("packs", type=Path)
p.add_argument("out", type=Path)
a = p.parse_args()
cli = a.cli.resolve()
rows = []
for rate, first in [(10_000,"AVR32DA28"), (40_000,"STM32G031K8"), (200_000,"RP2040")]:
    d = a.out.resolve()/str(rate)
    d.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(a.listing,d/"kernel.dis")
    shutil.copyfile(a.listing.with_suffix(".bin"),d/"kernel.bin")
    # Require agreement with the compiled firmware before attaching the clock.
    subprocess.run([cli, "prepare-imem","kernel.dis","--firmware","kernel.bin","--core","0",
                    "--layout","full-bank","--out","imem.bin"], cwd=d,check=True,stdout=subprocess.DEVNULL)
    host={"fclk_mhz":80,"commands":[{"cmd":"load","core":0,"bin":"kernel.bin"},
          {"cmd":"io_config","snap_inputs":0,"snap_outputs":0},
          {"cmd":"clock","core":0,"style":"fixed","div_int":80_000_000//rate},{"cmd":"start","cores":[0]}]}
    (d/"experiment.jsonc").write_text(json.dumps(host))
    subprocess.run([cli,"spec","kernel.dis","--pico-service","--port-packs",a.packs.resolve(),"-o","analysis"],cwd=d,check=True)
    r=json.loads((d/"analysis/report.json").read_bytes())
    assert r["clock"]["host_files"]==["experiment.jsonc"]
    assert r["machine_sha256"]==hashlib.sha256((d/"kernel.bin").read_bytes()).hexdigest()
    choices=r["allocation"]["prototype_choices"]
    assert choices[0]["devices"]=={first:1},(rate,choices[0]["devices"],choices[0]["selection_basis"])
    assert choices[0]["selection_basis"]=="Source sample throughput covered"
    selected = r["allocation"]["frequency_selection"]["configured_source"]
    cheapest, = selected["cheapest_complete_bom"]
    assert [choices[i]["devices"] for i in cheapest["choices"]] == [{first:1}]
    rows.append(dict(machine_sha256=r["machine_sha256"],test_host_rate_hz=rate,
                     first_prototype=first,source_clock=r["clock"],conditional_sample_hz=choices[0]["modeled_sample_ceiling_hz"],
                     usd_micros=choices[0]["prices"]["production_bom"]["component_subtotal_micros"]))
assert len({r["machine_sha256"] for r in rows})==1
(a.out/"results.json").write_text(json.dumps(rows,indent=2)+"\n")
