from collections import Counter
from pathlib import Path
import tempfile
import unittest
from unittest import mock

from tools import test_density_parity as parity


class DensityRunnerTests(unittest.TestCase):
    def test_failed_reference_verification_removes_previous_success(self):
        with tempfile.TemporaryDirectory() as temp:
            report = Path(temp) / "rust-density-parity/report.json"
            report.parent.mkdir()
            report.write_text('{"previous_success":true}')
            with mock.patch.object(parity.lab, "LOCAL", Path(temp)), mock.patch("sys.argv", ["parity"]), \
                 mock.patch.object(parity.test_rust_parity, "verify_artifacts", side_effect=ValueError("corrupt artifact")):
                with self.assertRaisesRegex(ValueError, "corrupt artifact"):
                    parity.main()
            self.assertFalse(report.exists())

    def test_corpus_replays_valid_graph_references_and_edge_cases(self):
        commands = list(parity.corpus())
        self.assertEqual(commands, list(parity.corpus()))
        counts = Counter(line.split()[0] for line in commands)
        self.assertEqual(len(commands), 6669)
        self.assertEqual(counts, Counter({
            "beard_marker": 2, "beardifier": 24, "binary": 348, "blend_alpha": 2,
            "blend_density": 8, "blend_offset": 2, "blended": 13, "blended_unseeded": 5,
            "blender_empty": 2, "cache_2d": 8, "cache_all_in_cell": 8, "cache_once": 13,
            "choice": 16, "clamp": 31, "const": 114, "end_islands": 8, "flat_cache": 9,
            "info": 1118, "interpolated": 10, "mapped": 149, "noise": 113,
            "noise_direct": 20, "noise_reg": 133, "query": 3687, "reset": 31, "shift": 32,
            "shifta": 21, "shiftb": 15, "shifted": 3, "shifted3": 25, "spline_const": 22,
            "spline_multi": 22, "spline_node": 43, "volume": 423,
            "weird_scaled_sampler": 84, "ygrad": 105,
        }))
        nodes = noises = splines = graphs = 0
        for line in commands:
            fields = line.split()
            op = fields[0]
            if op == "reset":
                self.assertEqual(len(fields), 3)
                int(fields[1])
                self.assertIn(fields[2], ["0", "1"])
                nodes = noises = splines = 0
                graphs += 1
            elif op == "noise_reg":
                self.assertGreaterEqual(len(fields), 4)
                int(fields[2]); count = int(fields[3])
                self.assertGreaterEqual(count, 0)
                self.assertEqual(len(fields), 4 + count)
                for word in fields[4:]:
                    int(word, 16)
                noises += 1
            elif op == "spline_const":
                self.assertEqual(len(fields), 2)
                int(fields[1], 16)
                splines += 1
            elif op == "spline_multi":
                self.assertGreaterEqual(len(fields), 3)
                coord, count = int(fields[1]), int(fields[2])
                self.assertLess(coord, nodes)
                self.assertGreaterEqual(count, 0)
                self.assertEqual(len(fields), 3 + 3 * count)
                for i in range(count):
                    int(fields[3 + 3 * i], 16)
                    int(fields[4 + 3 * i], 16)
                    self.assertLess(int(fields[5 + 3 * i]), splines)
                if count:
                    splines += 1
            elif op == "spline_node":
                self.assertEqual(len(fields), 2)
                self.assertLess(int(fields[1]), splines)
                nodes += 1
            elif op == "const":
                self.assertEqual(len(fields), 2)
                int(fields[1], 16)
                nodes += 1
            elif op == "ygrad":
                self.assertEqual(len(fields), 5)
                int(fields[1]); int(fields[2])
                int(fields[3], 16); int(fields[4], 16)
                nodes += 1
            elif op == "mapped":
                self.assertEqual(len(fields), 3)
                self.assertIn(fields[1], ["abs", "square", "cube", "half_negative", "quarter_negative", "squeeze"])
                self.assertLess(int(fields[2]), nodes)
                nodes += 1
            elif op == "clamp":
                self.assertEqual(len(fields), 4)
                self.assertLess(int(fields[1]), nodes)
                int(fields[2], 16); int(fields[3], 16)
                nodes += 1
            elif op == "binary":
                self.assertEqual(len(fields), 4)
                self.assertIn(fields[1], ["add", "mul", "min", "max"])
                self.assertLess(int(fields[2]), nodes)
                self.assertLess(int(fields[3]), nodes)
                nodes += 1
            elif op == "blend_density":
                self.assertEqual(len(fields), 2)
                arg = int(fields[1])
                self.assertTrue(arg < nodes or arg < noises)
                nodes += 1
            elif op == "choice":
                self.assertEqual(len(fields), 6)
                self.assertLess(int(fields[1]), nodes)
                int(fields[2], 16); int(fields[3], 16)
                self.assertLess(int(fields[4]), nodes)
                self.assertLess(int(fields[5]), nodes)
                nodes += 1
            elif op == "noise":
                self.assertEqual(len(fields), 4)
                self.assertLess(int(fields[1]), noises)
                int(fields[2], 16); int(fields[3], 16)
                nodes += 1
            elif op in ("shift", "shifta", "shiftb"):
                self.assertEqual(len(fields), 2)
                self.assertLess(int(fields[1]), noises)
                nodes += 1
            elif op == "shifted":
                self.assertEqual(len(fields), 5)
                self.assertLess(int(fields[1]), nodes)
                self.assertLess(int(fields[2]), nodes)
                int(fields[3], 16)
                self.assertLess(int(fields[4]), noises)
                nodes += 1
            elif op == "shifted3":
                self.assertEqual(len(fields), 7)
                for index in (1, 2, 3):
                    self.assertLess(int(fields[index]), nodes)
                int(fields[4], 16); int(fields[5], 16)
                self.assertLess(int(fields[6]), noises)
                nodes += 1
            elif op in ("cache_once", "cache_2d", "flat_cache", "cache_all_in_cell"):
                self.assertEqual(len(fields), 2)
                self.assertLess(int(fields[1]), nodes)
                nodes += 1
            elif op == "interpolated":
                self.assertEqual(len(fields), 4)
                self.assertLess(int(fields[1]), nodes)
                int(fields[2]); int(fields[3])
                nodes += 1
            elif op == "noise_direct":
                self.assertIn(fields[1], ["legacy", "xoroshiro"])
                int(fields[2]); int(fields[3]); count = int(fields[4])
                self.assertGreaterEqual(count, 0)
                self.assertEqual(len(fields), 7 + count)
                for word in fields[5:]:
                    int(word, 16)
                nodes += 1
            elif op in ("blended", "blended_unseeded"):
                self.assertEqual(len(fields), 6)
                for word in fields[1:]:
                    int(word, 16)
                nodes += 1
            elif op == "weird_scaled_sampler":
                self.assertEqual(len(fields), 4)
                self.assertLess(int(fields[1]), nodes)
                self.assertLess(int(fields[2]), noises)
                self.assertIn(fields[3], ["type_1", "type_2"])
                nodes += 1
            elif op == "beard_marker":
                self.assertEqual(len(fields), 1)
                nodes += 1
            elif op in ("blend_alpha", "blend_offset"):
                self.assertEqual(len(fields), 1)
                nodes += 1
            elif op == "blender_empty":
                self.assertEqual(len(fields), 2)
                self.assertIn(fields[1], ["0", "1"])
            elif op == "beardifier":
                self.assertGreaterEqual(len(fields), 3)
                pieces = int(fields[1])
                offset = 2 + 8 * pieces
                junction_count = int(fields[offset])
                self.assertGreaterEqual(junction_count, 0)
                self.assertEqual(len(fields), offset + 1 + 3 * junction_count)
                for word in fields[2:]:
                    int(word)
                nodes += 1
            elif op == "end_islands":
                self.assertEqual(len(fields), 1)
                nodes += 1
            elif op == "info":
                self.assertEqual(len(fields), 2)
                self.assertLess(int(fields[1]), nodes)
            elif op == "query":
                self.assertEqual(len(fields), 5)
                self.assertLess(int(fields[1]), nodes)
                for word in fields[2:]:
                    int(word)
            elif op == "volume":
                self.assertEqual(len(fields), 12)
                self.assertLess(int(fields[1]), nodes)
                for word in fields[2:]:
                    int(word)
            else:
                self.fail(f"unknown command {op}")
        self.assertEqual(graphs, 31)


if __name__ == "__main__":
    unittest.main()
