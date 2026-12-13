"""Export the public examples from one offline selection run."""
import argparse
import json
from pathlib import Path
from shutil import copyfile
import sys

SPEC = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(SPEC / "circuits" / "reconstruction"), str(SPEC / "circuits"), str(SPEC / "production")]
from evidence import export_examples
from publish_mapping import export_case
from publish_reports import export


def publish(run, docs):
    cases = docs / "chip-selection"
    functions = cases / "functional-mapping"
    export_examples(run, functions)
    export_case(run, "held-out/9", functions / "credits")
    for name, key, listing in (("hold6", "independent/1", "program.dis"), ("parallel", "parallel", "parallel.dis"),
                               ("meter", "meter", "meter.dis"), ("pwm", "pwm", "program.dis")):
        export(run / key, cases / name, cases / name / listing)
    publish_products(run, docs)


def publish_products(run, docs):
    products = docs / "semiconductor-selection"
    examples = docs.parent / "examples"
    export(run / "divider4", products / "divider4", examples / "clock_divider_by4/clock_divider_by4.dis")
    export(run / "i2c", products / "i2c", examples / "i2c_gpio_2bit/i2c-gpio-hw.dis")

    # Publish the exact report tables for the large program, plus the source to
    # regenerate its multi-megabyte word equations and verification section.
    dest = products / "filter"
    dest.mkdir(parents=True, exist_ok=True)
    copyfile(run / "input/scale/filter/4096/program.dis", dest / "program.dis")
    copyfile(run / "filter/architecture.svg", dest / "architecture.svg")
    report = json.loads((run / "filter/report.json").read_bytes())
    (dest / "selection.json").write_text(json.dumps(report["semiconductor_selection"], indent=2) + "\n")
    page = (run / "filter/report.html").read_text()
    write_filter_excerpt(page, dest)


def write_filter_excerpt(page, dest):
    # Keep the selection excerpt offline and route the detailed analysis link
    # to the complete archived report already published for this image.
    start=page.index("<section id='details'>")
    tail=page.index("</section></main><script>",start)
    html=page[:start]+"<section id='details'><h2>Detailed analysis</h2><p><a href='../../performance/reports/filter/report.html'>Full report and equations</a> · <a href='selection.json'>Selection JSON</a></p>"+page[tail:]
    (dest/"selection.html").write_text(html)



if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("run", type=Path)
    p.add_argument("docs", type=Path)
    p.add_argument("--products-only", action="store_true")
    args = p.parse_args()
    (publish_products if args.products_only else publish)(args.run, args.docs)
