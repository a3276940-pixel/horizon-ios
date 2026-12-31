//! What a server sends a 1.21.5 client as SetEntityData: Horizon's own entries (26.3's
//! indices and serializers, `entity_data_1215::MAP`) as the entity's 1.21.5 class defines
//! them. A 1.21.5 client reads an entry at an index its class never defined as an error (the
//! packet is dropped or the connection closed), so an entry only goes out when the type has
//! that index with the same serializer in `entity_layout_1215::LAYOUT`.
use crate::{
    entity_data::{Value, serializer},
    entity_data_1215,
    entity_layout_1215::LAYOUT,
};
use horizon_world::nbt::Tag;

/// 1.21.5's (index, serializer id) entries of an entity type (None: the type is not 1.21.5's).
pub fn layout(kind: &str) -> Option<&'static [(u8, i32)]> {
    let at = LAYOUT.binary_search_by(|(k, _)| k.cmp(&kind)).ok()?;
    Some(LAYOUT[at].1)
}

/// Player.DATA_SHOULDER_LEFT and DATA_SHOULDER_RIGHT (1.21.5: the parrot's entity tag).
const SHOULDER_LEFT: u8 = 19;
const SHOULDER_RIGHT: u8 = 20;

/// The entries of one entity's SetEntityData as 1.21.5 defines them, in index order. Entries
/// of 26.x only (no such field, another serializer, a 26.x-only serializer) are left out, and
/// every entry of a type 1.21.5 doesn't have.
pub fn wire_values(kind: &str, values: &[(u8, i32, Value)]) -> Vec<(u8, i32, Value)> {
    let Some(layout) = layout(kind) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(values.len());
    for (index, serial, value) in values {
        if *serial < 0 {
            continue;
        }
        let Some(wire) = entity_data_1215::to_wire(kind, *index) else {
            continue;
        };
        let (serial, value) = match (kind, wire, *serial, value) {
            // 26.x keeps a shoulder parrot as its variant (an optional unsigned int: 0 for none,
            // else the variant + 1); 1.21.5 as an entity tag, empty for none.
            (
                "minecraft:player",
                SHOULDER_LEFT | SHOULDER_RIGHT,
                serializer::OPTIONAL_UNSIGNED_INT,
                Value::Id(id),
            ) => {
                let tag = if *id <= 0 {
                    Tag::compound(Vec::<(&str, Tag)>::new())
                } else {
                    Tag::compound([
                        ("id", Tag::String("minecraft:parrot".into())),
                        ("Variant", Tag::Int(*id - 1)),
                    ])
                };
                (serializer::COMPOUND_TAG, Value::Compound(tag))
            }
            _ => (*serial, value.clone()),
        };
        if layout.contains(&(wire, serial)) {
            out.push((wire, serial, value));
        }
    }
    out.sort_by_key(|(index, _, _)| *index);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serializer::*;

    fn one(kind: &str, index: u8, serial: i32, value: Value) -> Vec<(u8, i32, Value)> {
        wire_values(kind, &[(index, serial, value)])
    }

    #[test]
    fn a_pig_keeps_its_boost_and_variant_at_1_21_5s_indices() {
        // 26.3: AGE_LOCKED 17, boost 18, variant 19, sound variant 20.
        let sent = wire_values(
            "minecraft:pig",
            &[
                (17, BOOLEAN, Value::Bool(true)),
                (18, INT, Value::Int(40)),
                (19, PIG_VARIANT, Value::Id(3)),
                (20, PIG_SOUND_VARIANT, Value::Id(1)),
            ],
        );
        assert_eq!(
            sent,
            vec![(17, INT, Value::Int(40)), (18, PIG_VARIANT, Value::Id(3))]
        );
    }

    #[test]
    fn age_locked_and_sound_variants_are_dropped() {
        for kind in [
            "minecraft:sheep",
            "minecraft:cow",
            "minecraft:tadpole",
            "minecraft:squid",
        ] {
            assert!(
                one(kind, 17, BOOLEAN, Value::Bool(true)).is_empty(),
                "{kind}"
            );
        }
        assert!(one("minecraft:cat", 24, 25, Value::Id(0)).is_empty());
        assert!(one("minecraft:cat", 24, CAT_SOUND_VARIANT, Value::Id(0)).is_empty());
        // A sheep's colour moves down one: 26.3's 18 is 1.21.5's 17.
        assert_eq!(
            one("minecraft:sheep", 18, BYTE, Value::Byte(3)),
            vec![(17, BYTE, Value::Byte(3))]
        );
    }

    #[test]
    fn a_slime_size_is_the_first_entry_after_mob() {
        assert_eq!(
            one("minecraft:slime", 18, INT, Value::Int(4)),
            vec![(16, INT, Value::Int(4))]
        );
        assert_eq!(
            one("minecraft:magma_cube", 18, INT, Value::Int(2)),
            vec![(16, INT, Value::Int(2))]
        );
        assert!(one("minecraft:slime", 16, BOOLEAN, Value::Bool(true)).is_empty());
    }

    #[test]
    fn a_players_entries_follow_1_21_5s_player() {
        // 26.3: skin parts 16, main hand 15, absorption 17, score 18.
        let sent = wire_values(
            "minecraft:player",
            &[
                (17, FLOAT, Value::Float(4.0)),
                (18, INT, Value::Int(9)),
                (16, BYTE, Value::Byte(127)),
                (7, INT, Value::Int(5)),
            ],
        );
        assert_eq!(
            sent,
            vec![
                (7, INT, Value::Int(5)),
                (15, FLOAT, Value::Float(4.0)),
                (16, INT, Value::Int(9)),
                (17, BYTE, Value::Byte(127)),
            ]
        );
    }

    #[test]
    fn a_shoulder_parrot_is_an_entity_tag() {
        let sent = one("minecraft:player", 19, OPTIONAL_UNSIGNED_INT, Value::Id(3));
        let Some((19, COMPOUND_TAG, Value::Compound(tag))) = sent.first() else {
            panic!("{sent:?}");
        };
        assert_eq!(tag.get("Variant"), Some(&Tag::Int(2)));
        let none = one("minecraft:player", 20, OPTIONAL_UNSIGNED_INT, Value::Id(0));
        assert!(
            matches!(&none[..], [(20, COMPOUND_TAG, Value::Compound(t))] if t.get("id").is_none())
        );
    }

    #[test]
    fn villagers_and_zombie_villagers_lose_the_finalized_flag() {
        assert_eq!(
            wire_values(
                "minecraft:villager",
                &[
                    (18, INT, Value::Int(2)),
                    (19, VILLAGER_DATA, Value::Ids(vec![1, 2, 3])),
                    (20, BOOLEAN, Value::Bool(true)),
                ]
            ),
            vec![
                (17, INT, Value::Int(2)),
                (18, VILLAGER_DATA, Value::Ids(vec![1, 2, 3]))
            ]
        );
        assert!(one("minecraft:zombie_villager", 21, BOOLEAN, Value::Bool(true)).is_empty());
        assert_eq!(
            one(
                "minecraft:zombie_villager",
                20,
                VILLAGER_DATA,
                Value::Ids(vec![0, 0, 1])
            )
            .len(),
            1
        );
    }

    #[test]
    fn hanging_entities_lose_their_direction() {
        // 26.3 added DATA_DIRECTION at 8; the item frame's item and rotation are 8 and 9 in 1.21.5.
        let sent = wire_values(
            "minecraft:item_frame",
            &[
                (8, DIRECTION, Value::Id(2)),
                (9, ITEM_STACK, Value::Item(None)),
                (10, INT, Value::Int(3)),
            ],
        );
        assert_eq!(
            sent,
            vec![(8, ITEM_STACK, Value::Item(None)), (9, INT, Value::Int(3))]
        );
        assert_eq!(
            one("minecraft:painting", 9, PAINTING_VARIANT, Value::Id(1)),
            vec![(8, PAINTING_VARIANT, Value::Id(1))]
        );
    }

    #[test]
    fn types_that_1_21_5_lacks_send_nothing() {
        for kind in [
            "minecraft:copper_golem",
            "minecraft:nautilus",
            "minecraft:sulfur_cube",
            "minecraft:mannequin",
            "minecraft:nope",
        ] {
            assert!(one(kind, 0, BYTE, Value::Byte(1)).is_empty(), "{kind}");
        }
        assert_eq!(
            one("minecraft:zombie", 16, BOOLEAN, Value::Bool(true)).len(),
            1
        );
        assert!(one("minecraft:zombie", 16, DYE_COLOR, Value::Id(1)).is_empty());
    }

    #[test]
    fn vehicles_displays_and_the_wither_keep_their_indices() {
        for (kind, index, serial) in [
            ("minecraft:oak_boat", 13, INT),
            ("minecraft:bamboo_chest_raft", 12, BOOLEAN),
            ("minecraft:minecart", 11, OPTIONAL_BLOCK_STATE),
            ("minecraft:furnace_minecart", 13, BOOLEAN),
            ("minecraft:command_block_minecart", 14, COMPONENT),
            ("minecraft:tnt_minecart", 12, INT),
            ("minecraft:text_display", 27, BYTE),
            ("minecraft:text_display", 23, COMPONENT),
            ("minecraft:block_display", 23, BLOCK_STATE),
            ("minecraft:item_display", 24, BYTE),
            ("minecraft:firework_rocket", 9, OPTIONAL_UNSIGNED_INT),
            ("minecraft:wither", 19, INT),
            ("minecraft:armor_stand", 15, BYTE),
            ("minecraft:interaction", 10, BOOLEAN),
            ("minecraft:item", 8, ITEM_STACK),
            ("minecraft:enderman", 16, OPTIONAL_BLOCK_STATE),
        ] {
            let value = Value::Id(0);
            assert_eq!(
                one(kind, index, serial, value.clone()),
                vec![(index, serial, value)],
                "{kind} {index}"
            );
        }
    }
}
