"""Run a versioned selector on the frozen byte images with no runtime tools on PATH."""
import argparse
from collections import Counter
import json
from pathlib import Path
import subprocess
import tempfile

from reference import WIDTH


def extract(report):
    sel=report['semiconductor_selection']
    req=sel['requirements']
    features=[{k:f[k] for k in ('kind','width','edge')} for f in report['functions']['features'].values()]
    groups=[(g['kind'],g.get('width_bits')) for g in report['architecture'].get('groups') or []]
    ic=[{k:c.get(k) for k in ('devices','packages','coverage','classification','method','outstanding')}
        for c in sel['specialist_ics']]
    mcus={}
    for m in sel['microcontrollers']:
        preferred=m['preferred']
        attempt=m['attempts'][preferred] if isinstance(preferred,int) else {}
        mcus[m['part']]={k:m[k] for k in ('status','reason','gpio_capacity','ram_bytes')}
        mcus[m['part']].update({k:attempt[k] for k in ('method','conditions','clock_hz','cycles','sample_ceiling_hz',
            'ram_reservation_bytes','word_schedule_peak_temp_bytes','stack_bytes') if k in attempt})
    return dict(sha256=report['machine_sha256'],features=features,
                cuts=[dict(kind=g[0],bits=g[1],count=n) for g,n in Counter(groups).items()],
                connections=report['functions']['connections'],residual=report['functions']['residual'],
                requirements=req, specialist_ics=ic,substitutions=sel['functional_substitutions'],mcu=mcus)


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ('cli','images','out'):p.add_argument(arg,type=Path)
    p.add_argument('--reserve',action='store_true')
    a=p.parse_args()
    a.out.mkdir(parents=True,exist_ok=True)
    result={}
    with tempfile.TemporaryDirectory() as empty:
        for name in WIDTH:
            if name.endswith('_reserve')!=a.reserve: continue
            folder=(a.out/name).resolve()
            stats=(a.out/(name+'.time')).resolve()
            proc=subprocess.run(['/usr/bin/time','-f','%e %M','-o',stats,a.cli.resolve(),'spec',
                       (a.images/name/'program.dis').resolve(),'-o',folder],env={'PATH':empty,'HOME':empty,'LANG':'C'},
                       cwd=empty,capture_output=True,text=True,timeout=90)
            if proc.returncode: result[name]=dict(status='ERROR',error=proc.stderr[-400:]);continue
            result[name]=extract(json.loads((folder/'report.json').read_bytes()))
            sec,rss=stats.read_text().strip().split()
            result[name].update(seconds=float(sec),peak_kib=int(rss))
    (a.out/'selection.json').write_text(json.dumps(result,indent=2)+'\n')
