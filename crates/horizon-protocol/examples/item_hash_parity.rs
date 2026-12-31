//! Item component hashes against vanilla 1.21.5 (`VanillaItemHashOracle`):
//!
//! `cargo run -p horizon-protocol --example item_hash_parity -- corpus.tsv registries.tsv`
//!
//! `corpus.tsv` holds `<id>\t<name>\t<stream hex>\t<vanilla hash | none>` for every component of
//! every item's defaults and the oracle's fixtures; `registries.tsv` the registry ids the bytes
//! use. Each value is read as a one-component stack, hashed with those names, and compared;
//! mismatches are listed per component.
//!
//! With a third argument, a directory: writes `item_hash_1215.tsv` (up to three vectors per
//! component) and `item_hash_1215_names.tsv` (only the registry entries those vectors look
//! up) there, the sample `tests/item_hash.rs` checks.
use horizon_protocol::buf::{Codec, Reader};
use horizon_protocol::item::{Names, Slot};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

struct Table(
    HashMap<(String, i32), String>,
    RefCell<BTreeSet<(String, i32)>>,
);
impl Names for Table {
    fn name(&self, registry: &str, id: i32) -> Option<String> {
        self.1.borrow_mut().insert((registry.to_owned(), id));
        self.0.get(&(registry.to_owned(), id)).cloned()
    }
}

fn varint(out: &mut Vec<u8>, mut v: u32) {
    loop {
        if v < 0x80 {
            out.push(v as u8);
            return;
        }
        out.push((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let corpus = std::fs::read_to_string(&args[1]).expect("corpus");
    let registries = std::fs::read_to_string(&args[2]).expect("registries");
    let mut names = HashMap::new();
    for line in registries.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if let [registry, id, name] = f[..] {
            names.insert((registry.to_owned(), id.parse().unwrap()), name.to_owned());
        }
    }
    let names = Table(names, RefCell::new(BTreeSet::new()));
    let out_dir = args.get(3);
    let mut sample = String::new();
    let mut per_component: HashMap<String, usize> = HashMap::new();
    let (mut ok, mut total) = (0, 0);
    let mut bad: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for line in corpus.lines() {
        if line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        let [id, name, hex, expected] = f[..] else {
            continue;
        };
        total += 1;
        let id: i32 = id.parse().unwrap();
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        // A stack of one item holding just this component: count 1, item 1, 1 added, 0 removed.
        let mut stack = vec![1, 1, 1, 0];
        varint(&mut stack, id as u32);
        stack.extend_from_slice(&bytes);
        let mut r = Reader::new(&stack);
        let take = out_dir.is_some() && {
            let n = per_component.entry(name.to_owned()).or_default();
            *n += 1;
            *n <= 3
        };
        let lookups_before = names.1.borrow().clone();
        let got = match Slot::read(&mut r) {
            Err(e) => format!("read error {e:?}"),
            Ok(_) if r.remaining() != 0 => format!("{} bytes unread", r.remaining()),
            Ok(None) => "empty".to_owned(),
            Ok(Some(s)) => match s.added.first() {
                None => "dropped".to_owned(),
                Some((k, c)) => match c.hash(*k, &names) {
                    Some(h) => h.to_string(),
                    None => "none".to_owned(),
                },
            },
        };
        if !take {
            *names.1.borrow_mut() = lookups_before;
        } else if got == expected {
            sample.push_str(line);
            sample.push('\n');
        }
        if got == expected {
            ok += 1;
        } else {
            let list = bad.entry(name.to_owned()).or_default();
            if list.len() < 3 {
                list.push(format!("{hex}: vanilla {expected}, Horizon {got}"));
            } else if list.len() == 3 {
                list.push("...".to_owned());
            }
        }
    }
    for (name, examples) in &bad {
        println!("{name}");
        for e in examples {
            println!("    {}", e.chars().take(220).collect::<String>());
        }
    }
    println!("{ok}/{total} match vanilla 1.21.5");
    if let Some(dir) = out_dir {
        let dir = std::path::Path::new(dir);
        std::fs::write(dir.join("item_hash_1215.tsv"), sample).unwrap();
        let mut used = String::new();
        for (registry, id) in names.1.borrow().iter() {
            if let Some(name) = names.0.get(&(registry.clone(), *id)) {
                used.push_str(&format!("{registry}\t{id}\t{name}\n"));
            }
        }
        std::fs::write(dir.join("item_hash_1215_names.tsv"), used).unwrap();
    }
}
