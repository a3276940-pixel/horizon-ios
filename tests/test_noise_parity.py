from collections import Counter
from pathlib import Path
import tempfile
import unittest
from unittest import mock

from tools import test_noise_parity as parity


class NoiseRunnerTests(unittest.TestCase):
    def test_failed_reference_verification_removes_previous_success(self):
        with tempfile.TemporaryDirectory() as temp:
            report = Path(temp) / "rust-noise-parity/report.json"
            report.parent.mkdir()
            report.write_text('{"previous_success":true}')
            with mock.patch.object(parity.lab, "LOCAL", Path(temp)), mock.patch("sys.argv", ["parity"]), \
                 mock.patch.object(parity.test_rust_parity, "verify_artifacts", side_effect=ValueError("corrupt artifact")):
                with self.assertRaisesRegex(ValueError, "corrupt artifact"):
                    parity.main()
            self.assertFalse(report.exists())

    def test_corpus_replays_both_streams_offsets_and_accumulation_modes(self):
        commands = list(parity.corpus())
        self.assertEqual(commands, list(parity.corpus()))
        counts = Counter(line.split()[0] for line in commands)
        self.assertEqual(len(commands), 6230)
        self.assertGreater(sum(count for name, count in counts.items() if name.endswith(("_query", "_get"))), 1500)
        create_commands = {"improved", "simplex", "perlin_oct", "perlin_amps",
                           "perlin_legacy_blended", "perlin_legacy_nether",
                           "perlinsimplex", "blended_seeded", "normal_create"}
        self.assertEqual({line.split()[1] for line in commands
                          if line.split()[0] in create_commands}, {"legacy", "xoroshiro"})
        self.assertEqual({line.split()[-1] for line in commands if line.startswith("perlin_scaled ")}, {"0", "1"})
        wrapped = {line.split()[1] for line in commands if line.startswith("wrap ")}
        self.assertTrue({"8000000000000000", "7ff0000000000000", "fff0000000000000", "7ff8000000000000", "0000000000000001"} <= wrapped)
        self.assertEqual({line.split()[3] for line in commands if line.startswith("normal_create ")}, {"0", "1"})
        self.assertEqual({line.split()[-1] for line in commands if line.startswith("perlinsimplex_get ")}, {"0", "1"})
        self.assertEqual({line.split()[2] for line in commands if line.startswith("blended_clone ")}, {"legacy", "xoroshiro"})
        self.assertGreater(counts["normal_get"], 0)
        self.assertGreater(counts["blended_compute"], 0)

if __name__ == "__main__":
    unittest.main()
