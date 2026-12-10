"""Exercise official simulator host commands, firmware identity and cross-core edges."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
from freeze import HERE

sys.path.insert(0, str(HERE.parent / 'generality'))
from evaluate import compile_bio

def main():
    p=argparse.ArgumentParser()
    p.add_argument('cli',type=Path)
    p.add_argument('out',type=Path)
    p.add_argument('bio_sim',type=Path)
    a=p.parse_args()
    dest=a.out.resolve()
    dest.mkdir(parents=True,exist_ok=True)
    src=a.bio_sim.resolve()/'sw'
    for index,(inp,out) in enumerate([(0,1),(2,3),(4,5),(6,7),(0,3)]):
        folder=dest/f'i{index}'
        folder.mkdir(exist_ok=True)
        s=(src/'invert/main.c').read_text().replace('#define GPIO_OUT 1',f'#define GPIO_OUT {out}').replace('#define GPIO_IN 0',f'#define GPIO_IN {inp}')
        (folder/'port.c').write_text(s)
        compile_bio(folder/'port.c',folder,['-I'+str(src/'include')])
    for index in (0,1):
        folder=dest/f'f{index}'
        folder.mkdir(exist_ok=True)
        compile_bio(src/f'core{index}/main.c',folder,['-I'+str(src/'include')])
    event=dest/'event'
    event.mkdir(exist_ok=True)
    (event/'wait.c').write_text('''__attribute__((noreturn)) void _start(void) {
        unsigned value;
        __asm__ volatile("mv x27,%0" :: "r"(1));
        for (;;) __asm__ volatile("mv %0,x30" : "=r"(value));
    }''')
    compile_bio(event/'wait.c',event,[])
    sampled=dest/'sampled'
    sampled.mkdir(exist_ok=True)
    (sampled/'invert.c').write_text('''__attribute__((noreturn)) void _start(void) {
        __asm__ volatile("mv x21,zero" ::: "memory");
        __asm__ volatile("mv x24,%0" :: "r"(128) : "memory");
        for (;;) {
            unsigned pins;
            __asm__ volatile("mv x20,zero\\n mv %0,x21" : "=r"(pins));
            __asm__ volatile("mv x21,%0" :: "r"((~pins << 3) & 128) : "memory");
        }
    }''')
    compile_bio(sampled/'invert.c',sampled,[])
    result={}
    def host(name,paths,before_start=()):
        c=[{'cmd':'load','core':i,'bin':f'{v}/program.bin'} for i,v in enumerate(paths)]
        c.extend(before_start)
        c.extend([{'cmd':'start','cores':list(range(len(paths))),'restart':True,'clkdiv_restart':True},
                  {'cmd':'run','cycles':4096,'stop_on_trap':False}])
        (dest/'launch.jsonc').write_text('// official simulator launch\n'+json.dumps({'commands':c},indent=2))
        subprocess.run([a.cli.resolve(),'spec','launch.jsonc','-o',name],cwd=dest,check=True)
        (dest/name/'launch.jsonc').write_bytes((dest/'launch.jsonc').read_bytes())
        report=json.loads((dest/name/'report.json').read_text())
        g=report['functions']
        cfg=report['allocation']['configurations']
        assert set(g['evidence']['cores'])=={str(i) for i in range(len(paths))}
        assert all(v['status'] not in ('MATCH','CONDITIONAL MATCH','MATCH WITH ADAPTER') for v in cfg)
        result[name]={'blocks':[f['kind'] for f in g['features'].values()],
            'connections':g['connections'],'issues':g['residual'],
            'partial_boms':[v['devices'] for v in cfg if v['assignments'] and v['status']=='PARTIAL MATCH']}
        return result[name]
    for count in [2,4]:
        r=host(f'independent-{count}',[f'i{i}' for i in range(count)])
        assert r['blocks']==['logic_gate']*count and {'SN74LVC1G04':count} in r['partial_boms'],r
    shared=host('shared-input',['i0','i4'],[{'cmd':'poke','name':'sfr_qdiv0','value':'0x10000'}])
    assert sum(e['from']=='GPIO0' for e in shared['connections'])==2
    conflict=host('shared-output',['i1','i4'])
    assert not conflict['partial_boms']
    assert any('multiple potential output drivers' in s for s in conflict['issues'])
    fifo=host('fifo-exchange',['f0','f1'])
    channels={(e['from'],e['to']) for e in fifo['connections']}
    assert {('FIFO0','core 0'),('core 0','FIFO1'),('FIFO1','core 1'),('core 1','FIFO0')}<=channels,channels
    common=host('common-event',['event','event'])
    assert {e['to'] for e in common['connections'] if e['role']=='event wait'}=={'core 0','core 1'}
    assert {e['to'] for e in common['connections'] if e['role']=='mask write'}=={'core 0 event mask','core 1 event mask'}
    assert all(e['to']!='BIO events' for e in common['connections'])
    mixed=host('sampled-and-level',['i0','sampled'])
    assert mixed['blocks']==['logic_gate','logic_gate'] and {'SN74LVC1G04':2} not in mixed['partial_boms'],mixed
    sampled_report=json.loads((dest/'sampled-and-level/core-1/report.json').read_text())
    assert any(f['edge']=='quantum' and f['evidence']['truth_table']==[1,0]
               for f in sampled_report['functions']['features'].values())
    bad=dest/'mismatch'
    bad.mkdir(exist_ok=True)
    (bad/'program.dis').write_bytes((dest/'i0/program.dis').read_bytes())
    image=bytearray((dest/'i0/program.bin').read_bytes())
    image[-1]^=1
    (bad/'program.bin').write_bytes(image)
    for name, paths, extra in [
            ('rejected',['i0','mismatch'],[]),
            ('overwritten',['i0','i1'],[{'cmd':'poke','port':'imem0','offset':0,'value':0}]),
            ('early-start',['i0','i1'],[{'cmd':'poke','name':'sfr_ctrl','value':1}])]:
        try:
            host(name,paths,extra)
        except subprocess.CalledProcessError:
            assert not (dest/name/'report.json').exists()
        else:
            raise AssertionError(f'{name}: contradictory firmware or start timeline accepted')
    (dest/'results.json').write_text(json.dumps(result,indent=2)+'\n')

if __name__=='__main__': main()
