import json
import unittest
from tools import test_state_provider_parity as provider


class StateProviderCorpusTests(unittest.TestCase):
    def test_exclusive_decode_empty_fallback_rotations_and_shared_streams(self):
        facts = {
            'states': [
                {'id': 'minecraft:air'},
                {'id': 'minecraft:stone'},
                {'id': 'minecraft:water'},
                {'id': 'minecraft:oak_log', 'properties': {'axis': 'x'}},
                {'id': 'minecraft:oak_log', 'properties': {'axis': 'y'}},
                {'id': 'minecraft:poppy'},
                {'id': 'minecraft:piston'},
                {'id': 'minecraft:furnace'},
                {'id': 'minecraft:dirt'},
                {'id': 'minecraft:wheat'},
                {'id': 'minecraft:lever'},
            ],
            'defaults': {
                'minecraft:air': 0, 'minecraft:stone': 1, 'minecraft:water': 2,
                'minecraft:oak_log': 3, 'minecraft:poppy': 5, 'minecraft:piston': 6,
                'minecraft:furnace': 7, 'minecraft:dirt': 8, 'minecraft:wheat': 9,
                'minecraft:lever': 10,
            },
        }
        resources = {'horizon:provider': '{"id":"stone"}'}
        args = (facts, {'horizon:empty': '{"values":[]}'})
        kwargs = dict(catalog_resources=resources, survival_rules={"minecraft:stone": "Always", "minecraft:water": "Always"})
        fixtures = list(provider.corpus(*args, **kwargs))
        self.assertEqual(fixtures, list(provider.corpus(*args, **kwargs)))
        definitions = [json.loads(f['definition']) for f in fixtures]
        self.assertTrue(any(isinstance(v, dict) and v.get('type') == 'minecraft:simple_state_provider'
                            and isinstance(v.get('state'), dict) and v['state'].get('id') == 'minecraft:stone' for v in definitions))
        self.assertTrue(any(isinstance(v, dict) and v.get('type') == 'minecraft:weighted_state_provider'
                            and v.get('entries') == [] for v in definitions))
        self.assertEqual({f['typed'] for f in fixtures}, {False})
        self.assertEqual({(f['legacy'], f['worldgen']) for f in fixtures}, {(False, False), (True, False), (False, True), (True, True)})
        self.assertEqual({f['fail'] for f in fixtures}, {-1, 0, 1, 2})
        for kind in ['simple_state_provider', 'weighted_state_provider', 'rotated_block_provider',
                     'randomized_int_state_provider', 'noise_provider', 'noise_threshold_provider', 'dual_noise_provider']:
            self.assertTrue(any(isinstance(v, dict) and v.get('type') == 'minecraft:' + kind for v in definitions))
        self.assertTrue(any(isinstance(v, dict) and isinstance(v.get('rules'), list) and 'fallback' in v for v in definitions))
        self.assertFalse(any(isinstance(v, dict) and (v.get('type') == 'copy_properties' or (v.get('type') == 'random_block' and 'blocks' in v)) for v in definitions))
        self.assertTrue(any([2147483647, -2147483648, 2147483647] in f.get('positions', []) for f in fixtures))
        self.assertEqual({f.get('query_fail', -1) for f in fixtures}, {-1, 0, 1, 2})
        self.assertTrue(any(f.get('bounds') == [2147483647, 2, 0] for f in fixtures))
        self.assertTrue(any(json.loads(f["definition"]) == "horizon:provider" for f in fixtures))
        conditions = [rule['if_true'] for v in definitions if isinstance(v, dict) and isinstance(v.get('rules'), list)
                      for rule in v['rules'] if isinstance(rule, dict) and isinstance(rule.get('if_true'), dict)]
        for kind in ['true', 'not', 'all_of', 'any_of', 'inside_world_bounds', 'matching_block_tag',
                     'matching_blocks', 'matching_fluids', 'unobstructed', 'solid', 'replaceable',
                     'has_sturdy_face', 'would_survive']:
            self.assertTrue(any(v.get('type') == kind for v in conditions))
        for kind in ['matching_biomes', 'height_range', 'volume_match']:
            self.assertFalse(any(v.get('type') == kind for v in conditions))
        for direction in ['down', 'up', 'north', 'south', 'west', 'east']:
            self.assertTrue(any(isinstance(v, dict) and v.get('type') == 'minecraft:rotated_block_provider'
                                and v.get('direction') == direction for v in definitions))


if __name__ == '__main__':
    unittest.main()
