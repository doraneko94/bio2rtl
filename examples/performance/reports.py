"""Generate the public selection gallery from machine listings through the normal CLI."""
import argparse
import os
from pathlib import Path
import subprocess
from reference import CASES

ROOT = Path(__file__).resolve().parents[2]
SOURCES = {name: ROOT/'examples/performance'/name/'program.dis' for name in CASES}
SOURCES.update({
    'usb_integrator': ROOT/'examples/performance/fixtures/usb_integrator/program.dis',
    'divider': ROOT/'examples/clock_divider_by4/clock_divider_by4.dis',
    'i2c': ROOT/'examples/i2c_gpio_2bit/i2c-gpio-hw.dis',
    'counter_capture': ROOT/'examples/counter_capture_8bit/program.dis',
    'paired_flags': ROOT/'tests/timing/multiple_gpio/listings/paired_flags.dis',
    'filter': ROOT/'docs/semiconductor-selection/filter/program.dis',
})
for name in ('position', 'watchdog', 'contacts'):
    SOURCES[name] = ROOT/f'tests/spec/acceptance/listings/{name}.dis'

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('out', type=Path)
    parser.add_argument('--cli', default=os.getenv('BIO2RTL', 'bio2rtl'))
    args = parser.parse_args()
    for name, source in SOURCES.items():
        subprocess.run([args.cli, 'spec', source, '-o', args.out/name], check=True)
