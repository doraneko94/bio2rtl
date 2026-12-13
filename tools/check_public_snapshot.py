"""Audit new Git objects and tar members before publishing a selection snapshot.

Use --staged before committing and BASE..HEAD before pushing. Prints locations,
never matching credential text. Run separately from compiler or board tests.
"""
import argparse
from collections import Counter
from io import BytesIO
from pathlib import Path, PurePosixPath
import re
import subprocess
import tarfile

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("base", help="Previously published ancestor commit")
parser.add_argument("--staged", action="store_true")
args = parser.parse_args()


def git(*args):
    return subprocess.check_output(["git", *args])


secret = re.compile(
    rb"-----BEGIN (?:[A-Z ]+ )?PRIVATE KEY(?: BLOCK)?-----|"
    rb"github_pat_[A-Za-z0-9_]{25,}|gh[pousr]_[A-Za-z0-9]{30,}|"
    rb"(?:AKIA|ASIA)[A-Z0-9]{16}|xox[bp]-[A-Za-z0-9-]{15,}|"
    rb"https?://[^\s/:@]+:[^\s/@]{4,}@"
)
home_path = re.compile(rb"(?i)(?:/home/|/Users/|/mnt/[a-z]/Users/|[a-z]:[\\/]Users[\\/])[a-z0-9_.-]+[\\/]")
blocked = {".elf", ".uf2", ".o", ".obj", ".dll", ".exe", ".a", ".so", ".atpack", ".hex"}
counts = Counter()


def check(name, data, metadata=False):
    counts["checked"] += 1
    path = PurePosixPath(name)
    if path.is_absolute() or ".." in path.parts or path.suffix.lower() in blocked:
        raise ValueError(f"forbidden archive or build path: {name}")
    if path.name == "service.bin" or "pico_sdk_import.cmake" == path.name:
        raise ValueError(f"target image or external SDK file: {name}")
    if data.startswith((b"\x7fELF", b"UF2\n", b"!<arch>\n", b"MZ\x90\0")):
        raise ValueError(f"object code inside {name}")
    if secret.search(data) or home_path.search(data):
        raise ValueError(f"credential marker or personal home path inside {name}")
    account = Path.home().name.encode()
    if metadata and account and account in data:
        raise ValueError(f"local account in metadata of {name}")
    if data.startswith(b"\xfd7zXZ\0") or path.name.endswith((".tar", ".tar.gz", ".tgz")):
        with tarfile.open(fileobj=BytesIO(data)) as archive:
            counts["archives"] += 1
            for item in archive:
                if not (item.isfile() or item.isdir()):
                    raise ValueError(f"unexpected non-regular member in {name}")
                fields = (item.name, item.uname, item.gname, *item.pax_headers.values())
                check(name + "!header", "\n".join(fields).encode(), metadata=True)
                if item.isfile():
                    member = PurePosixPath(item.name)
                    if member.is_absolute() or ".." in member.parts:
                        raise ValueError(f"unsafe member path in {name}")
                    check(name + "!" + item.name, archive.extractfile(item).read())
    elif data.startswith((b"PK\x03\x04", b"\x1f\x8b", b"7z\xbc\xaf\x27\x1c")):
        raise ValueError(f"uninspected container in {name}")


if args.staged:
    # Scan the tree that will be committed, including unchanged baseline fixtures.
    objects = {name.decode(): oid for record in git("ls-files", "--stage", "-z").split(b"\0")
               if record for meta, name in [record.split(b"\t")] for oid in [meta.split()[1]]}
else:
    subprocess.run(["git", "merge-base", "--is-ancestor", args.base, "HEAD"], check=True)
    objects = {}
    for line in git("rev-list", "--objects", f"{args.base}..HEAD").splitlines():
        oid, _, name = line.partition(b" ")
        objects[(oid + b":" + name).decode()] = oid

with subprocess.Popen(["git", "cat-file", "--batch"], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as batch:
    for label, oid in objects.items():
        batch.stdin.write(oid + b"\n")
        batch.stdin.flush()
        _, kind, size = batch.stdout.readline().split()
        data = batch.stdout.read(int(size))
        assert batch.stdout.read(1) == b"\n"
        if kind == b"blob":
            check(label, data)
        elif kind == b"commit":
            check(label, data, metadata=True)
            counts["commits"] += 1
    batch.stdin.close()
print("Publication audit passed", dict(counts))
