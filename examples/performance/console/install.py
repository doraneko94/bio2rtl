"""Add the performance dispatcher and linked images to a separate Xous source checkout."""
from pathlib import Path
import sys
here=Path(__file__).resolve().parent
cmd=Path(sys.argv[1])/'apps-dabao/dabao-console/src/cmds/test.rs'
files={'performance.rs':here/'performance.rs','perf-pdm.bin':here.parent/'pulse_density_8bit/program.bin',
       'perf-integrator.bin':here.parent/'fixtures/usb_integrator/program.bin',
       'perf-mailbox.bin':here.parent/'serial_mailbox_8bit/program.bin'}
for name,source in files.items():
    target=cmd.with_name(name)
    if target.exists() and target.read_bytes()!=source.read_bytes():sys.exit(f'Existing different {target}')
decl='#[path = "performance.rs"]\nmod performance;'
arm='"perf" => return Ok(Some(performance::run(&tokens.filter(|s| !s.is_empty()).collect::<Vec<_>>()))),'
text=cmd.read_text()
if decl not in text or arm not in text:
    if text.count('match sub_cmd {')!=1 or 'mod performance;' in text or '"perf" =>' in text:
        sys.exit('Ambiguous dispatcher')
    text=decl+'\n'+text.replace('match sub_cmd {','match sub_cmd {\n                '+arm)
for name,source in files.items():cmd.with_name(name).write_bytes(source.read_bytes())
cmd.write_text(text)
