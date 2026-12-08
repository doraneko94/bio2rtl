//! Compare the original Python object API and its native-backed compatibility entry points.
use super::*;

const CHECK: &str = r#"from pathlib import Path
from tempfile import TemporaryDirectory
import hashlib, json, shutil, sys
from bio2rtl import global_semantic_mapper as mapper, legal_role_synthesis as roles
from bio2rtl.boolean_mapper import BooleanMapper, Cell
from bio2rtl.semantic_projection import A, O
from bio2rtl.pass_manager import default_architecture_passes
from bio2rtl.stage6_generic_certificates import _context
from bio2rtl.tr1um_declarative_mapper import map_project

root, circuit = map(Path, sys.argv[1:])
build = root / 'build'
read = lambda name: json.loads((circuit / name).read_bytes())
digest = lambda path: hashlib.sha256(path.read_bytes()).hexdigest()
report = {}
manual = BooleanMapper({})
opaque = object()
assert manual._new('test') == 'test_0001'
manual._cell('CUSTOM', 'chosen', B='b', Y=opaque, A='a')
manual._cell('DEFAULT', '', first=opaque)
assert manual.cells[-1].pins['first'] is opaque
manual._inv(opaque)
assert manual.cells[-1].pins['A'] is opaque
manual.map(('NOT', ('VAR', 'automatic')))
report['manual_cells'] = {
    'net_count': manual.n,
    'cells': [
        [cell.typ, cell.out, [(pin, 'opaque' if net is opaque else net) for pin, net in cell.pins.items()]]
        for cell in manual.cells
    ],
}
with TemporaryDirectory(dir=build) as dest:
    source = Path(dest) / 'architecture.json'
    recipe = Path(dest) / 'missing-recipe.json'
    for label, contents in [('missing', None), ('invalid', '{"physical_state": [}'),
                            ('valid', '{"physical_state": []}')]:
        if contents is not None:
            source.write_text(contents)
        try:
            map_project(root, dhir_path=source, recipe_cache_path=recipe)
        except FileNotFoundError as error:
            report['architecture_' + label] = [type(error).__name__, Path(error.filename).name]
        except json.JSONDecodeError as error:
            report['architecture_' + label] = [type(error).__name__, error.msg, error.pos]
        else:
            raise AssertionError('mapped a project without an architecture or recipe')
    candidate = read('global_semantic_map_candidate.json')
    # Pin order is visible in Verilog, while the DHIR JSON always sorts its keys.
    for cell in candidate['cells']:
        cell['ports'] = dict(reversed(list(cell['ports'].items())))
    graph = read('neutral_component_graph.json')
    path = Path(dest) / 'candidate.json'
    result = mapper.emit_global_candidate_dhir(root, candidate, graph, filename=path)
    report['candidate'] = [result['cells'], list(result['histogram'].items()),
                           digest(path), digest(root / result['structural_sv'])]
    assert root / result['physical_dhir'] == path
    (root / result['structural_sv']).unlink()
    candidate['cells'].append(candidate['cells'][0])
    try:
        mapper.emit_global_candidate_dhir(root, candidate, graph, filename=path)
    except ValueError as error:
        report['duplicate'] = str(error)
    else:
        raise AssertionError('accepted duplicate cell')
    assert digest(path) == report['candidate'][2]

for op, fn in [('AND', A), ('OR', O)]:
    leaf, opaque = object(), (op, [object()])
    group = [op, [leaf, opaque]]
    other = ['OR' if op == 'AND' else 'AND', [leaf]]
    assert fn(opaque) is opaque and fn(other) is other and fn([op, [leaf]]) is leaf
    combined = fn(group, other, [op, []])
    assert combined[0] == op and all(a is b for a, b in zip(combined[1], [leaf, opaque, other], strict=True))
    report[op] = [fn(), fn([op, []])]
costs = read('physical_dhir_v18_stage7.json')['cells']
table = json.loads((root / 'technology/tr1um_cell_area.json').read_bytes())['cell_area_um2']
for label, area in [('pdk', table), ('integers', {k: 10**25 + i for i, k in enumerate(table)})]:
    mapped = BooleanMapper(area)
    mapped.cells = [Cell(cell['type'], cell['name'], cell['ports']) for cell in costs]
    result = mapped.total_area()
    report['area_' + label] = [type(result).__name__, repr(result)]
ctx = _context(circuit / 'semantic')
assert ctx['tracked'] is ctx['q']['tracked_registers']
assert all(ctx['classes'][int(c['code'])] is c for c in ctx['q']['classes'])
report['context'] = [list(ctx['ti'].items()), list(ctx['ei'].items()), ctx['reachable'],
                     list(ctx['storage']), list(ctx['classes'])]
report['passes'] = [
    [p.name, p.command[1:], p.description, p.optional_patterns,
     [p.classify_failure(text) for text in ('no match', *p.optional_patterns)]]
    for p in default_architecture_passes(root)
]
certs = build / 'generated_certificates'
shutil.copytree(circuit / 'generated_certificates', certs)
try:
    for name in ('direct_state_advance_role', 'shared_counter_increment_role',
                 'event_latch_residual_clear_role', 'shift_clock_role', 'control_branch_roles'):
        path = certs / (name + '.json')
        path.unlink(missing_ok=True)
        try:
            result = getattr(roles, 'emit_' + name)(root)
        except FileNotFoundError as error:
            assert not path.exists()
            report[name] = ['missing', Path(error.filename).name]
        else:
            assert json.loads(path.read_text()) == json.loads(json.dumps(result))
            report[name] = digest(path)
finally:
    shutil.rmtree(certs)
print(json.dumps(report, sort_keys=True))"#;

pub(super) fn check(ctx: &Context, repo: &Path, root: &Path, circuit: &Path) -> Result<()> {
    let circuit = circuit.canonicalize()?;
    for file in [
        "behavioral_quotient.json",
        "legal_product.json",
        "directfsm_table.json",
    ] {
        copy(
            &circuit.join("semantic").join(file),
            &root.join("build/semantic").join(file),
        )?;
    }
    let expected = Context::check_output(ctx.oracle(CHECK, &[root, &circuit])?, true)?;
    let output = Command::new(&ctx.python)
        .current_dir(repo)
        .env("PYTHONPATH", repo)
        .env("BIO2RTL_RUST_FRONTEND", &ctx.binary)
        .env_remove("BIO2RTL_WORKSPACE_CONFIG")
        .args(["-c", CHECK])
        .arg(root)
        .arg(circuit)
        .output()?;
    let actual = Context::check_output(output, true)?;
    let expected: Value = serde_json::from_slice(&expected)?;
    let actual: Value = serde_json::from_slice(&actual)?;
    for (key, value) in expected.as_object().ok_or("missing API results")? {
        if actual.get(key) != Some(value) {
            return Err(format!(
                "{}: {key} differs from the fixed Python API: {} != {value}",
                root.display(),
                actual[key]
            )
            .into());
        }
    }
    Ok(())
}
