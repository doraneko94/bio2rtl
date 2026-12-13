"""Run the two actual bio-loader CLIs over PTYs against each pinned Xous BIO command."""
import argparse
import base64
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import pty
import select
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
APP = Path("apps-dabao/dabao-console")
CASES = ("short", "full", "counter", "serial_pdm", "crc", "chunk_timeout", "pad_timeout",
         "full_timeout", "pin_failure", "console", "grouped_console")


def commit(repo):
    return subprocess.check_output(["git", "-C", repo, "rev-parse", "HEAD"], text=True).strip()


def compile_peer(work, board, harness):
    work.mkdir()
    source = (harness / "console_reload.rs").read_text()
    if source.count('"../../src/cmds/bio.rs"') != 1 or source.count('#[path = "console_upload.rs"]') != 1:
        raise ValueError("Unrecognized upstream command test harness")
    source = source.replace('"../../src/cmds/bio.rs"', json.dumps(str(board / APP / "src/cmds/bio.rs")))
    source = source.split('#[path = "console_upload.rs"]')[0]
    (work / "console_reload.rs").write_text(source + (Path(__file__).with_name("upstream_peer.rs")).read_text())
    manifest = (harness / "Cargo.toml").read_text().replace("[[test]]", "[[bin]]").replace("[dev-dependencies]", "[dependencies]")
    (work / "Cargo.toml").write_text(manifest)
    (work / "Cargo.lock").write_bytes((harness / "Cargo.lock").read_bytes())
    subprocess.run(["cargo", "build", "--locked", "--target-dir", "target"], cwd=work, check=True)
    return work / "target/debug/console_reload"


