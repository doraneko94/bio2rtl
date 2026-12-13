"""Build the held-out inputs without invoking the recognizer. Record immutable image hashes."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "generality"))
from evaluate import compile_bio

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("out", type=Path)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("--recognizer", required=True)
    parser.add_argument("--suite", type=Path, default=HERE)
    args = parser.parse_args()
    freeze = subprocess.check_output(["git","rev-parse",args.recognizer],text=True).strip()
    source = args.suite.resolve()/"applications.c"
    expected = args.suite.resolve()/"expected.json"
    rows = []
    for case in json.loads(expected.read_text()):
        folder=args.out.resolve()/str(case["id"])
        folder.mkdir(exist_ok=True,parents=True)
        compile_bio(source,folder,[f'-DAPP={case["id"]}',case["opt"]])
        rows.append({"id":case["id"],"opt":case["opt"],"cores":1,"bytes":(folder/"program.bin").stat().st_size,
                     "machine_sha256":digest(folder/"program.bin"),"listing_sha256":digest(folder/"program.dis")})
    manifest={"recognizer":freeze,"source_sha256":digest(source),"expectations_sha256":digest(expected),
              "population":"12 independently authored single-core C programs; one assigned LLVM optimization per application",
              "compiler":subprocess.check_output([shutil.which("zig") or "python-zig","version"],text=True).strip(),"inputs":rows}
    data=json.dumps(manifest,indent=2)+"\n"
    if args.manifest.exists():
        assert args.manifest.read_text()==data, "frozen input mismatch"
    else:
        args.manifest.write_text(data)
if __name__=="__main__":
    main()
