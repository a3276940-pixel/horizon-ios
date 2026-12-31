//! The creative mode toolbars of `hotbar.nbt` (`HotbarManager`,
//! `Hotbar`): nine saved rows of nine stacks, read through the `HOTBAR`
//! data fixers when the file is from an older version.
use crate::{items::ItemStack, save};
use horizon_world::nbt::{JavaString, Limits, NamedTag, Tag};
use std::path::Path;

/// `HotbarManager.NUM_HOTBAR_GROUPS`.
pub const GROUPS: usize = 9;
/// `Inventory.getSelectionSize`: the stacks of one saved row.
pub const SIZE: usize = 9;

/// One saved toolbar row.
pub type Hotbar = Vec<Option<ItemStack>>;

fn empty() -> Hotbar {
    vec![None; SIZE]
}

/// `Hotbar.CODEC` and `Hotbar.load` on the row's tag: a row of fewer than nine
/// entries is lost, a longer one is cut (`Util.fixedSize` returns the first
/// nine as a partial result), an entry that is not a stack is empty.
fn row(tag: Option<&Tag>, known: &dyn Fn(&str) -> bool) -> Hotbar {
    let Some(Tag::List(items)) = tag else {
        return empty();
    };
    if items.len() < SIZE {
        return empty();
    }
    items.iter().take(SIZE).map(|t| stack(t, known)).collect()
}

/// `ItemStack.OPTIONAL_CODEC` of a saved stack: the count is lenient (1
/// unless it is a number from 1 to 99), an item that is not registered is an
/// error.
fn stack(tag: &Tag, known: &dyn Fn(&str) -> bool) -> Option<ItemStack> {
    let stack = save::item_from_nbt(tag)?;
    if !known(&stack.item) {
        return None;
    }
    let count = match tag.get("count") {
        Some(Tag::Byte(n)) => i32::from(*n),
        Some(Tag::Short(n)) => i32::from(*n),
        Some(Tag::Int(n)) => *n,
        _ => 1,
    };
    Some(ItemStack {
        count: if (1..=99).contains(&count) {
            count as u32
        } else {
            1
        },
        ..stack
    })
}

/// `HotbarManager.load` on the file's tag.
pub fn from_tag(mut tag: Tag, known: &dyn Fn(&str) -> bool) -> Vec<Hotbar> {
    let version = match tag.get("DataVersion") {
        Some(Tag::Int(v)) => *v,
        _ => 1343,
    };
    // The `HOTBAR` type is not in the schemas before DataVersion 1022:
    // DataFixers throws `IllegalArgumentException("Unknown type: hotbar")`,
    // which `HotbarManager.load` catches, leaving every row empty.
    if version < 1022 {
        return (0..GROUPS).map(|_| empty()).collect();
    }
    // Until the target version, every fixer that reads the rows reads each
    // one as a list of stacks: an entry that is no compound is dropped from
    // its row (a bare string is never a stack: 1.21.5's `V3818_5` has no
    // plain-id hook and `ItemStack.CODEC` has no string form), and a row that
    // is no list stops DataFixerUpper's `CompoundList` accumulator, losing it
    // and the rows after it in key order.
    if version < horizon_world::DATA_VERSION
        && let Tag::Compound(rows) = &mut tag
    {
        let broken = (0..GROUPS).find(|i| {
            rows.get(&JavaString::from(i.to_string().as_str()))
                .is_some_and(|r| {
                    !matches!(
                        r,
                        Tag::List(_) | Tag::ByteArray(_) | Tag::IntArray(_) | Tag::LongArray(_)
                    )
                })
        });
        if let Some(broken) = broken {
            for i in broken..GROUPS {
                rows.remove(&JavaString::from(i.to_string().as_str()));
            }
        }
        for row in rows.values_mut() {
            if let Tag::List(items) = row {
                items.retain(|i| matches!(i, Tag::Compound(_)));
            }
        }
    }
    horizon_world::datafix::update_hotbar(&mut tag);
    (0..GROUPS)
        .map(|i| row(tag.get(&i.to_string()), known))
        .collect()
}

/// `HotbarManager.load` of the `hotbar.nbt` at `path`: every row empty when
/// the file is missing or unreadable. Vanilla's `NbtIo.read` reads plain NBT;
/// `save::read_dat` also still accepts a gzipped file from an older Horizon.
pub fn load(path: &Path, known: &dyn Fn(&str) -> bool) -> Vec<Hotbar> {
    match save::read_dat(path) {
        Some(tag @ Tag::Compound(_)) => from_tag(tag, known),
        _ => (0..GROUPS).map(|_| empty()).collect(),
    }
}

