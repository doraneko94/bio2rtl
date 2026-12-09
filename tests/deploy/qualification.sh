#!/usr/bin/env bash
# Exercise the normal CLI with the same executable and independently supplied product requirements.
set -euo pipefail
cli=$(realpath "$1")
out=$(realpath -m "$2")
root=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$out"
cd "$out"
image="$root/examples/i2c_gpio_2bit/i2c-gpio-hw.dis"
project="$root/examples/i2c_gpio_2bit/bio2rtl.toml"
db="$root/technology/deployment/devices.json"
cp "$image" renamed.dis
sed 's/i2c-gpio-hw.dis/renamed.dis/' "$project" >renamed.toml
python3 - "$db" <<'PY'
import json,sys
from pathlib import Path
db=json.loads(Path(sys.argv[1]).read_text())
db.append({"part":"unspecified","class":"unknown","source":"fixture without a datasheet"})
Path('extended.json').write_text(json.dumps(db))
db[0]['max_gpio']='32 pins'
Path('invalid-catalog.json').write_text(json.dumps(db))
PY
run() {
    local label=$1 spec=$2
    printf '%s\n' "$spec" >"$label.json"
    "$cli" deploy renamed.dis -c renamed.toml --device-db extended.json --requirements "$label.json" -o "$label"
}
# Scalability/qualification probe. These requirements do not participate in RTL generation.
run fast '{"source":"qualification sweep","bus_hz":1000000,"function":"i2c-gpio-expander"}'
run slow '{"source":"qualification sweep","bus_hz":100000,"function":"i2c-gpio-expander"}'
run low_v '{"source":"qualification sweep","io_mv":1800}'
run fixed_limit '{"source":"qualification sweep","min_signal_pins":16,"function":"i2c-gpio-expander"}'
run more_pins '{"source":"qualification sweep","min_signal_pins":7}'
run deadline '{"source":"qualification sweep","max_response_ns":100}'
run relaxed '{"source":"qualification sweep","max_response_ns":10000}'
"$cli" deploy "$image" -o original --device-db extended.json
"$cli" deploy "$root/examples/serial_pattern_1101/serial_pattern_1101.dis" --device-db extended.json -o pattern
# Use a misleading project name and an independent, test-only fixed-function catalog.
cp "$root/examples/serial_pattern_1101/serial_pattern_1101.dis" clock_divider_by4.dis
sed 's/serial_pattern_1101/clock_divider_by4/g' "$root/examples/serial_pattern_1101/bio2rtl.toml" >other.toml
cat >other-devices.json <<'JSON'
[
  {"part":"fixture-1101","class":"fixed-function","source":"test fixture","fixed_signal_pins":2,"function":"pattern-source","properties":{"bits":["1101"]}},
  {"part":"fixture-1110","class":"fixed-function","source":"test fixture","fixed_signal_pins":2,"function":"pattern-source","properties":{"bits":["1110"]}}
]
JSON
printf '%s\n' '{"source":"test contract","function":"pattern-source","properties":{"bits":"1101"}}' >other-product.json
"$cli" deploy clock_divider_by4.dis -c other.toml --device-db other-devices.json -o undeclared
"$cli" deploy clock_divider_by4.dis -c other.toml --device-db other-devices.json --requirements other-product.json -o declared
if "$cli" deploy renamed.dis -c renamed.toml --max-pins 5 --requirements more_pins.json -o impossible; then exit 1; fi
if "$cli" deploy renamed.dis -c renamed.toml --device-db invalid-catalog.json -o bad_catalog; then exit 1; fi
if run wrong_pad '{"source":"wiring conflict","pad_kinds":{"17":"push_pull_output"}}'; then exit 1; fi
if run bad_speed '{"source":"invalid units","bus_hz":0}'; then exit 1; fi
python3 - <<'PY'
import json
from pathlib import Path
from html.parser import HTMLParser
class Embedded(HTMLParser):
    def __init__(self):
        super().__init__(); self.inside=False; self.data=[]
    def handle_starttag(self,tag,attrs):
        if tag=='pre': self.inside=True
        assert tag not in ('script','iframe','link')
    def handle_endtag(self,tag):
        if tag=='pre': self.inside=False
    def handle_data(self,data):
        if self.inside:self.data.append(data)
def load(name):
    r=json.loads(Path(name,'report.json').read_text())
    parser=Embedded();parser.feed(Path(name,'report.html').read_text())
    assert json.loads(''.join(parser.data))==r
    return r
def part(r,name):
    return next(c for c in r['candidates'] if c['part']==name)
reports={n:load(n) for n in ('original','fast','slow','low_v','more_pins','fixed_limit','deadline','relaxed','pattern')}
for n,r in reports.items():
    if n!='pattern':
        assert r['portable_rtl']==reports['original']['portable_rtl']
        assert r['firmware_sha256']==reports['original']['firmware_sha256']
    assert part(r,'unspecified')['status']=='UNDETERMINED'