def run_case(board, host, peer, cli, case, image):
    master, slave = pty.openpty()
    console = case in ("console", "grouped_console")
    cmd = cli + ["--port", os.ttyname(slave)]
    if console:
        cmd += ["--console"]
    else:
        cmd += ["--code", str(image), "--pads", "PB4", "--quantum", "200KHz", "--delay", "0"]
    if case in ("counter", "serial_pdm"):
        cmd[cmd.index("--pads") + 1] = ("PB1,PB2,PB3,PC0,PC1,PC2,PC3,PC7,PC8,PC10,PC11"
                                        if case == "counter" else "PB1,PB2,PB3,PB11,PB12,PC0")
        cmd[cmd.index("--quantum") + 1] = "50KHz"
    writes = []
    dropped = False
    with subprocess.Popen([peer, image, case], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as board_proc, \
         subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as client:
        try:
            client.stdin.write(b"bio echo_on\n" if console else b"")
            client.stdin.close()
            client.stdin = None
            buf = b""
            deadline = time.monotonic() + 40
            while client.poll() is None:
                if time.monotonic() > deadline:
                    raise TimeoutError((board, host, case, writes))
                if not select.select([master], [], [], 0.02)[0]:
                    continue
                buf += os.read(master, 4096)
                while b"\n" in buf:
                    line, buf = buf.split(b"\n", 1)
                    line = line.strip()
                    if not line:
                        continue
                    arg = line.split()[1]
                    tag = arg.decode() if len(arg) < 80 else "chunk"
                    writes.append(tag)
                    if case == "crc" and tag == "chunk" and writes.count("chunk") == 1:
                        packet = bytearray(base64.b64decode(arg))
                        packet[-1] ^= 1
                        line = b"bio " + base64.b64encode(packet)
                    board_proc.stdin.write(line + b"\n")
                    board_proc.stdin.flush()
                    reply = board_proc.stdout.readline().strip()
                    if not reply:
                        raise RuntimeError((case, "no device reply"))
                    if not dropped and ((case == "pad_timeout" and tag == "pad") or
                                        (case == "full_timeout" and tag == "chunk" and reply == b"SUCCESS") or
                                        (case == "chunk_timeout" and tag == "chunk")):
                        dropped = True
                    elif console:
                        if case == "console":
                            os.write(master, b"[console] " + line + b"\r\n")
                            time.sleep(0.04)
                            os.write(master, reply + b"\r\n")
                        else:
                            os.write(master, b"[console] " + line + b"\r\n" + reply + b"\r\n")
                    else:
                        os.write(master, reply + b"\r\n")
            output = client.communicate(timeout=2)[0].decode()
            board_proc.stdin.write(b"@audit\n")
            board_proc.stdin.flush()
            audit = board_proc.stdout.readline().strip().split()
            if len(audit) != 3 or board_proc.wait(timeout=2):
                raise RuntimeError((board, host, case, "audit failed"))
            stored, ran, booted = (x == b"true" for x in audit)
            response = sum(line.removeprefix("> ").strip() == "OK" for line in output.splitlines())
            if console:
                expected = int(case == "console" or host == "pr")
                assert client.returncode == 0 and response == expected, (case, output)
            elif case == "pin_failure":
                assert client.returncode and not ran and not stored
                assert writes.count("pin") == (1 if host == board == "pr" else 4)
                if host == board == "pr":
                    assert "ERR cannot write BIO pins" in output
            elif case in ("pad_timeout", "full_timeout") and host == "pr":
                assert client.returncode and stored and booted and not ran and "repeat the entire upload" in output
                assert writes.count("pad" if case == "pad_timeout" else "chunk") == (1 if case == "pad_timeout" else 60)
            elif case in ("pad_timeout", "full_timeout") and board == host == "official":
                assert client.returncode == 0 and not ran
                assert stored == booted == (case == "full_timeout")
            else:
                assert client.returncode == 0 and stored and ran and booted, (board, host, case, output, audit)
            if "timeout" in case:
                assert dropped
            return dict(xous=board, host=host, case=case, exit=client.returncode, writes=len(writes),
                        pin=writes.count("pin"), chunks=writes.count("chunk"), pad=writes.count("pad"),
                        reload=writes.count("reload"), saved_matches=stored, started_matches=ran,
                        reboot_matches=booted, console_replies=response)
        finally:
            os.close(master)
            os.close(slave)
            for proc in (client, board_proc):
                if proc.poll() is None:
                    proc.kill()


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("official_xous", "pr_xous", "official_loader", "pr_loader", "output"):
        p.add_argument(name, type=Path)
    args = p.parse_args()
    boards = {"official": args.official_xous.resolve(), "pr": args.pr_xous.resolve()}
    hosts = {"official": args.official_loader.resolve(), "pr": args.pr_loader.resolve()}
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        images = {}
        # addi t0,t0,1 and jal zero,-4; upload a short program and a full slot.
        for name, n in [("short", 1), ("full", 480)]:
            images[name] = work / (name + ".bin")
            images[name].write_bytes(bytes.fromhex("938212006ff0dfff") * n)
        images["counter"] = ROOT / "examples/counter_capture_8bit/program.bin"
        images["serial_pdm"] = ROOT / "examples/serial_pdm_8bit/program.bin"
        peers = {k: compile_peer(work / k, repo, boards["pr"] / APP / "tests/bio-loader") for k, repo in boards.items()}
            # The official wheel has no bio_loader module; execute each checkout's actual entry script.
        tasks = [(k, h, peers[k], [sys.executable, str(repo / "bio-loader/bio_loader.py")], case,
                  images.get(case, images["full" if case == "full_timeout" else "short"]))
                 for k in boards for h, repo in hosts.items() for case in CASES]
        with ThreadPoolExecutor(max_workers=8) as pool:
            rows = list(pool.map(lambda item: run_case(*item), tasks))
    report = {
        "xous": {name: commit(repo) for name, repo in boards.items()},
        "bio_loader": {name: commit(repo) for name, repo in hosts.items()},
        "cases": rows,
    }
    args.output.write_text(json.dumps(report, indent=2) + "\n")
    print(f"{len(rows)} cases checked")


if __name__ == "__main__":
    main()
