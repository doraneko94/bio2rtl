"""Replay the archived machine image/timebase and attach the current MCU assessment.

Retain the exact historical discrete configurations, proof evidence and their local
indices. Indices inside mcu_reassessment resolve against its own allocation.
"""
import hashlib
import json
from pathlib import Path
import re
import subprocess
from shutil import copyfile
from tempfile import TemporaryDirectory


def listings(fixed):
    sources = [Path(s) for s in subprocess.check_output(
        ['git', 'ls-files', '*.dis'], text=True).splitlines()]
    sources.extend(sorted((fixed/'input').rglob('*.dis')))
    index = {}
    for source in sources:
        words = re.findall(rb'^\s*[0-9a-f]+:\s+([0-9a-f]{4}(?:[0-9a-f]{4})?)\s',
                           source.read_bytes(), re.MULTILINE)
        digest = hashlib.sha256(b''.join(bytes.fromhex(w.decode())[::-1] for w in words))
        index.setdefault(digest.hexdigest(), []).append(source)
    return index


def attach(cli, archive, old, sources):
    # A checkout may contain the same program under different project settings.
    paths = sorted(sources[old['machine_sha256']], key=lambda p: p.parent != archive.parent)
    with TemporaryDirectory() as tmp:
        bare = Path(tmp)/'isolated'/paths[0].name
        bare.parent.mkdir()
        copyfile(paths[0], bare)
        for i, listing in enumerate([*paths, bare]):
            work = Path(tmp)/str(i)
            subprocess.run([cli, 'spec', listing, '-o', work], check=True, stdout=subprocess.DEVNULL)
            fresh = json.loads((work/'report.json').read_bytes())
            assert fresh['machine_sha256'] == old['machine_sha256']
            # An unresolved APB timeline supplies no period or sampled IO contract.
            unresolved = (old.get('clock') or {}).get('source') == 'Associated simulator timeline with unresolved clock or GPIO settings'
            if fresh['clock'] == old['clock'] or (unresolved and fresh['clock'] is None):
                break
        else:
            raise ValueError(f'{archive}: no matching machine image and host contract')
    sel = fresh['semiconductor_selection']
    alloc = fresh['allocation']
    ids = {a.get('configuration_index') for m in sel['microcontrollers'] for a in m['attempts']}
    assessment = {
        'scope': 'Current MCU assessment for this image and host contract. Original allocation and proof records remain archived at the document root.',
        'machine_sha256': fresh['machine_sha256'], 'catalog_sha256': alloc['catalog_sha256'],
        'clock': fresh['clock'],
        'semiconductor_selection': {k: sel[k] for k in ('microcontrollers', 'requirements')},
        'allocation': {
            'prototype_choices': [{k: c.get(k) for k in ('configuration_index', 'devices')} for c in alloc['prototype_choices']],
            'frequency_selection': alloc['frequency_selection'],
            'configurations': [{k: c[k] for k in ('assignments', 'internal_cpu_model', 'partition_estimate') if k in c}
                               if i in ids else None for i, c in enumerate(alloc['configurations'])],
        },
    }
    # Preserve the published evidence byte for byte, including its original spacing.
    marker = ',\n  "mcu_reassessment": '
    original = archive.read_text().rstrip()
    assert original.endswith('}')
    prefix = original.split(marker, 1)[0] if marker in original else original[:-1].rstrip()
    archive.write_text(prefix + marker + json.dumps(assessment, ensure_ascii=False, separators=(',', ':')) + '\n}\n')
