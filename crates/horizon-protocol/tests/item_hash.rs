//! Item component hashes (`HashedPatchMap`, sent with container clicks) against vanilla
//! 1.21.5: a sample of `VanillaItemHashOracle`'s corpus, up to three vectors per component,
//! written by `examples/item_hash_parity.rs` with the registry entries they look up.
use horizon_protocol::buf::{Codec, Reader};
use horizon_protocol::item::{Names, Slot};
use std::collections::HashMap;

struct Table(HashMap<(String, i32), String>);
impl Names for Table {
    fn name(&self, registry: &str, id: i32) -> Option<String> {
        self.0.get(&(registry.to_owned(), id)).cloned()
    }
}

#[test]
fn component_hashes_match_vanilla_1_21_5() {
    let names = Table(
        include_str!("data/item_hash_1215_names.tsv")
            .lines()
            .filter_map(|line| {
                let mut f = line.split('\t');
                let registry = f.next()?.to_owned();
                let id = f.next()?.parse().ok()?;
                Some(((registry, id), f.next()?.to_owned()))
            })
            .collect(),
    );
    let mut checked = 0;
    for line in include_str!("data/item_hash_1215.tsv").lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let [id, name, hex, expected] = f[..] else {
            panic!("bad line {line}");
        };
        let id: u32 = id.parse().unwrap();
        // One item holding just this component: count 1, item 1, one added, none removed.
        let mut bytes = vec![1, 1, 1, 0];
        let mut v = id;
        while v >= 0x80 {
            bytes.push((v as u8 & 0x7f) | 0x80);
            v >>= 7;
        }
        bytes.push(v as u8);
        bytes.extend(
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()),
        );
        let mut r = Reader::new(&bytes);
        let stack = Slot::read(&mut r).unwrap().unwrap();
        assert_eq!(r.remaining(), 0, "{name} {hex}");
        let (kind, component) = &stack.added[0];
        let got = component
            .hash(*kind, &names)
            .map_or("none".to_owned(), |h| h.to_string());
        assert_eq!(got, expected, "{name} {hex}");
        checked += 1;
    }
    assert!(checked > 150, "{checked} vectors");
}
