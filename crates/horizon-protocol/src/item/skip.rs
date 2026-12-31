//! Reading past the data components Horizon doesn't interpret: each
//! function consumes exactly what its vanilla StreamCodec writes
//! (DataComponents' `networkSynchronized` codecs; a component without one
//! goes as its persistent Codec's NBT, `ByteBufCodecs.fromCodecWithRegistries`).
//! Item data has no length prefix, so a component read short or long makes
//! everything after it unreadable.
use super::{Component, Nested, Template};
use crate::{
    Error, Result,
    buf::{Codec, Reader},
};

type Read = fn(&mut Reader) -> Result<()>;

/// DataComponents' registry order (1.21.5) for the ids `Component::read`
/// doesn't decode itself.
pub(super) fn component(kind: i32, r: &mut Reader) -> Result<()> {
    match kind {
        // Unit.STREAM_CODEC: glider.
        30 => Ok(()),
        // Components without a network codec go as their NBT: intangible_projectile,
        // map_decorations, debug_stick_state, recipes, lock, container_loot; and CustomData
        // (entity_data, bucket_entity_data, block_entity_data).
        19 | 38 | 48 | 49 | 50 | 51 | 57 | 69 | 70 => nbt(r),
        // A VarInt (VAR_INT, an idMapper, a registry or holderRegistry id): enchantable,
        // ominous_bottle_amplifier and the mob variants and colours.
        27 | 54 | 72..=85 | 87 | 88 | 90..=95 => varint(r),
        // FLOAT: potion_duration_scale.
        43 => f32(r),
        // ResourceLocation.STREAM_CODEC and TagKey.streamCodec: tooltip_style,
        // note_block_sound, damage_resistant, provides_banner_patterns.
        24 | 31 | 56 | 62 => ident(r),
        // AdventureModePredicate: can_place_on, can_break.
        11 | 12 => list(r, block_predicate),
        13 => list(r, attribute_modifier),
        // FoodProperties.DIRECT_STREAM_CODEC: nutrition, saturation, canAlwaysEat.
        20 => {
            varint(r)?;
            f32(r)?;
            boolean(r)
        }
        // Consumable: consumeSeconds, animation, sound, hasConsumeParticles, onConsumeEffects.
        21 => {
            f32(r)?;
            varint(r)?;
            sound(r)?;
            boolean(r)?;
            list(r, consume_effect)
        }
        // UseRemainder: one stack.
        22 => template(r),
        // UseCooldown: seconds, cooldownGroup.
        23 => {
            f32(r)?;
            optional(r, ident)
        }
        // Repairable: an item holder set.
        29 => holder_set(r),
        25 => tool(r),
        // Weapon: itemDamagePerAttack, disableBlockingForSeconds.
        26 => {
            varint(r)?;
            f32(r)
        }
        28 => equippable(r),
        // DeathProtection: deathEffects.
        32 => list(r, consume_effect),
        33 => blocks_attacks(r),
        // SuspiciousStewEffects: effect, duration.
        44 => list(r, |r| {
            varint(r)?;
            varint(r)
        }),
        // ArmorTrim: material, then Holder<TrimPattern> (assetId, description, decal).
        47 => {
            trim_material(r)?;
            holder(r, |r| {
                ident(r)?;
                nbt(r)?;
                boolean(r)
            })
        }
        // InstrumentComponent: EitherHolder<Instrument> (soundEvent, useDuration, range,
        // description).
        52 => either_holder(r, |r| {
            holder(r, |r| {
                sound(r)?;
                f32(r)?;
                f32(r)?;
                nbt(r)
            })
        }),
        // ProvidesTrimMaterial: EitherHolder<TrimMaterial>.
        53 => either_holder(r, trim_material),
        // JukeboxPlayable: EitherHolder<JukeboxSong> (soundEvent, description,
        // lengthInSeconds, comparatorOutput).
        55 => either_holder(r, |r| {
            holder(r, |r| {
                sound(r)?;
                nbt(r)?;
                f32(r)?;
                varint(r)
            })
        }),
        // BannerPatternLayers: Holder<BannerPattern> (assetId, translationKey), colour.
        63 => list(r, |r| {
            holder(r, |r| {
                ident(r)?;
                string(r)
            })?;
            varint(r)
        }),
        // PotDecorations: up to four item ids.
        65 => list(r, varint),
        // ItemContainerContents: optional stacks.
        66 => list(r, |r| super::Slot::read(r).map(drop)),
        // BlockItemStateProperties: a string to string map.
        67 => list(r, |r| {
            string(r)?;
            string(r)
        }),
        // Bees: Occupant (entityData, ticksInHive, minTicksInHive).
        68 => list(r, |r| {
            nbt(r)?;
            varint(r)?;
            varint(r)
        }),
        71 => sound(r),
        // chicken/variant: EitherHolder of a holderRegistry id.
        86 => either_holder(r, varint),
        // Holder<PaintingVariant>: width, height, assetId, title, author.
        89 => holder(r, |r| {
            varint(r)?;
            varint(r)?;
            ident(r)?;
            optional(r, nbt)?;
            optional(r, nbt)
        }),
        other => Err(Error::new(format!("unsupported item component {other}"))),
    }
}

