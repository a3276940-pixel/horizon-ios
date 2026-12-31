#!/usr/bin/env python3
"""Compare initial state-provider codecs, choices and optional sampling."""
import argparse
import hashlib
import json
import os
import queue
import threading
from pathlib import Path
import platform
import subprocess
import random
import zipfile
try:
    from . import lab, test_rust_parity as base, test_worldgen_parity as worldgen, test_biome_temperature_parity as temperature, test_material_condition_parity as material, test_block_survival_parity as survival
except ImportError:
    import lab
    import test_rust_parity as base
    import test_worldgen_parity as worldgen
    import test_biome_temperature_parity as temperature
    import test_material_condition_parity as material, test_block_survival_parity as survival


def state_name(value):return value['Name'] if 'Name' in value else value['id']

def state_properties(value):return value.get('Properties', value.get('properties', {}))

def corpus(facts,tags,provider_resources=None,catalog_resources=None,fluid_tags=None,biomes=None,biome_tags=None,support_states=None,survival_rules=None):
    def cases(definition,states=None,repeats=1,wide=False,fail=-1):
        if states is None:states=list(facts['defaults'].values())[:6]
        for legacy,worldgen in ([(False,False),(True,False),(False,True),(True,True)] if wide else [(False,False)]):
            yield {'definition':json.dumps(definition,separators=(',',':')),'typed':False,'legacy':legacy,'worldgen':worldgen,'seed':-1 if legacy else 0x123456789abcdef,'states':states,'repeats':repeats,'fail':fail}
    def sid(name):return facts['defaults']['minecraft:'+name]
    def state(index):return facts['states'][index]
    def block_state(name):return state(sid(name))
    def simple(value):return {'type':'minecraft:simple_state_provider','state':value}
    def weighted(entries):return {'type':'minecraft:weighted_state_provider','entries':entries}
    def rotated(value,**extra):
        v={'type':'minecraft:rotated_block_provider','state':value};v.update(extra);return v
    def randomized(source,property_name,values):
        return {'type':'minecraft:randomized_int_state_provider','source':source,'property':property_name,'values':values}
    def noise_provider(kind,seed,noise,scale,states_value=None,**extra):
        value={'type':'minecraft:'+kind,'seed':seed,'noise':noise,'scale':scale}
        if kind=='noise_provider':
            value['states']=states_value if states_value is not None else [block_state(n) for n in ['stone','water','oak_log','poppy','piston','furnace']]
        elif kind=='noise_threshold_provider':
            value.update({'threshold':0.0,'high_chance':0.5,'default_state':block_state('stone'),
                'low_states':[block_state('water'),block_state('dirt')],
                'high_states':[block_state('oak_log'),block_state('poppy'),block_state('piston')]})
        else:
            value.update({'states':states_value if states_value is not None else [block_state(n) for n in ['stone','water','oak_log','poppy','piston','furnace','dirt']],
                'variety':[1,5],'slow_noise':{'firstOctave':-4,'amplitudes':[1.0,1.0]},'slow_scale':scale})
        value.update(extra);return value
    def rule_based(rules,fallback=None,include_fallback=True):
        value={'rules':rules}
        if include_fallback:value['fallback']=simple(block_state('water')) if fallback is None else fallback
        return value
    def rule(predicate,provider):return {'if_true':predicate,'then':provider}
    def predicate_cases(predicate, states=None, wide=True, positions=None, then_provider=None, fallback_provider=None):
        positions=rule_positions if positions is None else positions
        if states is None:states=[0]*len(positions)
        then_provider=simple(block_state('stone')) if then_provider is None else then_provider
        fallback_provider=simple(block_state('water')) if fallback_provider is None else fallback_provider
        definition=rule_based([rule(predicate,then_provider)],fallback_provider)
        for f in cases(definition,states,wide=wide):
            f=dict(f,positions=positions)
            yield f
            yield dict(f,query_fail=1,fail=1)

    all_states=list(range(len(facts['states'])))
    base_states=[block_state('stone'),block_state('water'),block_state('oak_log')]
    # Every pinned state through the actual 1.21.5 simple, weighted,
    # randomized_int (absent property is a no-op) and rotated providers.
    for index,value in enumerate(facts['states']):
        yield from cases(simple(value),[index])
        yield from cases(weighted([{'data':value,'weight':1}]),[index])
        yield from cases(randomized(simple(value),'',0),[index])
        yield from cases(rotated(value),[index])
    # A raw block state object is not a BlockStateProvider in 1.21.5.
    for value in facts['states'][:8]:
        yield from cases(value,[0])
    # Block defaults through raw simple and weighted providers.
    for name,index in facts['defaults'].items():
        value=facts['states'][index]
        yield from cases(simple(value),[index])
        yield from cases(weighted([{'data':value,'weight':1}]),[index])
    # 1.21.5 has no block_state_provider registry: named provider references and
    # tag/random_block providers are rejected; valid raw providers are inline.
    for name in ['minecraft:stone','stone','missing']:
        yield from cases(name,[0],wide=False)
    # Weighted state provider weights.
    def entries(weights):return [{'data':value,'weight':weight} for value,weight in zip(base_states,weights)]
    for weights in [[],[0],[1],[100],[0,0,0],[0,1,0],[1,0,2],[2147483647],[2147483647,1],[-1],[1.9],[4294967297],[True],[None]]:
        yield from cases(weighted(entries(weights)),repeats=5,wide=True)
    # Simple state provider state objects and BlockState.CODEC leniency.
    for value in ['missing','stone',{'id':'water','properties':{'level':'+01'}},
            {'id':'oak_log','properties':{'axis':'z'}},None,False,1,[],{},
            {'Name':'minecraft:missing'},{'Name':'minecraft:water','Properties':{'level':'bad'}},
            {'Name':'minecraft:water','Properties':{'level':'+01'}},
            {'Name':'stone'},
            {'Name':'minecraft:oak_log','Properties':{'axis':'x','bogus':'x'}},
            {'Name':'minecraft:oak_log','Properties':[]}]:
        yield from cases(simple(value),wide=True)
    # Unknown fields are ignored by every raw provider codec.
    for provider in [simple(block_state('stone')),weighted(entries([1,2,3])),
            randomized(simple(block_state('water')),'level',2)]:
        for name in ['stone','missing']:
            yield from cases(dict(provider,id=name),wide=True)
    # Rotated block provider: only `state` exists; properties and other fields
    # are ignored and random axis selection always consumes nextInt(3).
    for direction in ['down','up','north','south','west','east','UP','missing',None,False,1]:
        for value in [block_state('oak_log'),block_state('stone'),{'Name':'minecraft:oak_log','Properties':{'axis':'x'}}]:
            yield from cases(rotated(value,direction=direction),repeats=2,wide=True)
    for value in ['missing',{'id':'oak_log'},None,False,1,[],{}, {'Name':'minecraft:missing'}]:
        yield from cases(rotated(value),wide=True)
    # Randomized int state provider: every bundled integer property and
    # missing/non-integer properties, ranges and nested transforms.
    integers={tuple(v) for v in facts.get('integers',[])}
    domains={}
    for value in facts['states']:
        for name,prop in state_properties(value).items():domains.setdefault((state_name(value),name),set()).add(prop)
    for block,property_name in sorted(integers):
        values=sorted(map(int,domains[(block,property_name)]))
        source=weighted([{'data':{'Name':block},'weight':1},{'data':block_state('stone'),'weight':1},{'data':block_state('water'),'weight':1}])
        for value in [values[0],values[-1],values[0]-1,values[-1]+1,{'type':'uniform','min_inclusive':values[0]-1,'max_inclusive':values[-1]+1}]:
            yield from cases(randomized(source,property_name,value),repeats=3,wide=True)
    random_source=weighted([{'data':block_state(n),'weight':1} for n in ['stone','oak_log','water','wheat','lever']])
    for property_name in ['missing','axis','level','age','power','distance','',None,False]:
        for value in [0,1,-1,{'type':'uniform','min_inclusive':0,'max_inclusive':31}]:
            for f in cases(randomized(random_source,property_name,value),list(facts['defaults'].values()),wide=True):
                yield f
                yield dict(f,fail=0)
    for source in [{'id':'oak_log'},'oak_log',None,False,weighted([]),{'type':'missing'},{'type':'minecraft:simple_state_provider'}]:
        for property_name in ['age','']:
            yield from cases(randomized(source,property_name,0),repeats=2,wide=True)
    for depth in [1,2,8,32,64]:
        source=weighted([{'data':block_state('stone'),'weight':1},{'data':block_state('oak_log'),'weight':1}])
        for _ in range(depth):source=randomized(source,'level',2)
        yield from cases(source,repeats=2,wide=True)
    # Noise based providers (raw firstOctave/amplitudes parameters).
    noise_positions=[[0,0,0],[1,1,1],[-1,-64,-1],[17,-63,-33],[30000000,319,-30000000],
        [2147483647,-2147483648,2147483647],[16777217,65,-16777217]]
    rng=random.Random(7581)
    noise_positions += [[rng.randrange(-30000000,30000000),rng.randrange(-2032,2032),rng.randrange(-30000000,30000000)] for _ in range(9)]
    def noise_cases(definition,wide=True):
        for f in cases(definition,[0]*len(noise_positions),wide=wide):
            yield dict(f,positions=noise_positions)
    parameters=[
        {'firstOctave':-3,'amplitudes':[1.0,1.0,1.0]},
        {'firstOctave':-32,'amplitudes':[1.0]},
        {'firstOctave':32,'amplitudes':[1.0]},
        {'firstOctave':0,'amplitudes':[1000.0]},
        {'firstOctave':-1,'amplitudes':[0.0,0.0]},
    ]
    for kind in ['noise_provider','noise_threshold_provider','dual_noise_provider']:
        for noise in parameters:
            for scale in [0.01,0.5,1.0,1e-45,3.4028234663852886e38]:
                for seed in [0,-1,9223372036854775807]:
                    definition=noise_provider(kind,seed,noise,scale)
                    yield from noise_cases(definition)
    template=noise_provider('noise_provider',0,{'firstOctave':0,'amplitudes':[1.0]},0.1,
        [block_state('stone'),block_state('water'),block_state('oak_log')])
    for seed in [18446744073709551617,-18446744073709551617,1e100,-1e100,1.9,-1.9,0.9,-0.9,True,None,'1']:
        yield from noise_cases(dict(template,seed=seed))
    for scale in [0,-0.0,-1,1e-50,1e100,None,True,'0.1']:
        yield from noise_cases(dict(template,scale=scale),False)
    for noise in [{'firstOctave':33},{'firstOctave':-33},{'firstOctave':0,'amplitudes':None},
            {'firstOctave':0,'amplitudes':[]},{'firstOctave':0,'amplitudes':[-1.0]},
            {'firstOctave':0,'amplitudes':'x'},None,False,{},
            {'base_octave':0,'octave_count':1,'amplitude_modifiers':[1.0]}]:
        yield from noise_cases(dict(template,noise=noise),False)
    for states_value in [[],['minecraft:missing'],None,False,'stone',
            [{'Name':'minecraft:water','Properties':{'level':'1'}}],[{'id':'water'}]]:
        yield from noise_cases(dict(template,states=states_value),False)
    for variety in [1,64,[1,1],[64,64],[1,64],{'min_inclusive':2,'max_inclusive':7},[0,2],[2,1],[1,65],[],[1],False,None]:
        yield from noise_cases(dict(template,type='minecraft:dual_noise_provider',variety=variety,
            slow_noise={'firstOctave':0,'amplitudes':[1000.0]},slow_scale=0.25),False)
    for threshold in [-1,-0.0,0,1,-1.1,1.1,None]:
        for chance in [-0.0,0,0.5,1,2,None]:
            yield from noise_cases(dict(template,type='minecraft:noise_threshold_provider',
                threshold=threshold,high_chance=chance,default_state=block_state('stone'),
                low_states=[block_state('water')],high_states=[block_state('poppy')]),False)
    # Rule-based state providers (raw RuleBasedBlockStateProvider: fallback and
    # ordered rules, 1.21.5 BlockPredicate JSON).
    true={'type':'true'}
    false={'type':'not','predicate':true}
    inside={'type':'inside_world_bounds'}
    noop=simple(block_state('air'))
    rule_positions=[[17,y,-33] for y in [-2147483648,-65,-64,-63,0,318,319,320,2147483647]]
    predicates=[true,false,inside,{'type':'all_of','predicates':[]},{'type':'any_of','predicates':[]},
        {'type':'all_of','predicates':[false,inside]}, {'type':'all_of','predicates':[inside,false]},
        {'type':'any_of','predicates':[true,inside]}, {'type':'any_of','predicates':[inside,true]}]
    predicates += [{'type':'inside_world_bounds','offset':[0,y,0]} for y in [-16,-15,-1,0,1,15,16,100]]
    choices=[simple(block_state('water')),
        weighted([{'data':block_state('stone'),'weight':1},{'data':block_state('water'),'weight':2}]),
        rotated(block_state('oak_log')),
        randomized(simple(block_state('water')),'level',{'type':'uniform','min_inclusive':0,'max_inclusive':16}),
        simple(block_state('oak_log'))]
    for predicate in predicates:
        for choice in choices:
            for fallback in [None,weighted([]),simple(block_state('oak_log'))]:
                definition=rule_based([rule(predicate,choice),rule(inside,noop),
                    rule(false,randomized(noop,'age',0))],fallback)
                for f in cases(definition,[0]*len(rule_positions),wide=True):
                    f=dict(f,positions=rule_positions)
                    yield f
                    yield dict(f,query_fail=0)
                    yield dict(f,query_fail=2)
                    yield dict(f,fail=0)
    for rules in [[],None,False,[{}],[{'if_true':true}],[{'then':noop}],
            [{'if_true':false,'then':{'type':'missing'}}],
            [{'if_true':{'type':'missing'},'then':noop}]]:
        for fallback in [None,weighted([]),simple(block_state('stone')),'stone',{'type':'missing'}]:
            yield from cases(rule_based(rules,fallback),wide=True)
    for depth in [1,2,8,32,64]:
        predicate=true
        for _ in range(depth):predicate={'type':'not','predicate':predicate}
        yield from cases(rule_based([rule(predicate,simple(block_state('stone')))],simple(block_state('water'))),wide=True)
    # inside_world_bounds offsets and world bounds.
    for bounds in [[0,1,0],[2147483647,2,0],[-2147483648,384,63]]:
        for f in cases(rule_based([rule(inside,simple(block_state('stone')))],simple(block_state('water'))),
                [0]*len(rule_positions),wide=True):
            yield dict(f,bounds=bounds,positions=rule_positions)
    for offset in [None,[0,0,0],[0,15,0],[0,-15,0],[0,16,0],[0,-16,0],[100,0,0],
            [1.9,0,0],[],False,{}]:
        yield from predicate_cases({'type':'inside_world_bounds','offset':offset})
    # matching_block_tag and matching_blocks.
    for tag in [*sorted(tags),'missing',':','#minecraft:logs','UPPERCASE',None,False]:
        yield from predicate_cases({'type':'matching_block_tag','tag':tag},list(facts['defaults'].values()),wide=False)
    for offset in [[0,0,0],[16,-16,1],[-2147483648,0,-2147483648],[17,0,0],[],None]:
        yield from predicate_cases({'type':'matching_block_tag','tag':'minecraft:logs','offset':offset})
    for name in facts['defaults']:
        matching=[i for i,v in enumerate(facts['states']) if state_name(v)==name]
        states=sorted(set(matching+[0,len(facts['states'])-1]))
        for blocks in [name,[name]]:
            yield from predicate_cases({'type':'matching_blocks','blocks':blocks},states,wide=False)
    for blocks in [*['#'+name for name in sorted(tags)],[],['stone','water','stone'],'#missing',
            ['#minecraft:logs'],['missing'],['stone',None],None,False,{}]:
        yield from predicate_cases({'type':'matching_blocks','blocks':blocks},list(facts['defaults'].values()),wide=False)
    # matching_fluids.
    for fluids in ['empty','flowing_water','water','flowing_lava','lava',
            *['#'+name for name in sorted(fluid_tags or {})],[],['water','water','flowing_lava'],
            'missing','#missing',['#minecraft:water'],False,None]:
        yield from predicate_cases({'type':'matching_fluids','fluids':fluids},all_states,wide=False)
    # unobstructed predicates and their ignored offset.
    for offset in [None,[0,0,0],[1,-1,16],[17,18,-19],[2147483647,-2147483648,2147483647],
            [4294967297,0,0],[1.9,-1.9,0],[],[1],[1,2,3,4],False,{}]:
        predicate={'type':'unobstructed','offset':offset}
        for condition in [predicate,{'type':'not','predicate':predicate},
                {'type':'all_of','predicates':[inside,predicate]}]:
            for f in predicate_cases(condition):
                yield dict(f,unobstructed=True)
                yield dict(f,unobstructed=False)
    # solid and replaceable predicates across every state and offset validation.
    for kind in ['solid','replaceable']:
        for offset in [None,[0,0,0],[16,-16,1],[-2147483648,0,0],[17,0,0],[],[0,0],False,[1.9,0,0]]:
            predicate={'type':kind,'offset':offset}
            definition=rule_based([rule(predicate,simple(block_state('stone')))],simple(block_state('water')))
            for f in cases(definition,all_states,wide=False):
                yield dict(f,positions=rule_positions)
            for f in cases(definition,[0,1],wide=True):
                yield dict(f,positions=rule_positions)
                yield dict(f,positions=rule_positions,fail=0)
                yield dict(f,positions=rule_positions,fail=1)
        for condition in [{'type':'all_of','predicates':[false,{'type':kind}]},
                {'type':'any_of','predicates':[true,{'type':kind}]},
                {'type':'not','predicate':{'type':kind}},
                {'type':'all_of','predicates':[inside,{'type':kind}]}]:
            definition=rule_based([rule(condition,noop),rule({'type':kind},simple(block_state('stone')))],simple(block_state('water')))
            for f in cases(definition,list(facts['defaults'].values()),wide=True):
                yield dict(f,positions=rule_positions)
                yield dict(f,positions=rule_positions,fail=0)
                yield dict(f,positions=rule_positions,fail=2)
    # has_sturdy_face across cached and dynamic support states.
    valid_directions=['down','up','north','south','west','east']
    valid_offsets={None,json.dumps([0,0,0]),json.dumps([-2147483648,0,0]),json.dumps([1.9,0,0])}
    for direction in [*valid_directions,'UP','missing',None,False,1]:
        for offset in [None,[0,0,0],[16,-16,1],[-2147483648,0,0],[17,0,0],[],[1.9,0,0]]:
            condition={'type':'has_sturdy_face','direction':direction,'offset':offset}
            definition=rule_based([rule(condition,simple(block_state('stone')))],simple(block_state('water')))
            valid=direction in valid_directions and json.dumps(offset) in valid_offsets
            for f in cases(definition,all_states if valid else [0],wide=False):
                yield dict(f,positions=rule_positions)
            for f in cases(definition,[0,1],wide=True):
                yield dict(f,positions=rule_positions,fail=0)
    support_states=all_states if support_states is None else support_states
    support_ids=set(support_states)
    dynamic_support_states=[value for value in all_states if value not in support_ids]
    for direction in valid_directions:
        definition=rule_based([rule({'type':'has_sturdy_face','direction':direction},simple(block_state('stone')))],simple(block_state('water')))
        if dynamic_support_states:
            for f in cases(definition,dynamic_support_states,wide=True):
                for failure in [0,1,2]:
                    yield dict(f,query_fail=failure,positions=rule_positions)
        for condition in [{'type':'all_of','predicates':[false,{'type':'has_sturdy_face','direction':direction}]},
                {'type':'any_of','predicates':[true,{'type':'has_sturdy_face','direction':direction}]},
                {'type':'not','predicate':{'type':'has_sturdy_face','direction':direction}}]:
            definition=rule_based([rule(condition,noop),
                rule({'type':'has_sturdy_face','direction':direction},simple(block_state('stone')))],simple(block_state('water')))
            for f in cases(definition,support_states[::17],wide=True):
                yield f
                yield dict(f,fail=1)
    # would_survive: every supported candidate state, each neighbor state
    # against behavior representatives, brightness, offsets and composition.
    if survival_rules:
        representatives={}
        neighbors=[facts['defaults'][name] for name in
            ['minecraft:air','minecraft:stone','minecraft:pale_moss_carpet','minecraft:shulker_box','minecraft:moving_piston']
            if name in facts['defaults']]
        def survival_provider(condition):
            return rule_based([rule(condition,simple(block_state('stone')))],simple(block_state('water')))
        for index,value in enumerate(facts['states']):
            name=state_name(value)
            rule_name=survival_rules.get(name)
            if rule_name is None:continue
            key=survival.behavior_key(rule_name,value)
            representatives.setdefault(key,index)
            yield from cases(survival_provider({'type':'would_survive','state':value}),neighbors)
        for index in representatives.values():
            value=facts['states'][index]
            name=state_name(value)
            yield from cases(survival_provider({'type':'would_survive','state':value}),all_states)
            if survival_rules[name] in ['Crop','PitcherCrop','Mushroom']:
                for brightness in [-2147483648,-1,0,7,8,9,12,13,14,15,2147483647]:
                    for f in cases(survival_provider({'type':'would_survive','state':value}),all_states[::7],wide=True):
                        f=dict(f,positions=rule_positions)
                        yield dict(f,brightness=brightness)
                        yield dict(f,brightness=brightness,query_fail=0)
                        yield dict(f,brightness=brightness,fail=0)
            for offset in [[-16,0,16],[16,-16,0],[17,0,0],[-17,0,0],[0,0],None,'bad']:
                condition={'type':'would_survive','state':value,'offset':offset}
                for f in cases(survival_provider(condition),neighbors,wide=True):
                    f=dict(f,positions=rule_positions)
                    yield f
                    yield dict(f,positions=rule_positions,fail=0)
                    yield dict(f,positions=rule_positions,query_fail=0)
            condition={'type':'would_survive','state':value}
            for combined in [{'type':'all_of','predicates':[false,condition]},
                    {'type':'any_of','predicates':[true,condition]},
                    {'type':'not','predicate':condition},
                    {'type':'all_of','predicates':[inside,condition]}]:
                definition=rule_based([rule(combined,noop),rule(condition,simple(block_state('stone')))],simple(block_state('water')))
                for f in cases(definition,neighbors,wide=True):
                    f=dict(f,positions=rule_positions)
                    yield f
                    yield dict(f,positions=rule_positions,fail=1)
        for value in ['stone','minecraft:water',{'Name':'minecraft:ladder','Properties':{'facing':'east'}},
                {'Name':'minecraft:water','Properties':{'level':'+01'}},'missing',{},None,False,[],
                {'Name':'minecraft:pale_moss_carpet','Properties':{'bottom':'bad'}},
                {'Name':'minecraft:missing'},{'id':'water'}]:
            yield from cases(survival_provider({'type':'would_survive','state':value}),neighbors,wide=True)
        yield from cases(survival_provider({'type':'would_survive'}),neighbors)
    # Invalid raw provider roots and codec boundaries.
    for name in [*(catalog_resources or {}),'horizon:unknown','minecraft:stone','STONE',':']:
        yield from cases(name,repeats=2,wide=True)
    for definition in [None,False,1,[],{}, {'type':'unknown'}, {'type':'minecraft:missing'},
            {'type':False}, {'type':'simple'}, {'type':'random_block'}, {'type':'weighted'},
            {'type':'minecraft:simple_state_provider'}, {'type':'minecraft:weighted_state_provider'},
            {'type':'minecraft:weighted_state_provider','entries':[]},
            {'type':'minecraft:rotated_block_provider'}, {'type':'minecraft:rule_based'}]:
        yield from cases(definition)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--prepare',action='store_true')
    parser.add_argument('--resume',action='store_true',help='Reuse stages only after verifying input, executable and output hashes')
    args=parser.parse_args()
    build=lab.LOCAL/'rust-state-provider-parity';build.mkdir(parents=True,exist_ok=True)
    report_path=build/'report.json';report_path.unlink(missing_ok=True)
    checkpoint_path=build/'run-state.json'
    if args.prepare:lab.prepare()
    lock,jars,libraries=base.verify_artifacts()
    oracle=lab.ROOT/'mods/horizon/src/test/java/dev/horizonlab/parity/VanillaStateProviderOracle.java'
    helpers=[oracle.with_name(name+'.java') for name in ['VanillaBlockStateCodecOracle','VanillaHeightmapOracle','VanillaMaterialConditionOracle','VanillaBiomeTemperatureOracle','VanillaAnchorOracle','VanillaBlockPropertiesOracle','VanillaBlockSupportOracle','VanillaBlockSurvivalOracle','VanillaCollisionOracle']]
    sources=[oracle,*helpers,lab.ROOT/'tools/test_block_survival_parity.py',lab.ROOT/'tools/test_biome_temperature_parity.py',lab.ROOT/'tools/test_material_condition_parity.py',lab.ROOT/'tools/test_worldgen_parity.py',Path(__file__),lab.ROOT/'tools/test_rust_parity.py',lab.ROOT/'tools/lab.py',lab.ROOT/'Cargo.toml',lab.ROOT/'Cargo.lock',lab.ROOT/'crates/horizon-core/Cargo.toml',lab.ROOT/'crates/horizon-world/Cargo.toml',*sorted((lab.ROOT/'crates/horizon-core/src').rglob('*.rs')),*sorted((lab.ROOT/'crates/horizon-world/src').rglob('*.rs')),lab.ROOT/'crates/horizon-world/examples/probe/state_provider_fixture.rs']
    tested_sources=base.source_hashes(sources)
    environment={'minecraft':lock['minecraft']['version'],'manifest_sha1':lock['minecraft']['manifest_sha1'],'platform':platform.platform(),'java':subprocess.check_output(['java','--version'],text=True).splitlines()[0],'rustc':subprocess.check_output(['rustc','--version'],text=True).strip(),'dependencies':{str(path):lab.digest(path,'sha256') for path in [*jars.values(),*libraries]}}
    checkpoint=None
    classes=build/'classes';classes.mkdir(exist_ok=True)
    def run(command,name):
        with (build/(name+'.log')).open('w',encoding='utf-8') as log:subprocess.run(list(map(str,command)),cwd=lab.ROOT,check=True,stdout=log,stderr=subprocess.STDOUT,timeout=3600)
    dependency_path=os.pathsep.join(map(str,libraries))
    def java(side,mode,path):
        run(['java','-Xmx512M','-cp',os.pathsep.join([str(classes),str(jars[side]),dependency_path]),'dev.horizonlab.parity.VanillaStateProviderOracle',mode,path],side+'-'+mode)
    if checkpoint is None:
        checkpoint_path.unlink(missing_ok=True)
        tags=worldgen.tag_resources(jars['server'])
        if not tags or tags!=worldgen.tag_resources(jars['client']):raise ValueError('client/server tags differ')
        compat=json.loads((lab.ROOT/'crates/horizon-prepare/src/compat_tags.json').read_text(encoding='utf-8'))
        for name,text in compat.items():
            if name not in tags:tags[name]=text
        tags.update({'horizon:empty':json.dumps({'values':[]}), 'horizon:ordered':json.dumps({'values':['minecraft:water','minecraft:stone','minecraft:water']})})
        (build/'tags.json').write_text(json.dumps(tags,separators=(',',':')),encoding='utf-8')
        def fluid_tag_resources(jar):
            with zipfile.ZipFile(jar) as archive:
                prefix='data/minecraft/tags/fluid/'
                return {'minecraft:'+name[len(prefix):-5]:archive.read(name).decode('utf-8') for name in sorted(archive.namelist()) if name.startswith(prefix) and name.endswith('.json')}
        fluid_tags=fluid_tag_resources(jars['server'])
        if fluid_tags!=fluid_tag_resources(jars['client']):raise ValueError('client/server fluid tags differ')
        fluid_tags['horizon:empty']='{"values":[]}'
        (build/'fluid-tags.json').write_text(json.dumps(fluid_tags,separators=(',',':')),encoding='utf-8')
        biomes=temperature.biome_resources(jars['server']);biome_tags=material.biome_tag_resources(jars['server'])
        if biomes!=temperature.biome_resources(jars['client']) or biome_tags!=material.biome_tag_resources(jars['client']):raise ValueError('client/server biome resources differ')
        biome_tags['horizon:empty']='{"values":[]}'
        biome_tags['horizon:ordered']='{"values":["minecraft:plains","minecraft:desert","minecraft:plains"]}'
        for name,data in [('biomes',biomes),('biome_tags',biome_tags)]:
            (build/(name+'.json')).write_text(json.dumps(data,separators=(',',':')),encoding='utf-8')
        run(['javac','--release',lock['minecraft']['java_major'],'-proc:none','-sourcepath',str(lab.ROOT/'mods/horizon/src/test/java'),'-cp',str(jars['server'])+os.pathsep+dependency_path,'-d',classes,oracle,*helpers],'compile-java')
        run(['java','-Xmx512M','-cp',os.pathsep.join([str(classes),str(jars['server']),dependency_path]),'dev.horizonlab.parity.VanillaBlockPropertiesOracle','export',build],'properties-export')
        run(['java','-Xmx512M','-cp',os.pathsep.join([str(classes),str(jars['server']),dependency_path]),'dev.horizonlab.parity.VanillaBlockSupportOracle','export',build],'support-export')
        run(['java','-Xmx512M','-cp',os.pathsep.join([str(classes),str(jars['server']),dependency_path]),'dev.horizonlab.parity.VanillaBlockSurvivalOracle','definitions',build],'survival-export')
        survival_classes=json.loads((build/'survival-classes.json').read_text())
        survival_rules=survival.bind_definitions(survival_classes,json.loads((build/'survival-placement-classes.json').read_text()),json.loads((build/'survival-support-tags.json').read_text()))
        (build/'survival-rules.json').write_text(json.dumps(survival_rules,separators=(',',':')))
        support_states=json.loads((build/'support-cached-states.json').read_text())
        if len(support_states)!=27735:raise ValueError('incomplete support state cache')
        for side in jars:java(side,'export',build/f'facts-{side}.json')
        facts=json.loads((build/'facts-server.json').read_text())
        if facts!=json.loads((build/'facts-client.json').read_text()):raise ValueError('client/server registry metadata differs')
        if len(facts['states'])!=27914:raise ValueError('incomplete pinned state registry')
        def resources(jar):
            with zipfile.ZipFile(jar) as archive:
                return {name:json.loads(archive.read(name)) for name in sorted(archive.namelist()) if name.startswith('data/minecraft/worldgen/block_state_provider/') and name.endswith('.json')}
        provider_resources=resources(jars['server'])
        if provider_resources!=resources(jars['client']):raise ValueError('bundled noise provider resources differ')
        (build/'providers.json').write_text(json.dumps(provider_resources,separators=(',',':')),encoding='utf-8')
        # 1.21.5 has no block_state_provider registry; providers are inline.
        catalog_resources={}
        (build/'catalog.json').write_text(json.dumps(catalog_resources,separators=(',',':')),encoding='utf-8')
        inputs=build/'inputs.txt';fixture_count=0;requested_samples=0
        with inputs.open('w',encoding='utf-8') as output:
            for fixture in corpus(facts,tags,provider_resources,catalog_resources,fluid_tags,biomes,biome_tags,support_states,survival_rules):
                output.write(json.dumps(fixture,separators=(',',':'))+'\n')
                fixture_count+=1;requested_samples+=len(fixture['states'])*fixture['repeats']*2
        fixture_paths=[inputs,build/'survival-extra-definitions.json',build/'survival-placement-classes.json',build/'survival-support-tags.json',build/'survival-classes.json',build/'survival-rules.json',build/'cached-support.nbt',build/'support-cached-states.json',build/'block-properties.nbt',build/'cached-collision.nbt',build/'biomes.json',build/'biome_tags.json',build/'fluid-tags.json',build/'catalog.json',build/'providers.json',build/'tags.json',build/'facts-client.json',build/'facts-server.json'];tested_fixtures=base.source_hashes(fixture_paths)
        run(['cargo','build','--profile','fast','-p','horizon-world','--example','world_probe'],'compile-rust')
        metadata=json.loads(subprocess.check_output(['cargo','metadata','--no-deps','--format-version','1'],cwd=lab.ROOT,text=True))
        binary=Path(metadata['target_directory'])/'fast/examples'/('world_probe.exe' if os.name=='nt' else 'world_probe')
        counts={'block_states':len(facts['states']),'blocks':len(facts['defaults']),'integer_properties':len(facts['integers']),'codec_inputs':fixture_count,'provider_types':7,'named_providers':len(catalog_resources),'rule_predicate_types':13,'survival_supported_blocks':len(survival_rules),'survival_supported_states':sum(state_name(s) in survival_rules for s in facts['states']),'support_cached_states':len(support_states),'support_dynamic_states':len(facts['states'])-len(support_states),'biomes':len(biomes),'biome_tag_files':len(biome_tags),'fluid_tag_files':len(fluid_tags),'bundled_provider_definitions':len(provider_resources),'block_tag_files':len(tags),'requested_samples':requested_samples}
        base.ensure_sources_unchanged(sources,tested_sources)
        run(['cargo','build','--profile','fast','-p','horizon-world','--example','world_probe'],'compile-rust')
        metadata=json.loads(subprocess.check_output(['cargo','metadata','--no-deps','--format-version','1'],cwd=lab.ROOT,text=True))
        binary=Path(metadata['target_directory'])/'fast/examples'/('world_probe.exe' if os.name=='nt' else 'world_probe')
        base.ensure_sources_unchanged(sources,tested_sources)
        print('Verified inputs and compiled executables',flush=True)
    else:
        raise RuntimeError('state-provider resume is not supported')
    # Stream both traces through FIFOs so all fixtures are compared without
    # placing multi-gigabyte intermediates on disk.
    def stream_compare(side,jar):
        rust_path=build/'rust.txt';reference=build/(side+'.txt')
        for path in [rust_path,reference]:
            if path.exists() or path.is_symlink():path.unlink()
            os.mkfifo(path)
        outputs=[queue.Queue(),queue.Queue()]
        results=[]
        def reader(path,out):
            digest=hashlib.sha256();lines=0
            with open(path,'rb') as stream:
                for line in stream:
                    digest.update(line);lines+=1;out.put(line)
            out.put(None);results.append((digest.hexdigest(),lines))
        threads=[threading.Thread(target=reader,args=(rust_path,outputs[0])),
                 threading.Thread(target=reader,args=(reference,outputs[1]))]
        for thread in threads:thread.start()
        rust_log=open(build/'rust.log','w',encoding='utf-8')
        side_log=open(build/(side+'-'+side+'.log'),'w',encoding='utf-8')
        rust_command=[str(binary),'state_provider_fixture',str(build)]
        java_command=['java','-Xmx512M','-cp',os.pathsep.join([str(classes),str(jar),dependency_path]),'dev.horizonlab.parity.VanillaStateProviderOracle',side,str(build)]
        rust_process=subprocess.Popen(rust_command,cwd=lab.ROOT,stdout=rust_log,stderr=subprocess.STDOUT)
        java_process=subprocess.Popen(java_command,cwd=lab.ROOT,stdout=side_log,stderr=subprocess.STDOUT)
        matched=0;line_number=0;mismatch=None;fixture_index=-1
        recent=[]
        try:
            while True:
                left=outputs[0].get();right=outputs[1].get()
                if left is None and right is None:break
                line_number+=1
                if right is not None and right.startswith(b'tail '):fixture_index+=1
                recent.append((line_number,right,left))
                if len(recent)>12:recent.pop(0)
                if left!=right:
                    mismatch=(line_number,right,left);break
                matched+=1
        finally:
            if mismatch is not None:
                for process in [rust_process,java_process]:
                    if process.poll() is None:process.terminate()
            for process in [rust_process,java_process]:
                try:process.wait(timeout=120)
                except subprocess.TimeoutExpired:process.kill();process.wait()
            rust_log.close();side_log.close()
            for thread in threads:thread.join()
            for path in [rust_path,reference]:
                if path.exists():path.unlink()
        if mismatch is not None:
            number,vanilla,rust=mismatch
            context='\n'.join(f'{n}: V={v!r} R={r!r}' for n,v,r in recent)
            raise AssertionError(f'Parity mismatch at output line {number} (fixture index {fixture_index}): vanilla={vanilla.decode("utf-8",errors="replace")!r}, Rust={rust.decode("utf-8",errors="replace")!r}\n{context}')
        for process,name in [(rust_process,'Rust'),(java_process,side)]:
            if process.returncode!=0:raise RuntimeError(f'{name} state-provider run failed with exit status {process.returncode}')
        rust_digest=next(d for (d,_),_ in [(r,0) for r in results if False]) if False else None
        # reader threads append in completion order; identify by line count/file hash order both streams
        digests=sorted(results,key=lambda item:item[1])
        # When outputs match, both streams have the same line count and content.
        digest_values={item[0] for item in results}
        if len(digest_values)!=1:raise RuntimeError('Rust and reference outputs differ in hash after matching lines')
        return matched,next(iter(digest_values))
    references=[];rust_output_sha256=None
    for side,jar in jars.items():
        matched,output_hash=stream_compare(side,jar)
        if rust_output_sha256 is None:rust_output_sha256=output_hash
        elif rust_output_sha256!=output_hash:raise RuntimeError('Rust output hash differs between sides')
        references.append({'side':side,'jar_sha256':lab.digest(jar,'sha256'),'output_sha256':output_hash,'matched_output_lines':matched})
        print(f'{side}: {matched:,} state-provider output lines match Rust',flush=True)
    base.ensure_sources_unchanged(sources,tested_sources)
    report={'schema':1,**{key:value for key,value in environment.items() if key!='dependencies'},**counts,'sources_sha256':tested_sources,'fixtures_sha256':tested_fixtures,'rust_output_sha256':rust_output_sha256,'references':references,'scope':'Actual 1.21.5 BlockStateProvider.CODEC over the pinned state registry: simple_state_provider, weighted_state_provider, noise_provider, noise_threshold_provider, dual_noise_provider, rotated_block_provider and randomized_int_state_provider, plus the separate type-less RuleBasedBlockStateProvider codec and its 1.21.5 BlockPredicate set (true/not/all_of/any_of/inside_world_bounds/matching_block_tag/matching_blocks/matching_fluids/unobstructed/solid/replaceable/has_sturdy_face/would_survive). Every pinned state passes through simple, weighted, rotated and randomized_int providers and block defaults are decoded; full-state versus BlockState.CODEC leniency, unknown fields, zero/overflow weights, all-zero weighted sampling errors, every state across random axis rotation, property ranges/missing properties, nested randomized_int and predicate transforms, and subsequent random consumption are compared. Both legacy/xoroshiro streams execute directly and through WorldgenRandom. Noise comparisons cover firstOctave/amplitudes boundaries, independent legacy seeding, float/double scaling, dual-noise variety selection, threshold draw order and coordinate/codec boundaries. Unobstructed predicates compare null excluded entities, exact translated unit-shape bounds, ignored-but-validated offsets, true/false world results and failures. Named provider holders, random_block, copy_properties, matching_biomes, height_range and volume_match do not exist in 1.21.5 and are not part of its codec; their coverage is translated to the 1.21.5 provider/predicate set and negative decode bounds. Every pinned block-state fluid identity, amount, falling/source flag and own-height bits are derived from descriptors and compared. Fluid-holder sets and all bundled fluid tags are tested against every state. Solidity and replacement predicates cover every block state, offset wrapping/validation, composed predicates and query failures using privately imported definition flags and Rust-calculated collision solidity. Has-sturdy-face predicates cover all states through unified cached/dynamic support dispatch across six directions, native offset rules, failed state reads, block-entity query failures and ordered boolean composition. Would-survive decodes candidate states and bounded offsets, evaluates all supported candidate states and each rule against every neighbor state, and preserves world read/entity failures and short-circuit/boolean behavior. All pinned survival families are bound through the recorded definition inputs. Complete registry loading/reloading, biome-tagged predicates, full block placement behavior and full feature generation remain pending.'}
    lab.write_json(report_path,report);print(f'Scoped state-provider parity passed: {report_path}')

if __name__=='__main__':main()
