"""Install one module and dispatch arm in a separate Xous build checkout."""
import sys
from pathlib import Path

root = Path(sys.argv[1])
cmd = root / 'apps-dabao/dabao-console/src/cmds/test.rs'
module = cmd.with_name('counter.rs')
data = Path(__file__).with_name('counter.rs').read_bytes()
if module.exists() and module.read_bytes() != data:
    sys.exit('Another counter.rs already exists in this checkout')
image = cmd.with_name('counter_capture.bin')
binary = (Path(__file__).resolve().parents[3] / 'counter_capture_8bit' / 'program.bin').read_bytes()
if image.exists() and image.read_bytes() != binary:
    sys.exit('Another counter_capture.bin already exists in this checkout')
text = cmd.read_text()
anchor = 'match sub_cmd {'
declaration = '#[path = "counter.rs"]\nmod counter;'
dispatch = '"counter" => return Ok(Some(counter::run(&tokens.filter(|s| !s.is_empty()).collect::<Vec<_>>()))),'
if not (declaration in text and dispatch in text):
    if text.count(anchor) != 1 or 'mod counter;' in text or '"counter" =>' in text:
        sys.exit('Ambiguous command dispatcher; inspect checkout')
    text = declaration+'\n'+text.replace(anchor, anchor+'\n                '+dispatch)
    cmd.write_text(text)
module.write_bytes(data)
image.write_bytes(binary)
