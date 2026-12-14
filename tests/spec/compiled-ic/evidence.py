"""Assemble the scorecard from raw CLI reports, proof logs and APB observations."""
import argparse
import json
from pathlib import Path
from cohort import BIO_SIM_REVISION, cases
from evaluate import assess, selection

def read(path):
    return json.loads(path.read_bytes())

def score(row):
    if 'whole' not in row:
        return 'INPUT_ERROR'
    return 'MATCH' if row['matched'] else 'MISS'

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('root', type=Path, help='phase directories from the evaluation protocol')
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    root = args.root
    rows = []
    cache = {}

    def result(phase, case):
        if phase not in cache:
            cache[phase] = read(root/phase/'results.json')
        row = cache[phase][case.name]
        if 'whole' in row:
            data = read(root/phase/case.name/'spec/report.json')
            assert assess(case, *selection(data)) == row['matched']
        return row

    for case in cases():
        group = case.group
        first_dir = {'confirmation':'confirmation','independent':'independent'}.get(group, 'first-'+group)
        final_dir = 'complete-'+group
        base, first, final = [result(d, case) for d in ('base-'+group, first_dir, final_dir)]
        assert base['image_sha256'] == first['image_sha256'] == final['image_sha256']
        assert final.get('matched') and 'error' not in final, (case.name, final)
        work = root/final_dir/case.name
        report = read(work/'spec/report.json')
        row = dict(id=case.name, cohort=group, circuit=case.family, bits=case.width,
                   implementation=case.form, layout=case.layout, mutation=case.fault,
                   bytes=report['bio_image_bytes'], sha256=final['image_sha256'],
                   baseline=score(base), first=score(first), final=score(final))
        if row['first'] == 'INPUT_ERROR':
            messages = (root/(first_dir+'.log')).read_text().splitlines()
            row['first_diagnostic'] = next(line for line in messages if 'bio2rtl: ERROR:' in line
                                           and case.name.upper() in line)
        _, whole = selection(report)
        row['whole_boms'] = [w['devices'] for w in whole]
        if case.fault != '-':
            assert not whole
            row['counterexample'] = {k:final[k] for k in ('witness','expected','observed')}
        else:
            assert final['formal']=='PASS' and 'Property proved.' in (work/'proof.log').read_text()
            row.update(formal='PASS', official_apb=final['apb_points'], numbered_trace=final['numbered_points'])
            if whole:
                if case.family=='mailbox':
                    row['numbered_independent_words'] = case.mask + 1
                else:
                    old_states = case.mask + 1 if case.width <= 8 else case.width + 1
                    row['numbered_old_operand_pairs'] = old_states * (case.mask + 1)
        rows.append(row)
    official = read(root/'qualified-external/results.json')
    prior = read(root/'external-before/results.json')
    for name, row in official.items():
        assert row['sha256'] == prior[name]['sha256']
        row['previous_listing_result'] = prior[name]['official']['report']
    optimization = {}
    for cohort, filename in [('practical','evaluation.json'),('optimizations','results.json')]:
        directory = root/'architecture-cross'/cohort
        for name, row in read(directory/filename).items():
            assert row['native_sample_checks'] == 9073
            optimization[name] = {k:row[k] for k in ('features','residual','native_sample_checks',
                                  'modeled_cpu_pin_publications','different_image_from_Os','symbol_rename') if k in row}
            optimization[name]['sha256'] = read(directory/name/'analysis/report.json')['machine_sha256']
    assert len(optimization) == 18
    result_doc = dict(baseline='2b78b0a2f4a4c25d26adb522b6ac0accf2c7a42e',
                      final_analyzer='c2f64390a32b5a36d2982a4126f90ea5424af03c',
                      compiler=BIO_SIM_REVISION, zig='0.16.0',
                      first_analyzer=dict(development='f3390b58cca85934ac5b277f6ca4798242f088dc',
                                          holdout='f3390b58cca85934ac5b277f6ca4798242f088dc',
                                          boundary='f3390b58cca85934ac5b277f6ca4798242f088dc',
                                          confirmation='24585071976956e78659e7582da6d638398cd534',
                                          independent='c7a43ad38e0464889e842bf7fbd19a2360237283'),
                      ACLK_Hz=25000000, quantum_divider=500, hardware='NOT_TESTED',
                      scope='Initialized sampled DATA and OE. Numbered packages on separated, settled edges.',
                      cases=rows, package_mutations=read(root/'pin-negatives-verified/results.json'),
                      external_c_programs=official, existing_compiler_optimization_trials=optimization)
    args.output.parent.mkdir(parents=True,exist_ok=True)
    args.output.write_text(json.dumps(result_doc,indent=2)+'\n')

if __name__ == '__main__':
    main()
