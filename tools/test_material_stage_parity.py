#!/usr/bin/env python3
"""Compare full surface-stage chunk application with pinned vanilla."""
import argparse
import json
import os
from pathlib import Path
import platform
import subprocess
import zipfile
try:
    from . import lab,test_rust_parity as base,test_worldgen_parity as worldgen,test_material_condition_parity as material,test_biome_temperature_parity as biome
except ImportError:
    import lab
    import test_rust_parity as base
    import test_worldgen_parity as worldgen
    import test_material_condition_parity as material
    import test_biome_temperature_parity as biome


def synthetic_rules():
    # 1.21.5 surface rules are inline with {Name, Properties} block states.
    block=lambda name:{'type':'block','result_state':{'Name':'minecraft:'+name}}
    conditional=lambda condition,name:{'type':'condition','if_true':condition,'then_run':block(name)}
    rules={'horizon:water':block('water'),'horizon:air':block('air'),'horizon:stone':block('stone')}
    rules['horizon:probe']={'type':'sequence','sequence':[
        conditional({'type':'minecraft:stone_depth','offset':0,'add_surface_depth':False,'secondary_depth_range':0,'surface_type':'ceiling'},'gravel'),
        conditional({'type':'minecraft:steep'},'air'),
        conditional({'type':'minecraft:water','offset':0,'surface_depth_multiplier':1,'add_stone_depth':True},'sand'),
        conditional({'type':'minecraft:stone_depth','offset':1,'add_surface_depth':True,'secondary_depth_range':4,'surface_type':'floor'},'dirt'),block('stone')]}
    return {name:json.dumps(value,separators=(',',':')) for name,value in rules.items()}


def rule_resources(jar):
    # 1.21.5 noise settings carry one inline surface_rule each.
    prefix="data/minecraft/worldgen/noise_settings/"
    with zipfile.ZipFile(jar) as archive:
        rules={}
        for name in sorted(archive.namelist()):
            if name.startswith(prefix) and name.endswith(".json"):
                settings=json.loads(archive.read(name))
                rule=settings.get("surface_rule")
                if rule is not None:
                    rules["minecraft:"+name[len(prefix):-5]]=json.dumps(rule,separators=(",",":"))
        return rules


def configured_carver_resources(jar):
    prefix="data/minecraft/worldgen/configured_carver/"
    with zipfile.ZipFile(jar) as archive:
        return {"minecraft:"+name[len(prefix):-5]:archive.read(name).decode("utf-8") for name in sorted(archive.namelist()) if name.startswith(prefix) and name.endswith(".json")}


def transform_rust_density(value,cell_xz,cell_y):
    # Rust's density graph models 1.21.5 NoiseChunk interpolation explicitly
    # (26.3's serialized form): rewrite marker interpolated(argument) nodes
    # with the noise settings' cell widths/heights.
    if isinstance(value,dict):
        if value.get("type")=="minecraft:interpolated" and "argument" in value:
            return {"type":"minecraft:interpolated","cell_size_xz":cell_xz,"cell_size_y":cell_y,"input":transform_rust_density(value["argument"],cell_xz,cell_y)}
        return {key:transform_rust_density(item,cell_xz,cell_y) for key,item in value.items()}
    if isinstance(value,list):
        return [transform_rust_density(item,cell_xz,cell_y) for item in value]
    return value


def aquifer_config(router,cell_xz,cell_y):
    def t(key): return transform_rust_density(router[key],cell_xz,cell_y)
    exclusion={"type":"minecraft:min","argument1":{"type":"minecraft:sub","argument1":-0.22499999403953552,"argument2":t("erosion")},
               "argument2":{"type":"minecraft:max","argument1":{"type":"minecraft:sub","argument1":t("depth"),"argument2":0.8999999761581421},"argument2":0.0}}
    return {"barrier":t("barrier"),"fluid_level_floodedness":t("fluid_level_floodedness"),"fluid_level_spread":t("fluid_level_spread"),"lava":t("lava"),"exclusion":exclusion,"surface_level":0.0}


