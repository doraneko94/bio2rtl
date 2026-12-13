"""Exercise the user-facing fixture CLI with temporary copies of the published inputs."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

EXAMPLES = Path(__file__).resolve().parents[2] / "examples"
PDM = EXAMPLES / "serial_pdm_8bit/vectors.json"
COUNTER = EXAMPLES / "counter_capture_8bit/sequence.csv"


class SimulationFixture(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.work = Path(temp.name)
        self.sim = self.work / "sim"
        self.sim.write_text(
            "#!/bin/sh\ntouch started\necho '[selftest] ID -> PASS'\n"
            "echo '[mon] cyc=1 (1 ps)  gpio_dir: 0x00000000 -> 0x00010000'\n"
        )
        self.sim.chmod(0o755)

    def invoke(self, fixture):
        return subprocess.run(
            [sys.executable, EXAMPLES / "simulate_demo.py", EXAMPLES / "serial_pdm_8bit/program.bin",
             fixture, self.sim, self.work / "run", "--divider", "500", "--quantum-hz", "50000"],
            capture_output=True, text=True,
        )

    def rejected_before_simulation(self, path, inputs, expected):
        result = self.invoke(path)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(str(path), result.stderr)
        self.assertIn(f"inputs={inputs}, expected_data={expected}", result.stderr)
        self.assertNotIn("observations matched", result.stdout)
        self.assertFalse((self.work / "run/started").exists())

    def test_incomplete_or_empty_json(self):
        original = json.loads(PDM.read_text())
        n = len(original["input"])
        for inputs, expected in [(n, n-1), (n, n+1), (n, 0), (0, 0)]:
            with self.subTest(inputs=inputs, expected=expected):
                vectors = dict(original, input=original["input"][:inputs],
                               expected_data=(original["expected_data"] + [0])[:expected])
                path = self.work / "vectors.json"
                path.write_text(json.dumps(vectors))
                self.rejected_before_simulation(path, inputs, expected)

    def test_empty_csv(self):
        path = self.work / "sequence.csv"
        path.write_text(COUNTER.read_text().splitlines()[0] + "\n")
        self.rejected_before_simulation(path, 0, 0)

    def test_checks_last_row_of_variable_length_fixture(self):
        path = self.work / "vectors.json"
        vectors = {"input": [0, 0], "expected_data": [0, 0], "oe": 1 << 16}
        path.write_text(json.dumps(vectors))
        result = self.invoke(path)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("2 settled DATA/OE observations matched", result.stdout)
        vectors["expected_data"][-1] ^= vectors["oe"]
        path.write_text(json.dumps(vectors))
        result = self.invoke(path)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("observation 2/2", result.stderr)
        self.assertNotIn("observations matched", result.stdout)


if __name__ == "__main__":
    unittest.main()
