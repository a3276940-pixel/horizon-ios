//! `be_canonical_check WORLD_DIR [region|DIM-1/region|...]`: every block entity a
//! vanilla 1.21.5 server saved must be what `block_entity_nbt::canonical` gives
//! for it (vanilla's `loadAdditional` then `saveWithFullMetadata`). Prints the
//! differences by block entity type and key, with a first example of each.
use horizon_client_core::block_entity_nbt::canonical;
use horizon_world::{
    nbt::{Limits, Tag},
    region::RegionFile,
};
use std::collections::BTreeMap;

fn main() {
    let mut args = std::env::args().skip(1);
    let world = args.next().expect("world dir");
    let subs: Vec<String> = args.collect();
    let subs = if subs.is_empty() {
        vec!["region".to_owned()]
    } else {
        subs
    };
    let mut seen: BTreeMap<String, u64> = BTreeMap::new();
    let mut bad: BTreeMap<(String, String), (u64, String)> = BTreeMap::new();
    for sub in subs {
        let dir = std::path::Path::new(&world).join(&sub);
        for entry in std::fs::read_dir(&dir).expect("region dir").flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "mca") {
                continue;
            }
            let Ok(mut region) = RegionFile::open(&path) else {
                continue;
            };
            let chunks: Vec<_> = region.chunks().map(|(p, _)| p).collect();
            for pos in chunks {
                let Ok(Some(record)) = region.read(pos) else {
                    continue;
                };
                let Ok(root) = record.nbt(Limits::default()) else {
                    continue;
                };
                let Some(Tag::List(bes)) = root.tag.get("block_entities") else {
                    continue;
                };
                for be in bes {
                    let id = match be.get("id") {
                        Some(Tag::String(s)) => s.to_string_lossy(),
                        _ => "?".into(),
                    };
                    *seen.entry(id.clone()).or_default() += 1;
                    let Some(canon) = canonical(be) else {
                        let e = bad
                            .entry((id.clone(), "<no canonical form>".into()))
                            .or_default();
                        e.0 += 1;
                        if e.1.is_empty() {
                            e.1 = format!("{be:?}");
                        }
                        continue;
                    };
                    let (Tag::Compound(a), Tag::Compound(b)) = (be, &canon) else {
                        continue;
                    };
                    let mut keys: Vec<_> = a.keys().chain(b.keys()).cloned().collect();
                    keys.sort();
                    keys.dedup();
                    for k in keys {
                        let (x, y) = (a.get(&k), b.get(&k));
                        if x != y {
                            let what = match (x, y) {
                                (Some(_), None) => "vanilla has it, canonical drops",
                                (None, Some(_)) => "canonical adds it",
                                _ => "differs",
                            };
                            let e = bad
                                .entry((id.clone(), format!("{} [{what}]", k.to_string_lossy())))
                                .or_default();
                            e.0 += 1;
                            if e.1.is_empty() {
                                e.1 = format!("vanilla {x:?}\n      canonical {y:?}");
                            }
                        }
                    }
                }
            }
        }
    }
    println!("seen: {seen:?}");
    for ((id, what), (n, example)) in bad {
        println!("{id} {what}: {n}\n    e.g. {example}");
    }
}