def corpus(facts,biomes,settings=None,presets=None):
    defaults=facts['defaults'];all_biomes=sorted(biomes)
    state_ids={json.dumps(entry[4],sort_keys=True,separators=(",",":")):index for index,entry in enumerate(facts.get('states',[])) if isinstance(entry,list) and len(entry)>4 and isinstance(entry[4],dict)}
    def state_id(descriptor):
        if isinstance(descriptor,str):return defaults[descriptor]
        key=json.dumps(descriptor,sort_keys=True,separators=(",",":"))
        if key in state_ids:return state_ids[key]
        return defaults[descriptor['Name']]
    scenes=[('overworld','stone',['minecraft:plains'],-64,256,63),('overworld','stone',['minecraft:eroded_badlands'],-64,256,63),('overworld','stone',['minecraft:frozen_ocean'],-64,256,63),('overworld','stone',['minecraft:deep_frozen_ocean','minecraft:eroded_badlands','minecraft:desert','minecraft:grove'],-64,256,63),('overworld','stone',all_biomes,-64,256,63),('nether','netherrack',['minecraft:basalt_deltas','minecraft:crimson_forest','minecraft:soul_sand_valley','minecraft:nether_wastes','minecraft:warped_forest'],0,128,32),('end','end_stone',['minecraft:the_end','minecraft:end_highlands'],0,128,63)]
    def initial(minimum,height,sea,default,pattern):
        spans=[]
        for x in range(16):
            for z in range(16):
                top=minimum+height//2+(x*7+z*11)%27-13
                spans.append([x,minimum,z,top,default])
                if top<sea:spans.append([x,top+1,z,sea,defaults['minecraft:water']])
                if (x+z)%3==0:spans.append([x,minimum+16,z,minimum+20,defaults[['minecraft:air','minecraft:cave_air','minecraft:void_air'][(x+z)%9//3]]])
                if (x*3+z)%7==0:spans.append([x,top-3,z,top-2,defaults['minecraft:water']])
                if (x+z)%11==0:spans.append([x,top,z,top,defaults['minecraft:oak_log']])
                if (x+z)%13==0:spans.append([x,top+1,z,top+1,defaults['minecraft:oak_leaves']])
        if pattern%2:spans += [[0,minimum,z,minimum+height-1,defaults['minecraft:air']] for z in range(16)]
        return spans
    for scenario,(rule,default,choices,minimum,height,sea) in enumerate(scenes):
        for legacy in [False,True]:
            for seed in [0,-987654321]:
                cx,cz=[(0,0),(-1,2),(107,-59),(-300,911)][(scenario+int(legacy))%4]
                preliminary='horizon:preliminary_64' if scenario%2==0 and rule=='overworld' else 0
                yield {'seed':seed,'legacy':legacy,'cx':cx,'cz':cz,'min':minimum,'height':height,'noise_min':minimum,'noise_height':height,'sea':sea,'write_min':minimum,'write_max':minimum+height-1,'default':defaults['minecraft:'+default],'rule':'minecraft:'+rule,'preliminary':preliminary,'biome_choices':choices,'possible':None,'carve_config':'minecraft:nether_cave' if rule=='nether' else 'minecraft:cave','prime':seed==0,'initial':initial(minimum,height,sea,defaults['minecraft:'+default],scenario),'repeats':2 if scenario==3 else 1}
    for rule in ['horizon:water','horizon:air','horizon:probe']:
        for legacy in [False,True]:
            yield {'seed':1,'legacy':legacy,'cx':-1,'cz':1,'min':-64,'height':128,'noise_min':0,'noise_height':64,'sea':32,'write_min':-48,'write_max':47,'default':defaults['minecraft:stone'],'rule':rule,'preliminary':0,'biome_choices':['minecraft:plains'],'possible':None,'carve_config':'minecraft:cave','prime':False,'initial':initial(-64,128,32,defaults['minecraft:stone'],0),'repeats':2}
    for name in ['minecraft:plains','minecraft:eroded_badlands','minecraft:frozen_ocean']:
        yield {'seed':0,'legacy':False,'cx':0,'cz':0,'min':-64,'height':256,'noise_min':-64,'noise_height':256,'sea':63,'write_min':-64,'write_max':191,'default':defaults['minecraft:stone'],'rule':'minecraft:overworld','preliminary':0,'biome_choices':[name],'possible':None,'carve_config':'minecraft:cave','prime':False,'initial':[],'repeats':2}

    # Fill through each bundled terrain router before applying its material rule.
    # Both stages share one compiler/context (and one native NoiseChunk).
    for setting,raw in sorted((settings or {}).items()):
        value=json.loads(raw);noise=value['noise'];minimum=noise['min_y'];height=noise['height']
        size_h=noise.get('size_horizontal',1);size_v=noise.get('size_vertical',2)
        cell_xz=4*size_h;cell_y=4*size_v
        rule_name=value.get('material_rule',setting)
        router=value.get('noise_router')
        rust_router=transform_rust_density(router,cell_xz,cell_y) if router is not None else None
        aquifers_enabled=value.get('aquifers_enabled')
        if aquifers_enabled is None:aquifers_enabled=bool(value.get('aquifers'))
        required=('barrier','fluid_level_floodedness','fluid_level_spread','lava','erosion','depth')
        if router is not None and aquifers_enabled and all(key in router for key in required):
            aquifers=aquifer_config(router,cell_xz,cell_y)
        else:
            aquifers=value.get('aquifers') if aquifers_enabled else None
        default=state_id(value['default_block'])
        fluid=state_id(value['default_fluid']) if 'default_fluid' in value else defaults.get('minecraft:water')
        choices=(['minecraft:nether_wastes','minecraft:basalt_deltas','minecraft:soul_sand_valley'] if setting=='minecraft:nether' else ['minecraft:the_end','minecraft:end_highlands'] if setting=='minecraft:end' else ['minecraft:plains','minecraft:eroded_badlands','minecraft:frozen_ocean','minecraft:grove','minecraft:desert'])
        for legacy in [False,True]:
            for seed,cx,cz in [(0,0,0),(-1,-2,3),(0x123456789abcdef,1875000,-1875000)]:
                fixture = {'seed':seed,'legacy':legacy,'cx':cx,'cz':cz,'min':minimum,'height':height,'noise_min':minimum,'noise_height':height,'noise_size_horizontal':size_h,'noise_size_vertical':size_v,'sea':value['sea_level'],'write_min':minimum,'write_max':minimum+height-1,'default':default,'fluid':fluid,'rule':rule_name,'router':router,'rust_router':rust_router,'biome_zoom':True,'aquifers':aquifers,'preliminary':0,'biome_choices':choices,'possible':None,'carve_config':'minecraft:nether_cave' if setting=='minecraft:nether' else 'minecraft:cave','prime':False,'initial':[],'repeats':2 if seed==0 else 1}
                if presets:
                    preset='minecraft:nether' if setting=='minecraft:nether' else 'minecraft:overworld'
                    source='end' if setting=='minecraft:end' else 'multi'
                    fixture.update(biome_source=source,biome_preset=preset,biome_source_json=({"type":"minecraft:the_end"} if source=="end" else {"type":"minecraft:multi_noise","preset":preset}))
                yield fixture

def top_queries(f):
    wrap=lambda value:((value+2**31)%2**32)-2**31
    return [[wrap((f['cx']<<4)+x),y,wrap((f['cz']<<4)+z),submerged]
            for x,z in [(0,0),(0,15),(15,0),(15,15),(1,7),(7,1),(7,7),(8,8)]
            for y in [f['min']-1,f['min'],f['sea']-1,f['sea'],f['min']+f['height']-1,f['min']+f['height']]
            for submerged in [False,True]]


def carving_fixture(f, facts):
    low,high=f['min']+1,f['min']+f['height']-8
    y=max(low+4,min(high-4,f['sea']))
    initial=[]
    defaults=facts['defaults']
    for x in range(8):
        initial.append([x,y,0,defaults['minecraft:grass_block' if x%2==0 else 'minecraft:mycelium']])
        for dy in range(1,4):initial.append([x,y-dy,0,defaults['minecraft:dirt']])
        if x%3==0:initial.append([x,y-1,0,defaults['minecraft:bedrock']])
    spans=[[x,0,low,high] for x in range(6)]+[[15,15,low,high],[8,8,low,high],
           [6,0,y,y],[6,0,y-3,y-2],[7,0,y-1,y+1]]
    return {'initial':initial,'spans':spans,'filters':[0,1]}


def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--prepare',action='store_true');args=parser.parse_args()
    build=lab.LOCAL/'rust-material-stage-parity';build.mkdir(parents=True,exist_ok=True);report_path=build/'report.json';report_path.unlink(missing_ok=True)
    if args.prepare:lab.prepare()
    lock,jars,libraries=base.verify_artifacts();bundle={}
    for field,kind in [('noises','noise'),('densities','density_function'),('settings','noise_settings')]:
        values=worldgen.registry_resources(jars['server'],kind)
        if not values or values!=worldgen.registry_resources(jars['client'],kind):raise ValueError('reference '+kind+' resources differ')
        prefix='data/minecraft/worldgen/'+kind+'/';bundle[field]={'minecraft:'+name[len(prefix):-5]:raw for name,raw in values.items()}
    bundle['rules']=rule_resources(jars['server'])
    if not bundle['rules'] or bundle['rules']!=rule_resources(jars['client']):raise ValueError('reference rules resources differ')
    bundle['carvers']=configured_carver_resources(jars['server'])
    if not bundle['carvers'] or bundle['carvers']!=configured_carver_resources(jars['client']):raise ValueError('reference configured_carver resources differ')
    for field,getter in [('conditions',material.condition_resources),('biomes',biome.biome_resources),('biome_tags',material.biome_tag_resources)]:
        bundle[field]=getter(jars['server'])
        if not bundle[field] or bundle[field]!=getter(jars['client']):raise ValueError('reference '+field+' resources differ')
    jar_block_tags=worldgen.tag_resources(jars['server'])
    if not jar_block_tags or jar_block_tags!=worldgen.tag_resources(jars['client']):raise ValueError('reference block_tags resources differ')
    prepared=lab.RESOURCES/'worldgen';prepared_block_tags=prepared/'block_tags.json';prepared_carvers=prepared/'carvers.json'
    if not prepared_block_tags.is_file() or not prepared_carvers.is_file():raise FileNotFoundError('prepared 1.21.5 block tags and carvers are missing')
    # The prepared bundle adds 26.3-compatible tags (heightmap motion predicates,
    # uncarvable) to 1.21.5's tags; the generator loads this prepared bundle.
    block_tags=json.loads(prepared_block_tags.read_text(encoding='utf-8'))
    for name,raw in jar_block_tags.items():
        if name not in block_tags or json.loads(block_tags[name])!=json.loads(raw):raise ValueError('prepared block tag differs: '+name)
    bundle['block_tags']=block_tags
    counts={key:len(value) for key,value in bundle.items()};bundle['rules'].update(synthetic_rules())
    for name,value in bundle.items():(build/(name+'.json')).write_text(json.dumps(value,separators=(',',':')),encoding='utf-8')
    synthetic_preliminary=json.dumps({'type':'minecraft:y_clamped_gradient','from_y':64,'to_y':65,'from_value':1.0,'to_value':0.0},separators=(',',':'))
    oracle_densities=dict(bundle['densities']);oracle_densities['horizon:preliminary_64']=synthetic_preliminary
    (build/'densities.json').write_text(json.dumps(oracle_densities,separators=(',',':')),encoding='utf-8')
    rust_densities={name:json.dumps(transform_rust_density(json.loads(raw),4,8),separators=(',',':')) for name,raw in bundle['densities'].items()}
    rust_densities['horizon:preliminary_64']=synthetic_preliminary
    (build/'densities_rust.json').write_text(json.dumps(rust_densities,separators=(',',':')),encoding='utf-8')
    prepared_carver_values=json.loads(prepared_carvers.read_text(encoding='utf-8'))
    if set(prepared_carver_values)!=set(bundle['carvers']):raise ValueError('prepared carvers differ from configured_carver resources')
    (build/'carvers_prepared.json').write_text(json.dumps(prepared_carver_values,separators=(',',':')),encoding='utf-8')
    folder=lab.ROOT/'mods/horizon/src/test/java/dev/horizonlab/parity';oracles=[folder/(name+'.java') for name in ['VanillaMaterialStageOracle','VanillaMaterialConditionOracle','VanillaAnchorOracle','VanillaBiomeTemperatureOracle','VanillaHeightmapOracle','VanillaBiomeExport']]
    sources=[*oracles,Path(__file__),*[lab.ROOT/'tools'/name for name in ['test_material_condition_parity.py','test_biome_temperature_parity.py','test_worldgen_parity.py','test_rust_parity.py','lab.py']],lab.ROOT/'Cargo.toml',lab.ROOT/'Cargo.lock',lab.ROOT/'crates/horizon-core/Cargo.toml',lab.ROOT/'crates/horizon-world/Cargo.toml',*sorted((lab.ROOT/'crates/horizon-core/src').rglob('*.rs')),*sorted((lab.ROOT/'crates/horizon-world/src').rglob('*.rs')),lab.ROOT/'crates/horizon-world/examples/probe/material_stage_fixture.rs']
    tested_sources=base.source_hashes(sources);classes=build/'classes';classes.mkdir(exist_ok=True)
    def run(command,name):
        with (build/(name+'.log')).open('w',encoding='utf-8') as log:base.run(list(map(str,command)),stdout=log,stderr=subprocess.STDOUT)
    dependencies=os.pathsep.join(map(str,libraries));run(['javac','--release',lock['minecraft']['java_major'],'-proc:none','-sourcepath',str(lab.ROOT/'mods/horizon/src/test/java'),'-cp',str(jars['server'])+os.pathsep+dependencies,'-d',classes,*oracles],'compile-java')
    def java(side,mode,path):run(['java','-Xmx1G','-cp',os.pathsep.join([str(classes),str(jars[side]),dependencies]),'dev.horizonlab.parity.VanillaMaterialStageOracle',mode,path],side+'-'+mode)
    for side in jars:java(side,'export',build/f'facts-{side}.json')
    preset_exports=[]
    for side,jar in jars.items():
        path=build/f'presets-{side}.json';preset_exports.append(path)
        run(['java','-Xmx512M','-cp',os.pathsep.join([str(classes),str(jar),dependencies]),'dev.horizonlab.parity.VanillaBiomeExport',path],side+'-presets')
        presets=json.loads(path.read_text())
        if not presets or ('presets' in bundle and presets!=bundle['presets']):raise ValueError('reference biome presets differ')
        bundle['presets']=presets
    (build/'presets.json').write_text(json.dumps(bundle['presets'],separators=(',',':')),encoding='utf-8')
    facts=json.loads((build/'facts-server.json').read_text())
    if facts!=json.loads((build/'facts-client.json').read_text()):raise ValueError('reference block metadata differs')
    fixtures=list(corpus(facts,bundle['biomes'],bundle['settings'],bundle['presets']))
    for f in fixtures:
        f['top_queries']=top_queries(f);f['carving']=carving_fixture(f,facts)
    inputs=build/'inputs.txt';inputs.write_text(''.join(json.dumps(f,separators=(',',':'))+'\n' for f in fixtures),encoding='utf-8')
    fixture_paths=[inputs,*preset_exports,build/'facts-client.json',build/'facts-server.json',*[build/(name+'.json') for name in bundle],build/'densities_rust.json',build/'carvers_prepared.json',prepared_block_tags,prepared_carvers];tested_fixtures=base.source_hashes(fixture_paths)
    run(['cargo','build','--profile','fast','-p','horizon-world','--example','world_probe'],'compile-rust');metadata=json.loads(subprocess.check_output(['cargo','metadata','--no-deps','--format-version','1'],cwd=lab.ROOT,text=True));binary=Path(metadata['target_directory'])/'fast/examples'/('world_probe.exe' if os.name=='nt' else 'world_probe');run([binary,'material_stage_fixture',build],'rust')
    with (build/'rust.txt').open() as stream:
        if any((line.startswith('surface ') or line.startswith('top ') or line.startswith('carving ') or line.startswith('generatedcarving ')) and line.endswith(' error\n') for line in stream):raise AssertionError('valid surface fixture failed; inspect private Rust log')
    references=[]
    for side,jar in jars.items():
        java(side,side,build);reference=build/f'{side}.txt';matched=base.compare(reference,build/'rust.txt');references.append({'side':side,'jar_sha256':lab.digest(jar,'sha256'),'output_sha256':lab.digest(reference,'sha256'),'matched_output_lines':matched});print(f'{side}: {matched:,} material-stage output lines match Rust',flush=True)
    base.ensure_sources_unchanged(sources,tested_sources);base.ensure_sources_unchanged(fixture_paths,tested_fixtures)
    report={'schema':1,'minecraft':lock['minecraft']['version'],'manifest_sha1':lock['minecraft']['manifest_sha1'],'platform':platform.platform(),'java':subprocess.check_output(['java','--version'],text=True).splitlines()[0],'rustc':subprocess.check_output(['rustc','--version'],text=True).strip(),'resources':counts,'fixtures':len(fixtures),'generated_carving_passes':sum('biome_source' in f for f in fixtures),'carving_passes':sum(len(f['carving']['filters']) for f in fixtures),'top_material_queries':sum(len(f['top_queries']) for f in fixtures),'surface_builds':sum(f['repeats'] for f in fixtures),'terrain_builds':sum('router' in f for f in fixtures),'biome_chunks':sum(9 for f in fixtures if 'biome_source' in f),'biome_values':sum(9*f['height']*4 for f in fixtures if 'biome_source' in f),'block_values':sum((f['repeats']+int('router' in f)+len(f['carving']['filters'])+int('biome_source' in f))*f['height']*256 for f in fixtures),'sources_sha256':tested_sources,'fixtures_sha256':tested_fixtures,'rust_output_sha256':lab.digest(build/'rust.txt','sha256'),'references':references,'scope':"Minecraft 1.21.5 parity: actual SurfaceSystem.buildSurface and topMaterial against ProtoChunk before lighting, with complete raw sections, WG heightmap words, ordered fluid-postprocessing offsets and biome-lookup traces. Surface rules and condition trees are the native inline trees extracted from all 7 bundled 1.21.5 noise_settings plus synthetic block/sequence/condition rules; 1.21.5 has no material_rule/condition registries, holders, cycles, biome-tag conditions or ore_vein rule (OreVeinifier is separate). Both seeded random modes, real surface/band/extension noises, real or supplied preliminary density, empty/populated chunks, synthetic vertical spans/cavities/nondefault solids, clipped generation writes, lazy/primed maps and repeated surface builds sharing density contexts are covered. Synthetic prefilled fixtures use a supplied deterministic block-position biome resolver; generated terrain fixtures first generate a 3x3 biome neighborhood through actual ChunkGenerator.doCreateBiomes, using pinned multi-noise preset tables or the End biome source, and compare complete stored biome values and subsequent BiomeManager block/quart lookup traces. Both runtimes load biome-source JSON against their biome/preset registries before generation; Rust imports independently authenticated preset tables. Generated terrain fixtures invoke actual NoiseBasedChunkGenerator.doFill before the surface stage for all 7 bundled noise settings and their routers/aquifers, sharing a NoiseChunk and comparing full chunk state before and after surface builds; 1.21.5 doFill write order (cell X/Z, descending cell Y, sub-Y, sub-X, sub-Z) is matched for postprocessing offsets. Rust terrain fixtures pass explicit 4*size_horizontal/4*size_vertical interpolation cell sizes and a 1.21.5 chunk-scoped aquifer config. Each fixture applies an explicit carving mask twice after surface and top-material queries through actual NoiseBasedChunkGenerator.applyCarvingMask; filtered and unfiltered passes, uncarvable/replaceable tags, grass/mycelium/dirt restoration, repeated writes and disjoint runs are compared, followed by full chunk/heightmap/postprocessing dumps. Generated fixtures invoke actual carving with configured cave/canyon/nether-carver settings selected from a 17x17 chunk origin neighborhood, ordinal seeds, native start checks and cave/canyon paths; a traced biome source exposes quart lookup order while preserving search state after biome filling. Native configured carver JSON drives the oracle while Rust uses the prepared carver bundle with equivalent replaceable/cave_air rules. Each completed fixture also queries topMaterial at column edges and interior positions, above/below vertical bounds and around sea level, in dry and submerged contexts without possible-biome restrictions, and compares the traced aquifer computeSubstance/results/fluid-scheduling queries. Empty blending only. Biome features/structure stages, nonempty blending, lighting and complete generated worlds/gameplay remain pending."}
    lab.write_json(report_path,report);print(f'Scoped material-stage parity passed: {report_path}')


if __name__=='__main__':main()
