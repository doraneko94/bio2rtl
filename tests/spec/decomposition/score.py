"""Audit frozen semantic labels against the preregistered truth and raw report."""
import argparse
import json
from pathlib import Path
from freeze import HERE

def audited(case, f):
    e=f['evidence']
    reviewed={1:'logic_gate',4:'configured_compare',9:'quadrature_counter',10:'counter'}
    if f['kind']!=reviewed.get(case['id']):
        raise ValueError(f"New decomposition for application {case['id']} needs an independent review")
    if set(map(int,f['outputs']))!=set(case['output_bits']) or f['width']!=case['width']:
        return False
    if case['id']==1:
        return (f['kind']=='logic_gate' and e['input_gpio_lsb_first']==[0,1,2]
                and e['truth_table']==[int(i.bit_count()>=2) for i in range(8)])
    if case['id']==4:
        return (f['kind']=='configured_compare' and e['setting_gpio_lsb_first']==[1,2,3,4]
                and e['period_ticks']==16 and e['setting_range']==[0,15] and e['comparison_phase']=='post-increment')
    if case['id']==9:
        return (f['kind']=='quadrature_counter' and f['edge']=='both' and f['input']==0 and e['phase_b']==1
                and e['increment_if_A_xor_B'] and all(f['outputs'][str(i)]==i-12 for i in range(12,20)))
    if case['id']==10:
        return f['kind']=='counter' and f['edge']=='quantum' and f['outputs']=={'12':2,'13':3}
    return False

def main():
    p=argparse.ArgumentParser()
    p.add_argument('cohort',type=Path)
    a=p.parse_args()
    rows=json.loads((a.cohort/'observations.json').read_text())
    cases=json.loads((HERE/'expected.json').read_text())
    scores=[]
    for version in ['baseline','analysis']:
        correct=emitted=recovered=connected=periodic=0
        cases_scored=[]
        for c,r in zip(cases,rows,strict=True):
            report=json.loads((a.cohort/str(c['id'])/version/'report.json').read_text())
            g=report['functions']
            features=list(g['features'].values())
            valid=[f for f in features if audited(c,f)]
            complete=len(valid)==1 and len(features)==1
            ins={e['from'] for e in g['connections'] if e['from'].startswith('GPIO')}
            outs={e['to'] for e in g['connections'] if e['to'].startswith('GPIO')}
            wiring=complete and ins=={f'GPIO{i}' for i in c['input_bits']} and outs=={f'GPIO{i}' for i in c['output_bits']}
            periods=complete and 'period' in c and (valid[0]['evidence'].get('period_ticks')==c['period'] or
                valid[0]['kind']=='counter' and (1<<valid[0]['width'])==c['period'])
            correct+=len(valid); emitted+=len(features); connected+=wiring; periodic+=periods
            units=c['units'] if complete else []
            recovered+=len(units)
            configs=report['allocation']['configurations']
            dedicated=[cfg['devices'] for cfg in configs if cfg['assignments'] and
                       cfg.get('implementation')!='CPU sampled transfer with PWM wrap polling']
            cases_scored.append({'id':c['id'],'purpose':c['purpose'],'bytes':r['bytes'],'cores':1,'correct_units':units,
                'missed_units':[u for u in c['units'] if u not in units],'full_wiring':wiring,'relative_period_correct':periods if 'period' in c else None,
                'dedicated_function_placements':dedicated,
                'emitted':[f['kind'] for f in features],'complete_hardware':len([cfg for cfg in report['allocation']['configurations']
                    if cfg['status'] in ('MATCH','CONDITIONAL MATCH','MATCH WITH ADAPTER') and not cfg.get('unassigned')]),
                'qualified':report.get('product_qualification'),'seconds':r['seconds'] if version=='analysis' else None})
        scores.append({'version':version,'primitive_recall':[recovered,sum(len(c['units']) for c in cases)],
            'feature_precision':[correct,emitted],'whole_circuit_count_width_trigger':[sum(bool(c['correct_units']) for c in cases_scored),len(rows)],
            'complete_external_connections':[connected,len(rows)],'specified_relative_period':[periodic,sum('period' in c for c in cases)],
            'complete_hardware':[sum(c['complete_hardware']>0 for c in cases_scored),len(rows)],
            'dedicated_application_hardware':[sum(bool(c['dedicated_function_placements']) for c in cases_scored),len(rows)],'cases':cases_scored})
    results={'recognizer':json.loads((HERE/'manifest.json').read_text())['recognizer'],'cohorts':scores,
        'independent_reference_checked_cpu':[sum(r['native_sample_checks']==9073 for r in rows),len(rows)],
        'compiled_acyclic_kernels':sum(q['status']=='BOUNDED_CFG' for r in rows for q in r.get('compiled_paths',{}).values()),
        'verified_physical_speed':[0,len(rows)],'fully_qualified':0,
        'scope':'Observed results on the frozen corpus. No hardware or deadline qualification to test for false product fits.'}
    (a.cohort/'scores.json').write_text(json.dumps(results,indent=2)+'\n')
    print([{k:v for k,v in row.items() if k!='cases'} for row in scores])

if __name__=='__main__':main()