/// `HotbarManager.save`: the nine rows with the current data version, each
/// stack as `ItemStack.OPTIONAL_CODEC` writes it (an empty one is `{}`), in an
/// uncompressed `hotbar.nbt` with an empty root name written in place
/// (`NbtIo.write`: no gzip, no `_old` backup).
pub fn save(path: &Path, rows: &[Hotbar]) -> crate::Result<()> {
    let mut entries = vec![(
        JavaString::from("DataVersion"),
        Tag::Int(horizon_world::DATA_VERSION),
    )];
    for (i, row) in rows.iter().enumerate() {
        let stacks = row.iter().map(|s| match s {
            Some(s) => save::item_to_nbt(s),
            None => Tag::compound(Vec::<(&str, Tag)>::new()),
        });
        entries.push((
            JavaString::from(i.to_string().as_str()),
            Tag::List(stacks.collect()),
        ));
    }
    let root = NamedTag {
        name: JavaString::default(),
        tag: Tag::compound(entries),
    };
    let bytes = horizon_world::nbt::write_named(&root, Limits::saved())?;
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    horizon_world::ram_files::write(path, &bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

    fn scratch(name: &str) -> std::path::PathBuf {
        let n = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "horizon-hotbar-{name}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn known_items() -> impl Fn(&str) -> bool {
        |id| matches!(id, "minecraft:diamond" | "minecraft:stone")
    }

    fn diamond_row() -> Tag {
        Tag::List(
            (0..SIZE)
                .map(|_| save::item_to_nbt(&ItemStack::new("minecraft:diamond", 1)))
                .collect(),
        )
    }

    fn all_empty(row: &Hotbar) -> bool {
        row.len() == SIZE && row.iter().all(Option::is_none)
    }

    #[test]
    fn bare_string_row_entry_is_dropped_not_a_stack() {
        let diamond = save::item_to_nbt(&ItemStack::new("minecraft:diamond", 1));
        let stone = save::item_to_nbt(&ItemStack::new("minecraft:stone", 3));
        let mut entries = vec![diamond; SIZE - 1];
        entries.push(Tag::String(JavaString::from("minecraft:diamond")));
        entries.push(stone);
        let tag = Tag::compound([("DataVersion", Tag::Int(3819)), ("0", Tag::List(entries))]);
        let known = known_items();
        let rows = from_tag(tag, &known);
        assert_eq!(rows.len(), GROUPS);
        let row = &rows[0];
        assert_eq!(row.len(), SIZE);
        // The bare string is dropped from the row before the fixers read it,
        // so the tenth entry (stone) moves into slot 8 instead of a diamond
        // stack appearing at its position.
        for slot in &row[..SIZE - 1] {
            let stack = slot.as_ref().expect("diamond");
            assert_eq!(&*stack.item, "minecraft:diamond");
            assert_eq!(stack.count, 1);
        }
        let last = row[SIZE - 1].as_ref().expect("stone");
        assert_eq!(&*last.item, "minecraft:stone");
        assert_eq!(last.count, 3);
        assert!(rows[1..].iter().all(all_empty));
    }

    #[test]
    fn malformed_non_list_row_loses_itself_and_the_rows_after_it() {
        let tag = Tag::compound(vec![
            ("DataVersion", Tag::Int(3819)),
            ("0", diamond_row()),
            ("1", diamond_row()),
            ("2", Tag::Int(5)),
            ("3", diamond_row()),
            ("4", diamond_row()),
            ("5", diamond_row()),
            ("6", diamond_row()),
            ("7", diamond_row()),
            ("8", diamond_row()),
        ]);
        let known = known_items();
        let rows = from_tag(tag, &known);
        assert_eq!(rows.len(), GROUPS);
        for row in &rows[..2] {
            assert_eq!(row.len(), SIZE);
            for slot in row {
                assert_eq!(&*slot.as_ref().expect("diamond").item, "minecraft:diamond");
            }
        }
        assert!(rows[2..].iter().all(all_empty));
    }

    #[test]
    fn data_versions_before_1022_load_every_row_empty() {
        for version in [0, 99, 1021] {
            let mut entries: Vec<(JavaString, Tag)> =
                vec![(JavaString::from("DataVersion"), Tag::Int(version))];
            for i in 0..GROUPS {
                entries.push((JavaString::from(i.to_string().as_str()), diamond_row()));
            }
            let rows = from_tag(Tag::compound(entries), &known_items());
            assert_eq!(rows.len(), GROUPS, "version {version}");
            assert!(rows.iter().all(all_empty), "version {version}");
        }
    }

    #[test]
    fn save_writes_plain_nbt_in_place_and_load_reads_it_back() {
        let dir = scratch("save-load");
        let path = dir.join("hotbar.nbt");
        let known = known_items();
        // A never-saved hotbar loads as nine empty rows.
        assert!(load(&path, &known).iter().all(all_empty));

        let mut rows = vec![empty(); GROUPS];
        rows[0][0] = Some(ItemStack::new("minecraft:diamond", 1));
        rows[4][8] = Some(ItemStack::new("minecraft:stone", 12));
        save(&path, &rows).unwrap();

        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..3], &[0x0a, 0x00, 0x00], "uncompressed NBT with an empty root name");
        assert_ne!(&bytes[..2], &[0x1f, 0x8b], "not gzip");
        let (root, _) = horizon_world::nbt::read_named(&bytes, Limits::saved()).unwrap();
        assert_eq!(root.name, JavaString::default());
        assert_eq!(root.tag.get("DataVersion"), Some(&Tag::Int(4325)));
        for i in 0..GROUPS {
            let Some(Tag::List(slots)) = root.tag.get(&i.to_string()) else {
                panic!("row {i} missing");
            };
            assert_eq!(slots.len(), SIZE, "row {i}");
        }
        assert!(!dir.join("hotbar.nbt_old").exists());

        let loaded = load(&path, &known);
        assert_eq!(loaded.len(), GROUPS);
        let diamond = loaded[0][0].as_ref().expect("slot 0");
        assert_eq!(&*diamond.item, "minecraft:diamond");
        assert_eq!(diamond.count, 1);
        assert!(loaded[0][1..].iter().all(Option::is_none));
        let stone = loaded[4][8].as_ref().expect("row 4 slot 8");
        assert_eq!(&*stone.item, "minecraft:stone");
        assert_eq!(stone.count, 12);
        for (i, row) in loaded.iter().enumerate() {
            if i != 0 && i != 4 {
                assert!(all_empty(row), "row {i}");
            }
        }

        // Writing over an existing file stays in place: no `_old` backup and
        // still uncompressed NBT.
        save(&path, &rows).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..3], &[0x0a, 0x00, 0x00]);
        assert!(!dir.join("hotbar.nbt_old").exists());
        assert!(!dir.join("hotbar.nbt_new").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
