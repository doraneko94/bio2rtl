"""Package measured outputs once per image; archive times are independent of the build host."""
import argparse
from pathlib import Path
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED
from collect import read, sha, write


def archive(path, entries):
    with ZipFile(path,'w') as z:
        for label,source_file in sorted(entries.items()):
            entry=ZipInfo(label)
            entry.compress_type=ZIP_DEFLATED
            z.writestr(entry,source_file.read_bytes())
    with ZipFile(path) as z:
        assert z.testzip() is None


def publish(work, dest):
    dest.mkdir(parents=True, exist_ok=True)
    index = {}
    for spec in sorted((work/'ship').glob('*/spec/report.json')):
        source = spec.parents[1]
        name = source.name
        corrected = work/'route25'/name
        if corrected.is_dir():
            source = corrected
        shared = work/'shared'/name
        streams = {}
        entries = {}
        def add(folder, names, prefix):
            for filename in names:
                path = folder/filename
                if not path.is_file():
                    raise FileNotFoundError(path)
                entries[prefix+filename] = path
        add(source/'spec', ['report.html','report.json','architecture.svg'], 'spec/')
        for kind, portable in [('combinational',source/'portable'),('shared',shared/'deployment')]:
            board = portable/'ulx3s-85'
            if kind == 'combinational' and (source/'led-board').is_dir():
                board = source/'led-board/ulx3s-85'
            if not (board/'top.bit').is_file():continue
            assert (board/'timing.ok').is_file()
            timing = read(board/'route.json')['fmax']
            assert all(v['constraint']==25 and v['achieved']>=25 for v in timing.values())
            add(board.parent,['core.sv'],kind+'/')
            add(board,['top.sv','pins.lpf','build.sh','top.bit'],kind+'/ulx3s-85/')
            streams[kind] = sha(board/'top.bit')
        cfg = (work/'final'/name/'sample.toml')
        if not cfg.is_file():cfg=work/'holdout'/name/'sample.toml'
        entries['sample.toml'] = cfg
        if (shared/'project.toml').is_file():entries['shared.toml']=shared/'project.toml'
        mapping = source/'asic'
        if not (mapping/'sampled_proof.json').exists():mapping=shared/'asic'
        add(mapping,[name+'.structural.v','spice/'+name+'_core.spice','sampled_proof.json'],'asic/')
        xs=work/'schematics-shipping'/name/'build/xschem'
        add(xs,[name+'_core.sch', 'xschemrc.bio2rtl'],'asic/xschem/')
        for symbol in (mapping/'xschem').glob('*.sym'):
            entries['asic/xschem/'+symbol.name]=symbol
        assert streams
        path = dest/(name+'.zip')
        archive(path, entries)
        index[name]=dict(bytes=path.stat().st_size,sha256=sha(path),bitstreams=streams,
                         asic_implementation='shared' if mapping.parent==shared else 'combinational')
    write(dest/'index.json',index)


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    for k in ('work','out'):parser.add_argument(k,type=lambda s:Path(s).resolve())
    a=parser.parse_args()
    publish(a.work,a.out)