assert part(reports['fast'],'TCA9534')['status']=='INCOMPATIBLE'
assert part(reports['slow'],'TCA9534')['status']=='CONDITIONAL'
assert part(reports['original'],'TCA9534')['status']=='UNDETERMINED'
assert part(reports['low_v'],'LFE5U-85F-6BG381C')['status']=='INCOMPATIBLE'
assert part(reports['more_pins'],'ATtiny402')['status']=='INCOMPATIBLE'
for name,ns in [('deadline',100),('relaxed',10000)]:
    assert f'within {ns} ns' in part(reports[name],'RP2040')['reason']
assert part(reports['original'],'TR-1um')['reason']!=part(reports['pattern'],'TR-1um')['reason']
assert reports['original']['specification']['tr1um']['value']['core']['by_type']['DFFR']==21
assert len(reports['pattern']['specification']['state']['value'])==7
assert part(reports['more_pins'],'ATtiny402')['interface_fit']['class']=='C'
assert part(reports['fast'],'TCA9534')['interface_fit']['class']=='C'
assert part(reports['slow'],'TCA9534')['interface_fit']['class']=='D'
assert part(reports['original'],'unspecified')['interface_fit']['class']=='D'
assert part(reports['original'],'RP2040')['interface_fit']['class']=='B'
def criterion(report, device, metric):
    return next(row for row in part(report,device)['comparisons'] if row['metric']==metric)
for name,hz,result in [('fast',1000000,'CONFLICT'),('slow',100000,'WITHIN_LIMIT')]:
    c=criterion(reports[name],'TCA9534','Bus rate')
    assert (c['required_or_used'],c['capability'],c['unit'],c['result'])==(hz,400000,'Hz',result)
c=criterion(reports['more_pins'],'ATtiny402','Signal pins')
assert (c['required_or_used'],c['capability'],c['result'])==(7,6,'CONFLICT')
c=criterion(reports['low_v'],'LFE5U-85F-6BG381C','I/O supply')
assert (c['required_or_used'],c['capability'],c['result'])==(1800,[3300,3300],'CONFLICT')
c=criterion(reports['deadline'],'RP2040','End-to-end response')
assert (c['required_or_used'],c['capability'],c['result'])==(100,None,'UNKNOWN')
assert criterion(reports['original'],'unspecified','Signal pins')['result']=='UNKNOWN'
assert criterion(reports['fixed_limit'],'MCP23008','Signal pins')['result']=='CONFLICT'
assert criterion(reports['slow'],'MCP23008','Direction-controlled GPIO')['capability']==8
assert criterion(reports['slow'],'MCP23008','Direction-controlled GPIO')['required_or_used']==2
assert criterion(reports['slow'],'SN74HC393','Direction-controlled GPIO')['result']=='CONFLICT'
assert criterion(reports['slow'],'LFE5U-85F-6BG381C','Signal pins')['capability']==205
assert criterion(reports['slow'],'xc7a100tcsg324-1','Signal pins')['capability']==210
assert criterion(reports['slow'],'Baochip-1x','BIO instruction RAM')['required_or_used']==Path('slow/program.bin').stat().st_size
assert criterion(reports['slow'],'Baochip-1x','BIO instruction RAM')['capability']==4096
assert part(reports['more_pins'],'ATtiny402')['screening']=='EXCLUDED'
assert part(reports['deadline'],'ATtiny402')['screening']=='NEEDS_DATA'
assert part(reports['original'],'ATtiny402')['screening']=='CANDIDATE'
undeclared, declared = load('undeclared'), load('declared')
assert all(c['screening']=='NEEDS_DATA' for c in undeclared['candidates'])
assert part(declared,'fixture-1101')['screening']=='CANDIDATE'
assert part(declared,'fixture-1110')['screening']=='EXCLUDED'
for r in (undeclared, declared):
    assert r['project']=='clock_divider_by4'
    assert r['firmware_sha256']==reports['pattern']['firmware_sha256']
    assert r['portable_event_equivalence']['status']=='NOT_TESTED'
assert undeclared['portable_rtl']==declared['portable_rtl']
assert criterion(declared,'fixture-1101','Function')['required_or_used_source']=='product_requirements.value.function'
assert criterion(declared,'fixture-1110','bits')['result']=='CONFLICT'
assert 'Unspecified (fixed-function matching unavailable)' in Path('undeclared/report.html').read_text()
assert 'Matches declared function pattern-source' in Path('declared/report.html').read_text()
assert 'requires 1800 mV, device supports 3300 mV' in Path('low_v/report.html').read_text()
for n in reports:
    print(n, {p:part(reports[n],p)['status'] for p in ['ATtiny402','TCA9534','LFE5U-85F-6BG381C','unspecified']})
PY
