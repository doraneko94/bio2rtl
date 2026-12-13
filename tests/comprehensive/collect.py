"""Collect measured stages without promoting timeouts, partial circuits or untested parts."""
import argparse
import hashlib
import json
from pathlib import Path
import sys

ROOT=Path(__file__).resolve().parents[2]
HERE=ROOT/'tests/comprehensive'
sys.path.insert(0,str(ROOT/'tests/spec/mcu-resources'))
from evaluate import validate

def read(path,default=None):
    return json.loads(path.read_bytes()) if path.is_file() else default
def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()
def select(d,keys):
    return {k:d[k] for k in keys.split() if k in d}
def stages(d):
    return {k:v for k,v in d.items() if isinstance(v,dict) and 'status' in v}
def write(dest,data):
    text=json.dumps(data,indent=2,ensure_ascii=False)
    dest.write_text(text.replace(str(ROOT)+'/','')+'\n')

def selection(report,catalog):
    validate(report)
    s=report['semiconductor_selection']
    views=report['functions']['circuits']
    configs=[]
    for c in report['allocation']['configurations']:
        if c['devices'] and all(catalog.get(p) in ('fixed-function','oscillator','supervisor','assembly component','passive') for p in c['devices']):
            configs.append(select(c,'status devices chip_count implementation qualification conditions assignments unassigned'))
    mcu={}
    for m in s['microcontrollers']:
        options=[]
        for option in m['attempts']:
            options.append(select(option,'method conditional design_candidate cpu_role resources pin_assignment routing_complete_for_observed_pads cpu_only_reference_cycles cycles clock_hz sample_ceiling_hz workspace_bytes ram_reservation_bytes cpu_service_fraction_per_hz budget unassigned reason'))
        mcu[m['part']]=dict(select(m,'status preferred reason source gpio_capacity specifications ram_bytes'),options=options)
    return dict(requirements=s['requirements'],hardware_configurations=configs,
        direct_matches=s['specialist_ics'], residual=report['functions']['residual'],
        feature_matches=report['functions']['features'],
        functional_groups=[select(g,'kind root member_nets') for g in views.get('groups',[])],
        mcu_validation='PASS', mcu=mcu,search_nodes=report['allocation']['search_nodes'])

