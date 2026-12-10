"""Regenerate developer programs under different optimizations and rename every symbol."""
import argparse
import json
from pathlib import Path
import re
from evaluate import HERE, analyze, compile_bio, differential, run

parser=argparse.ArgumentParser()
parser.add_argument("cli",type=Path)
parser.add_argument("results",type=Path)
args=parser.parse_args()
binary=args.cli.resolve()
out=args.results.resolve()
rows={}
for name,index in (("encoder",3),("variable_duty",4),("complementary",5),("trigger",6)):
    original=json.loads((out/"practical"/name/"analysis/report.json").read_text())
    for opt in ("O1","O2"):
        folder=out/"optimizations"/(name+"-"+opt)
        folder.mkdir(parents=True,exist_ok=True)
        flags=[f"-DCASE={index}","-"+opt]
        compile_bio(HERE/"programs.c",folder,flags)
        report,kernel,row=analyze(binary,folder)
        row["different_image_from_Os"]=original["machine_sha256"]!=report["machine_sha256"]
        if kernel:
            row["native_sample_checks"]=differential(HERE/"programs.c",folder,flags,kernel)
        renamed=folder/"unrelated.dis"
        # Only symbol annotations and section headers change. Numeric addresses and
        # operands must continue to agree with the instruction encodings.
        listing=(folder/"program.dis").read_text()
        renamed.write_text(re.sub(r'(<)[^>+]+',r'\1anon',listing.replace("program.elf:","anonymous.elf:")))
        assert renamed.read_text()!=listing
        run([binary,"spec",renamed,"-o","renamed"],folder)
        other=json.loads((folder/"renamed/report.json").read_text())
        assert other["machine_sha256"]==report["machine_sha256"]
        assert other["functions"]["features"]==report["functions"]["features"]
        assert other["allocation"]["configurations"]==report["allocation"]["configurations"]
        row["symbol_rename"]="same features and placements"
        rows[folder.name]=row
        print(folder.name,row["features"],row["sampled_cpu"],row["different_image_from_Os"],flush=True)
        (out/"optimizations/results.json").write_text(json.dumps(rows,indent=2)+"\n")
expected={"encoder":"quadrature_counter","variable_duty":"configured_pwm","complementary":"pwm","trigger":"count_triggered_pulse"}
for family,kind in expected.items():
    for opt in ("O1","O2"):
        result=rows[f"{family}-{opt}"]
        assert kind in result["features"] and result["native_sample_checks"]==9073, (family,opt)
assert all(row["different_image_from_Os"] for row in rows.values())