/// EitherHolder.streamCodec: a flag, then the holder (true) or the registry key.
fn either_holder(r: &mut Reader, holder: Read) -> Result<()> {
    if r.bool()? { holder(r) } else { ident(r) }
}

fn boolean(r: &mut Reader) -> Result<()> {
    r.bool().map(drop)
}
fn varint(r: &mut Reader) -> Result<()> {
    r.varint().map(drop)
}
fn f32(r: &mut Reader) -> Result<()> {
    r.f32().map(drop)
}
/// ByteBufCodecs.STRING_UTF8.
fn string(r: &mut Reader) -> Result<()> {
    r.string(32767).map(drop)
}
/// Identifier.STREAM_CODEC, ResourceKey.streamCodec.
fn ident(r: &mut Reader) -> Result<()> {
    string(r)
}
/// A text component or compound (fromCodecWithRegistries, COMPOUND_TAG).
fn nbt(r: &mut Reader) -> Result<()> {
    r.nbt().map(drop)
}
fn template(r: &mut Reader) -> Result<()> {
    Template::read(r).map(drop)
}
/// ByteBufCodecs.optional: a flag, then the value.
fn optional(r: &mut Reader, value: Read) -> Result<()> {
    if r.bool()? { value(r) } else { Ok(()) }
}
/// ByteBufCodecs.list and map: a VarInt count, then the elements (a map's
/// key and value each). Every element is at least a byte, so the count
/// can't pass what is left.
fn list(r: &mut Reader, element: Read) -> Result<()> {
    let n = r.count(r.remaining())?;
    (0..n).try_for_each(|_| element(r))
}
/// ByteBufCodecs.holder: 0 and the value itself, or the registry id plus one.
fn holder(r: &mut Reader, direct: Read) -> Result<()> {
    if r.varint()? == 0 { direct(r) } else { Ok(()) }
}
/// ByteBufCodecs.holderSet: 0 and a tag id, or the size plus one and the ids.
fn holder_set(r: &mut Reader) -> Result<()> {
    match r.varint()? {
        0 => ident(r),
        n => {
            let n = usize::try_from(n - 1).map_err(|_| Error::new("negative holder set size"))?;
            if n > r.remaining() {
                return Err(Error::new("holder set past the end"));
            }
            (0..n).try_for_each(|_| varint(r))
        }
    }
}
/// SoundEvent.STREAM_CODEC: a holder of a location and an optional fixed range.
fn sound(r: &mut Reader) -> Result<()> {
    holder(r, |r| {
        ident(r)?;
        optional(r, f32)
    })
}
/// TrimMaterial.STREAM_CODEC: a holder of the MaterialAssetGroup (the base asset name and
/// per-equipment-asset overrides) and a description.
fn trim_material(r: &mut Reader) -> Result<()> {
    holder(r, |r| {
        string(r)?;
        list(r, |r| {
            ident(r)?;
            string(r)
        })?;
        nbt(r)
    })
}
/// MobEffectInstance: the effect id, then its Details.
fn mob_effect(r: &mut Reader) -> Result<()> {
    varint(r)?;
    effect_details(r)
}
/// MobEffectInstance.Details: amplifier, duration, ambient, showParticles, showIcon, then the
/// hidden effect's Details, recursively.
fn effect_details(r: &mut Reader) -> Result<()> {
    let _nested = Nested::enter()?;
    varint(r)?;
    varint(r)?;
    boolean(r)?;
    boolean(r)?;
    boolean(r)?;
    optional(r, effect_details)
}
/// ConsumeEffect.STREAM_CODEC: the consume_effect_type id, then that type's fields.
fn consume_effect(r: &mut Reader) -> Result<()> {
    match r.varint()? {
        // apply_effects: effects, probability.
        0 => {
            list(r, mob_effect)?;
            f32(r)
        }
        // remove_effects: a mob effect holder set.
        1 => holder_set(r),
        // clear_all_effects.
        2 => Ok(()),
        // teleport_randomly: diameter.
        3 => f32(r),
        // play_sound.
        4 => sound(r),
        other => Err(Error::new(format!("unknown consume effect type {other}"))),
    }
}
/// BlockPredicate: blocks, properties, nbt, then DataComponentMatchers (exact, partial).
fn block_predicate(r: &mut Reader) -> Result<()> {
    optional(r, holder_set)?;
    // StatePropertiesPredicate: PropertyMatchers, each a name and an
    // Either<ExactMatcher (value), RangedMatcher (min, max)>.
    optional(r, |r| {
        list(r, |r| {
            string(r)?;
            if r.bool()? {
                string(r)
            } else {
                optional(r, string)?;
                optional(r, string)
            }
        })
    })?;
    optional(r, nbt)?;
    // DataComponentExactPredicate: TypedDataComponents, a component type id and its value.
    list(r, |r| {
        let kind = r.varint()?;
        Component::read(kind, r).map(drop)
    })?;
    // DataComponentPredicate.SINGLE_STREAM_CODEC: a data_component_predicate_type id, then
    // the predicate as NBT (fromCodecWithRegistries).
    list(r, |r| {
        varint(r)?;
        nbt(r)
    })
}
/// ItemAttributeModifiers.Entry: attribute, modifier (id, amount, operation), slot.
fn attribute_modifier(r: &mut Reader) -> Result<()> {
    varint(r)?;
    ident(r)?;
    r.f64()?;
    varint(r)?;
    varint(r)
}
/// Tool: rules (blocks, speed, correctForDrops), defaultMiningSpeed, damagePerBlock,
/// canDestroyBlocksInCreative.
fn tool(r: &mut Reader) -> Result<()> {
    list(r, |r| {
        holder_set(r)?;
        optional(r, f32)?;
        optional(r, boolean)
    })?;
    f32(r)?;
    varint(r)?;
    boolean(r)
}
/// Equippable: slot, equipSound, assetId, cameraOverlay, allowedEntities, dispensable,
/// swappable, damageOnHurt, equipOnInteract.
fn equippable(r: &mut Reader) -> Result<()> {
    varint(r)?;
    sound(r)?;
    optional(r, ident)?;
    optional(r, ident)?;
    optional(r, holder_set)?;
    (0..4).try_for_each(|_| boolean(r))
}
/// BlocksAttacks: blockDelaySeconds, disableCooldownScale, damageReductions (angle, type,
/// base, factor), itemDamage (threshold, base, factor), bypassedBy, blockSound, disableSound.
fn blocks_attacks(r: &mut Reader) -> Result<()> {
    f32(r)?;
    f32(r)?;
    list(r, |r| {
        f32(r)?;
        optional(r, holder_set)?;
        f32(r)?;
        f32(r)
    })?;
    (0..3).try_for_each(|_| f32(r))?;
    // bypassedBy: a damage type tag (TagKey.streamCodec).
    optional(r, ident)?;
    optional(r, sound)?;
    optional(r, sound)
}
/// PotionContents' customEffects and customName (`Component::read` reads
/// the potion and colour before them).
pub(super) fn potion_effects_and_name(r: &mut Reader) -> Result<()> {
    list(r, mob_effect)?;
    optional(r, string)
}