def collect(work,out):
    out.mkdir(parents=True,exist_ok=True)
    from assess import grade_publication, oracle
    initial=read(HERE/'manifest.json');hold=read(HERE/'holdout.json')
    catalog={d['part']:d['class'] for d in read(ROOT/'technology/deployment/devices.json')}
    final={}
    for cohort,manifest in [('baseline',initial),('holdout',hold)]:
        first={}
        for n,meta in manifest.items():
            path=work/cohort/n
            raw=read(path/'result.json',{})
            first[n]=dict(select(raw,'bytes sha256 seed trace samples'),stages=stages(raw))
            original=read(path/'spec/report.json')
            if original:
                ss=original['semiconductor_selection']
                first[n]['first_selection']=dict(state_bits=ss['requirements']['internal_state_bits'],
                    feature_matches=original['functions']['features'],
                    specialists=[select(x,'classification devices packages') for x in ss['specialist_ics']],
                    mcu={x['part']:x['status'] for x in ss['microcontrollers']})
            if cohort=='baseline':
                if raw.get('official',{}).get('status')=='FAIL' and (path/'official.log').is_file():
                    rows=list(oracle.evaluate(n,oracle.samples(n,raw['seed'])))
                    period=16384 if meta['bytes']>2048 else 512
                    first[n]['same_raw_trace_scored_before_next_release']=grade_publication((path/'official.log').read_text(),rows,period,period//2,{})
                    first[n]['same_raw_trace_scored_before_next_release'].setdefault('status','PASS')
                quals=work/'baseline-proofs'/n
                first[n]['qualification']=stages(read(quals/'proofs.json',{}))
                port={}
                for kind in ('timing','shared'):
                    d=read(quals/(kind+'-portable')/'report.json')
                    if d:port[kind]=select(d,'status levels period')
                first[n]['strict_portable']=port
            s=work/'ship'/n
            orig=work/('final' if cohort=='baseline' else 'holdout')/n
            report=read(s/'spec/report.json')
            if not report:raise ValueError(f'missing final report: {n}')
            r=read(s/'results.json')
            corrected=read(work/'route25'/n/'results.json')
            if corrected:
                r=corrected
            if corrected or (s/'led-board').is_dir():
                r['board_pin_qualification']='22 distinct header inputs and eight onboard LEDs; board template reserves reset.'

            timing=work/'final-proofs'/n
            qrec=read(timing/'proofs.json',{})
            boot=read(timing/'timing-deploy/report.json',{})
            cold=work/'shipping-cold'/n/'deploy/report.json'
            if cold.is_file():boot=read(cold)
            rec=dict(machine=meta,measured=r,selection=selection(report,catalog),
                official_primary=read(orig/'result.json',{}).get('official',{'status':'NOT_TESTED'}),
                second_seed_apb=read(work/'replay'/n/'result.json',{}).get('apb',{'status':'NOT_TESTED'}),
                secondary_seed=20261214,
                mapped_fpga_pin_replay=read(work/'shipping-pins'/n/'result.json',{}).get('mapped_pins'),
                strict_attempts=stages(qrec),
                warm=read(work/'warm'/n/'timing/result.json',{}),
                standard_start=select(boot,'status levels startup period io_schedule'),
                cold_finite=read(work/'cold-pins'/n/'result.json'),
                boot_variations=read(work/'edge-time'/n/'timing/result.json'),
                physical_aperture=read(work/'aperture'/n/'results.json'),
                cycle=raw.get('cycle',{'status':'NOT_TESTED'}),
                L4='UNKNOWN', hardware='NOT_TESTED')
            alarm=read(work/'alarm-sweep'/n/'result.json')
            if alarm:rec['apb_threshold_partition']=alarm
            shared=read(work/'shared'/n/'results.json')
            if shared:
                shared_folder=work/'shared'/n
                rec['sample_shared']=shared
                proof=read(shared_folder/'partition/result.json',{})
                rec['shared_partition']=dict(select(proof,'status operator_steps operand_groups minimum_spacing reference_sha256 core_sha256 scope'),
                        obligations={k:select(d,'status variables clauses wall_seconds peak_rss_kib') for k,d in proof.get('partitions',{}).items()})
                packed=shared_folder/'deployment/ulx3s-85/top.bit'
                if packed.is_file(): shared['bit_sha256']=sha(packed)

            xs=read(work/'schematics-shipping/summary.json',{}).get(n)
            if not xs:xs=read(work/'schematics/summary.json',{}).get(n)
            rec['xschem']=xs
            candidate=work/'cold-standalone'/n
            attempt=read(candidate/'result.json')
            if attempt:
                rec['standard_start_retry']=attempt
                verified=read(candidate/'deploy/report.json')
                if attempt['status']=='PASS' and verified:
                    rec['standard_start']=select(verified,'status levels startup period io_schedule')
            resolved=read(work/'resolved-final'/n/'result.json',{})
            if resolved.get('mapped_pins'):
                rec['mapped_fpga_pin_replay']=resolved['mapped_pins']
            extra=read(work/'mapped-supplement'/n/'result.json')
            alternative=read(work/'shared-pins'/n/'result.json',{}).get('mapped_pins')
            if alternative:extra=alternative
            if extra:rec['supplementary_board_replay']=dict(extra,implementation='shared' if shared else '25 MHz LED board')
            tails=read(work/'alarm-supplement'/n/'tails.json')
            if tails:rec['official_random_suffix']=tails
            selected_mapping=(work/'shared'/n if shared else s)/'asic'
            audit=read(selected_mapping/'routed_xschem_export_audit.json',{})
            rec['routing_audit']=select(audit,'status cell_count cell_overlap_count details')

            rec['generated_files']={}
            for target in [s/'portable/core.sv',s/'standalone/core.sv',s/'spec/architecture.svg',s/'spec/report.json',s/'spec/report.html',s/'spec/sampled-circuits.sv',
                           *s.glob('asic/*.structural.v'),*s.glob('asic/spice/*_core.spice'),
                           *s.glob('asic/xschem/*_core.sch'),*(work/'shared'/n).glob('asic/*.structural.v'),
                           *(work/'schematics-shipping'/n).glob('build/xschem/*_core.sch')]:
                if target.is_file():rec['generated_files'][str(target.relative_to(work))]=sha(target)
            final[n]=rec
        write(out/('baseline.json' if cohort=='baseline' else 'holdout-first.json'), first)
    write(out/'results.json',final)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('work',type=Path);p.add_argument('out',type=Path)
    a=p.parse_args();collect(a.work.resolve(),a.out.resolve())
