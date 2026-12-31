//! Registered entity attributes backed by live native-order maps and queues.
use super::{
    AttributeError, Instance, Modifier, Observer,
    entity::{AttributeId, Catalog},
};
use crate::{
    attribute_map::{AttributeMap, ModifierValueError, QueryWorld, ValueKind},
    effect_attribute_modifiers::{self as effects, Definitions},
    object_open_set::{ObjectKey, ObjectOpenSet},
    stored_effect_attributes::{self as stored, AttributeAccess},
};
use std::{convert::Infallible, sync::Arc};

#[derive(Clone)]
pub struct Key {
    catalog: Arc<Catalog>,
    id: AttributeId,
    hash: i32,
}
impl Key {
    pub fn attribute(&self) -> AttributeId {
        self.id
    }
    pub fn name(&self) -> &str {
        &self.catalog.attribute(self.id).name
    }
}
impl PartialEq for Key {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.catalog, &other.catalog) && self.id == other.id
    }
}
impl Eq for Key {}
impl ObjectKey for Key {
    fn object_hash(&self) -> i32 {
        self.hash
    }
}
#[derive(Clone)]
pub struct Handle {
    owner: Arc<()>,
    index: usize,
    hash: i32,
}
impl Handle {
    pub fn index(&self) -> usize {
        self.index
    }
}
impl PartialEq for Handle {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.owner, &other.owner) && self.index == other.index
    }
}
impl Eq for Handle {}
impl ObjectKey for Handle {
    fn object_hash(&self) -> i32 {
        self.hash
    }
}
#[derive(Debug)]
pub enum Error {
    UnknownEntity,
    InvalidHolderHashes,
    NullAttribute,
    MissingAttribute,
    MissingModifier,
    MissingInstanceModifier,
    ForeignInstance,
    DuplicateModifier(String),
}
#[derive(Clone)]
struct Node {
    handle: Handle,
    key: Key,
    value: Instance,
}
/// Observer for registered attributes. Registry syncability is immutable for
/// this binding; richer virtual attributes can use AttributeMap directly.
pub struct Dirty<'a> {
    map: &'a mut AttributeMap<Key, Handle>,
    handle: Handle,
    syncable: bool,
}
impl Observer for Dirty<'_> {
    type Error = Infallible;
    fn dirty(&mut self, _: &mut Instance) -> Result<(), Infallible> {
        self.map
            .modified(Some(self.handle.clone()), |_, _| Ok(self.syncable))
    }
}
#[derive(Clone)]
struct Data<G> {
    catalog: Arc<Catalog>,
    bases: Arc<[Option<f64>]>,
    keys: Vec<Key>,
    owner: Arc<()>,
    nodes: Vec<Node>,
    next_identity: G,
}
impl<G: FnMut() -> i32> Data<G> {
    fn base(&self, key: &Key) -> Option<f64> {
        Arc::ptr_eq(&self.catalog, &key.catalog)
            .then(|| self.bases[key.id.index()])
            .flatten()
    }
    fn node(&self, h: &Handle) -> Result<&Node, Error> {
        if !Arc::ptr_eq(&self.owner, &h.owner) {
            return Err(Error::ForeignInstance);
        }
        self.nodes.get(h.index).ok_or(Error::ForeignInstance)
    }
    fn node_mut(&mut self, h: &Handle) -> Result<&mut Node, Error> {
        if !Arc::ptr_eq(&self.owner, &h.owner) {
            return Err(Error::ForeignInstance);
        }
        self.nodes.get_mut(h.index).ok_or(Error::ForeignInstance)
    }
    fn create(
        &mut self,
        map: &mut AttributeMap<Key, Handle>,
        key: Option<Key>,
    ) -> Result<Option<Handle>, Error> {
        let Some(key) = key else {
            return Ok(None);
        };
        let Some(base) = self.base(&key) else {
            return Ok(None);
        };
        let definition = self.catalog.attribute(key.id);
        let mut source = Instance::new(definition.definition);
        // Registered suppliers have no modifiers. Preserve exported base bits
        // rather than invoking an equality-short-circuiting setter here.
        source.base = base;
        let mut value = Instance::new(definition.definition);
        let handle = Handle {
            owner: self.owner.clone(),
            index: self.nodes.len(),
            hash: (self.next_identity)(),
        };
        let mut observer = Dirty {
            map,
            handle: handle.clone(),
            syncable: definition.syncable,
        };
        value
            .replace_from(&source, &mut observer)
            .map_err(convert_error)?;
        self.nodes.push(Node {
            key,
            handle: handle.clone(),
            value,
        });
        Ok(Some(handle))
    }
    fn edit<R>(
        &mut self,
        map: &mut AttributeMap<Key, Handle>,
        handle: &Handle,
        edit: impl FnOnce(&mut Instance, &mut Dirty<'_>) -> Result<R, AttributeError<Infallible>>,
    ) -> Result<R, Error> {
        let node = self.node_mut(handle)?;
        let syncable = node.key.catalog.attribute(node.key.id).syncable;
        let mut observer = Dirty {
            map,
            handle: handle.clone(),
            syncable,
        };
        edit(&mut node.value, &mut observer).map_err(convert_error)
    }
}
fn convert_error(error: AttributeError<Infallible>) -> Error {
    match error {
        AttributeError::DuplicateModifier(id) => Error::DuplicateModifier(id),
        AttributeError::Observer(e) => match e {},
    }
}
impl<G: FnMut() -> i32> QueryWorld<Key, Handle> for Data<G> {
    type Error = Error;
    fn supplier_has_attribute(
        &mut self,
        _: &mut AttributeMap<Key, Handle>,
        key: Option<Key>,
    ) -> Result<bool, Error> {
        Ok(key.is_some_and(|k| self.base(&k).is_some()))
    }
    fn supplier_has_modifier(
        &mut self,
        _: &mut AttributeMap<Key, Handle>,
        _: Option<Key>,
        _: &str,
    ) -> Result<bool, Error> {
        Ok(false)
    }
    fn supplier_value(
        &mut self,
        _: &mut AttributeMap<Key, Handle>,
        key: Option<Key>,
        kind: ValueKind,
    ) -> Result<f64, Error> {
        let key = key.ok_or(Error::NullAttribute)?;
        let base = self.base(&key).ok_or(Error::MissingAttribute)?;
        Ok(match kind {
            ValueKind::Base => base,
            ValueKind::Computed => self.catalog.attribute(key.id).definition.sanitize(base),
        })
    }
    fn supplier_modifier_value(
        &mut self,
        _: &mut AttributeMap<Key, Handle>,
        key: Option<Key>,
        _: &str,
    ) -> Result<f64, Error> {
        let key = key.ok_or(Error::NullAttribute)?;
        self.base(&key).ok_or(Error::MissingAttribute)?;
        Err(Error::MissingModifier)
    }
    fn instance_value(
        &mut self,
        _: &mut AttributeMap<Key, Handle>,
        h: Handle,
        kind: ValueKind,
    ) -> Result<f64, Error> {
        let value = &mut self.node_mut(&h)?.value;
        Ok(match kind {
            ValueKind::Computed => value.value(),
            ValueKind::Base => value.base_value(),
        })
    }
    fn instance_modifier(
        &mut self,
        _: &mut AttributeMap<Key, Handle>,
        h: Handle,
        id: &str,
    ) -> Result<Option<f64>, Error> {
        Ok(self.node(&h)?.value.modifier(id).map(|m| m.amount()))
    }
    fn set_instance_base(
        &mut self,
        map: &mut AttributeMap<Key, Handle>,
        h: Handle,
        value: f64,
    ) -> Result<(), Error> {
        self.edit(map, &h, |a, o| a.set_base_value(value, o))
    }
}
impl<G: FnMut() -> i32> AttributeAccess<Key, Handle> for Data<G> {
    type Error = Error;
    fn create_instance(
        &mut self,
        _: &mut Definitions<Key>,
        map: &mut AttributeMap<Key, Handle>,
        key: Option<Key>,
    ) -> Result<Option<Handle>, Error> {
        self.create(map, key)
    }
    fn remove_modifier(
        &mut self,
        _: &mut Definitions<Key>,
        map: &mut AttributeMap<Key, Handle>,
        h: &Handle,
        id: &str,
    ) -> Result<(), Error> {
        self.edit(map, h, |a, o| a.remove(id, o)).map(|_| ())
    }
    fn add_permanent(
        &mut self,
        _: &mut Definitions<Key>,
        map: &mut AttributeMap<Key, Handle>,
        h: &Handle,
        modifier: Modifier,
    ) -> Result<(), Error> {
        self.edit(map, h, |a, o| a.add_permanent(modifier, o))
    }
}
/// An identity allocator that can be copied with its state, so the attributes holding it can be.
pub trait Identities: FnMut() -> i32 + Send {
    fn clone_box(&self) -> Box<dyn Identities>;
}
impl<F: FnMut() -> i32 + Clone + Send + 'static> Identities for F {
    fn clone_box(&self) -> Box<dyn Identities> {
        Box::new(self.clone())
    }
}
impl Clone for Box<dyn Identities> {
    fn clone(&self) -> Self {
        // The boxed allocator's own copy, not a box around this box.
        (**self).clone_box()
    }
}
/// Owns an entity's instances and pending queues. Holder hashes come from the
/// registry runtime; instance hashes come from the supplied identity allocator.
/// Supplying oracle hashes permits reproducible JVM-order differential checks.
#[derive(Clone)]
pub struct LiveAttributes<G> {
    map: AttributeMap<Key, Handle>,
    data: Data<G>,
}
impl<G: FnMut() -> i32> LiveAttributes<G> {
    pub fn new(
        catalog: Arc<Catalog>,
        entity: &str,
        holder_hashes: &[i32],
        next_identity: G,
    ) -> Result<Self, Error> {
        let bases = catalog.default_bases(entity).ok_or(Error::UnknownEntity)?;
        if holder_hashes.len() != bases.len() {
            return Err(Error::InvalidHolderHashes);
        }
        let keys = catalog
            .attributes()
            .map(|(id, _)| Key {
                catalog: catalog.clone(),
                id,
                hash: holder_hashes[id.index()],
            })
            .collect();
        Ok(Self {
            map: AttributeMap::default(),
            data: Data {
                catalog,
                bases,
                keys,
                owner: Arc::new(()),
                nodes: Vec::new(),
                next_identity,
            },
        })
    }
    pub fn catalog(&self) -> &Arc<Catalog> {
        &self.data.catalog
    }
    pub fn key(&self, name: &str) -> Option<Key> {
        self.data
            .catalog
            .id(name)
            .map(|id| self.data.keys[id.index()].clone())
    }
    pub fn keys(&self) -> &[Key] {
        &self.data.keys
    }
    pub fn lookup(&self, key: Option<&Key>) -> Option<Handle> {
        self.map.instances.get(key)
    }
    pub fn get_instance(&mut self, key: Option<Key>) -> Result<Option<Handle>, Error> {
        self.map
            .get_instance(key, |map, key| self.data.create(map, key))
    }
    pub fn has_attribute(&mut self, key: Option<Key>) -> Result<bool, Error> {
        self.map.has_attribute(key, &mut self.data)
    }
    pub fn has_modifier(&mut self, key: Option<Key>, id: &str) -> Result<bool, Error> {
        self.map.has_modifier(key, id, &mut self.data)
    }
    pub fn value(&mut self, key: Option<Key>, kind: ValueKind) -> Result<f64, Error> {
        self.map.value(key, kind, &mut self.data)
    }
    /// The computed value exactly as the instance's cache holds it, without
    /// recomputing a dirty instance. An absent instance reads its supplier
    /// base, the same fallback `AttributeMap.getValue` uses (only an instance
    /// carries modifiers). Native `AttributeInstance.getValue` is the only
    /// thing that recomputes and clears the dirty flag, so a reader vanilla
    /// performs on some paths only must take this rather than `value`.
    pub fn cached_value(&self, key: Option<&Key>) -> Result<f64, Error> {
        if let Some(handle) = self.map.instances.get(key) {
            return Ok(self.data.node(&handle)?.value.cached_value());
        }
        let key = key.ok_or(Error::NullAttribute)?;
        let base = self.data.base(key).ok_or(Error::MissingAttribute)?;
        Ok(self
            .data
            .catalog
            .attribute(key.id)
            .definition
            .sanitize(base))
    }
    /// `cached_value` of the attribute with this registered name.
    pub fn cached_value_of(&self, name: &str) -> Result<f64, Error> {
        let key = self.key(name).ok_or(Error::MissingAttribute)?;
        self.cached_value(Some(&key))
    }
    pub fn modifier_value(&mut self, key: Option<Key>, id: &str) -> Result<f64, Error> {
        self.map
            .modifier_value(key, id, &mut self.data)
            .map_err(|e| match e {
                ModifierValueError::World(e) => e,
                ModifierValueError::MissingInstanceModifier => Error::MissingInstanceModifier,
            })
    }
    pub fn reset_base(&mut self, key: Option<Key>) -> Result<bool, Error> {
        self.map.reset_base(key, &mut self.data)
    }
    pub fn instance(&self, handle: &Handle) -> Result<&Instance, Error> {
        self.data.node(handle).map(|n| &n.value)
    }
    pub fn attribute(&self, handle: &Handle) -> Result<&Key, Error> {
        self.data.node(handle).map(|n| &n.key)
    }
    pub fn instances(&self) -> impl Iterator<Item = (&Handle, &Key, &Instance)> {
        self.data
            .nodes
            .iter()
            .map(|n| (&n.handle, &n.key, &n.value))
    }
    pub fn entries(&self) -> Vec<(Option<Key>, Option<Handle>)> {
        self.map.instances.entries()
    }
    pub fn updates(&self) -> &ObjectOpenSet<Handle> {
        &self.map.updates
    }
    pub fn updates_mut(&mut self) -> &mut ObjectOpenSet<Handle> {
        &mut self.map.updates
    }
    pub fn sync(&self) -> &ObjectOpenSet<Handle> {
        &self.map.sync
    }
    pub fn sync_mut(&mut self) -> &mut ObjectOpenSet<Handle> {
        &mut self.map.sync
    }
    pub fn edit<R>(
        &mut self,
        handle: &Handle,
        edit: impl FnOnce(&mut Instance, &mut Dirty<'_>) -> Result<R, AttributeError<Infallible>>,
    ) -> Result<R, Error> {
        self.data.edit(&mut self.map, handle, edit)
    }
    pub fn add_effect_modifiers(
        &mut self,
        definitions: &mut Definitions<Key>,
        amplifier: i32,
    ) -> Result<(), effects::Error<Error>> {
        stored::add(definitions, &mut self.map, &mut self.data, amplifier)
    }
    pub fn remove_effect_modifiers(
        &mut self,
        definitions: &mut Definitions<Key>,
    ) -> Result<(), effects::Error<Error>> {
        stored::remove(definitions, &mut self.map, &mut self.data)
    }
    /// `AttributeMap.assignAllValues`: every attribute instance present in
    /// `source` replaces the base, all modifiers and permanent modifiers of
    /// the same attribute here (`AttributeInstance.replaceFrom`), creating
    /// the target instance when this entity has the attribute and marking it
    /// dirty. Attributes this entity's supplier lacks are skipped; instances
    /// present only here stay as they are.
    pub fn assign_all_values<F: FnMut() -> i32>(
        &mut self,
        source: &LiveAttributes<F>,
    ) -> Result<(), Error> {
        let entries: Vec<_> = source
            .instances()
            .map(|(_, key, instance)| (key.name().to_owned(), instance.clone()))
            .collect();
        for (name, source) in entries {
            let Some(key) = self.key(&name) else {
                continue;
            };
            let Some(handle) = self.get_instance(Some(key))? else {
                continue;
            };
            self.edit(&handle, |value, observer| {
                value.replace_from(&source, observer)
            })?;
        }
        Ok(())
    }
    /// `AttributeMap.assignBaseValues`: every attribute instance present in
    /// `source` sets its base value on the same attribute here, creating the
    /// target instance if this entity has the attribute. Modifiers, including
    /// permanent ones, are not copied; a base equal to the current one leaves
    /// the instance clean (`AttributeInstance.setBaseValue`).
    pub fn assign_base_values<F: FnMut() -> i32>(
        &mut self,
        source: &LiveAttributes<F>,
    ) -> Result<(), Error> {
        let entries: Vec<_> = source
            .instances()
            .map(|(_, key, instance)| (key.name().to_owned(), instance.base_value()))
            .collect();
        for (name, base) in entries {
            let Some(key) = self.key(&name) else {
                continue;
            };
            let Some(handle) = self.get_instance(Some(key))? else {
                continue;
            };
            self.edit(&handle, |value, observer| {
                value.set_base_value(base, observer)
            })?;
        }
        Ok(())
    }
    /// `AttributeMap.assignPermanentModifiers`: every attribute instance
    /// present in `source` adds its permanent modifiers to the same attribute
    /// here (`AttributeInstance.addPermanentModifiers`), creating the target
    /// instance if this entity has the attribute. Transient modifiers are not
    /// copied, and the source base value is left alone.
    pub fn assign_permanent_modifiers<F: FnMut() -> i32>(
        &mut self,
        source: &LiveAttributes<F>,
    ) -> Result<(), Error> {
        let entries: Vec<_> = source
            .instances()
            .map(|(_, key, instance)| {
                (
                    key.name().to_owned(),
                    instance.permanent_modifiers().to_vec(),
                )
            })
            .collect();
        for (name, modifiers) in entries {
            let Some(key) = self.key(&name) else {
                continue;
            };
            let Some(handle) = self.get_instance(Some(key))? else {
                continue;
            };
            self.edit(&handle, |value, observer| {
                value.add_permanent_many(modifiers, observer)
            })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attributes::{Modifier, Operation};
    use serde_json::json;

    fn bits(v: f64) -> String {
        format!("{:016x}", v.to_bits())
    }

    fn catalog() -> Arc<Catalog> {
        let d = bits;
        Arc::new(
            Catalog::from_json(&json!({
                "data_version": crate::DATA_VERSION,
                "attributes": [
                    {"id": "minecraft:max_health", "default": d(20.0), "min": d(1.0), "max": d(1024.0), "syncable": true},
                    {"id": "minecraft:movement_speed", "default": d(0.1), "min": d(0.0), "max": d(1024.0), "syncable": true},
                    {"id": "minecraft:scale", "default": d(1.0), "min": d(0.0), "max": d(16.0), "syncable": true},
                ],
                "entities": {
                    "minecraft:player": {
                        "minecraft:max_health": d(20.0),
                        "minecraft:movement_speed": d(0.1),
                        "minecraft:scale": d(1.0),
                    },
                    "minecraft:zombie": {
                        "minecraft:max_health": d(20.0),
                        "minecraft:movement_speed": d(0.23),
                    },
                },
            }))
            .unwrap(),
        )
    }

    fn live(catalog: &Arc<Catalog>, entity: &str) -> LiveAttributes<Box<dyn Identities>> {
        let mut identities = 0;
        let next: Box<dyn Identities> = Box::new(move || {
            identities += 1;
            identities
        });
        LiveAttributes::new(catalog.clone(), entity, &[11, 22, 33], next).unwrap()
    }

    fn ensure(live: &mut LiveAttributes<Box<dyn Identities>>, name: &str) -> Handle {
        let key = live.key(name).unwrap();
        live.get_instance(Some(key)).unwrap().unwrap()
    }

    fn add_modifier(
        live: &mut LiveAttributes<Box<dyn Identities>>,
        handle: &Handle,
        id: &str,
        amount: f64,
        permanent: bool,
    ) {
        let modifier = Modifier::new(id, amount, Operation::AddValue).unwrap();
        live.edit(handle, |value, observer| {
            if permanent {
                value.add_permanent(modifier, observer)
            } else {
                value.add_transient(modifier, observer)
            }
        })
        .unwrap();
    }

    #[test]
    fn assign_all_values_replaces_the_base_and_every_modifier() {
        let c = catalog();
        let mut source = live(&c, "minecraft:player");
        let health = ensure(&mut source, "minecraft:max_health");
        source
            .edit(&health, |a, o| a.set_base_value(30.0, o))
            .unwrap();
        add_modifier(&mut source, &health, "test:temp", 2.0, false);
        add_modifier(&mut source, &health, "test:perm", 4.0, true);

        let mut target = live(&c, "minecraft:zombie");
        let target_health = ensure(&mut target, "minecraft:max_health");
        target
            .edit(&target_health, |a, o| a.set_base_value(10.0, o))
            .unwrap();
        add_modifier(&mut target, &target_health, "test:old", 1.0, false);
        add_modifier(&mut target, &target_health, "test:old_perm", 3.0, true);
        let speed = ensure(&mut target, "minecraft:movement_speed");
        target
            .edit(&speed, |a, o| a.set_base_value(0.5, o))
            .unwrap();
        let scale = source.key("minecraft:scale").unwrap();
        let source_scale = source.get_instance(Some(scale)).unwrap().unwrap();
        source
            .edit(&source_scale, |a, o| a.set_base_value(2.0, o))
            .unwrap();
        target.updates_mut().clear();
        target.sync_mut().clear();

        target.assign_all_values(&source).unwrap();

        let instance = target.instance(&target_health).unwrap();
        assert_eq!(instance.base_value(), 30.0);
        let mut ids: Vec<_> = instance.modifiers().iter().map(Modifier::id).collect();
        ids.sort_unstable();
        assert_eq!(ids, ["test:perm", "test:temp"]);
        assert_eq!(
            instance
                .permanent_modifiers()
                .iter()
                .map(Modifier::id)
                .collect::<Vec<_>>(),
            ["test:perm"]
        );
        assert_eq!(
            target
                .value(
                    Some(target.key("minecraft:max_health").unwrap()),
                    ValueKind::Computed
                )
                .unwrap(),
            36.0
        );
        // An instance only the target had is left alone.
        assert_eq!(
            target
                .value(
                    Some(target.key("minecraft:movement_speed").unwrap()),
                    ValueKind::Base
                )
                .unwrap(),
            0.5
        );
        // The zombie has no scale attribute, so that source instance is skipped.
        let target_scale = target.key("minecraft:scale").unwrap();
        assert!(target.lookup(Some(&target_scale)).is_none());
        assert!(
            target
                .updates()
                .values()
                .flatten()
                .any(|h| h == &target_health)
        );
        assert!(
            target
                .sync()
                .values()
                .flatten()
                .any(|h| h == &target_health)
        );
    }

    #[test]
    fn assign_base_values_copies_bases_but_no_modifiers() {
        let c = catalog();
        let mut source = live(&c, "minecraft:player");
        let health = ensure(&mut source, "minecraft:max_health");
        source
            .edit(&health, |a, o| a.set_base_value(40.0, o))
            .unwrap();
        add_modifier(&mut source, &health, "test:perm", 5.0, true);
        let speed = ensure(&mut source, "minecraft:movement_speed");
        source
            .edit(&speed, |a, o| a.set_base_value(0.25, o))
            .unwrap();

        let mut target = live(&c, "minecraft:zombie");
        target.assign_base_values(&source).unwrap();

        let key = target.key("minecraft:max_health").unwrap();
        assert_eq!(
            target.value(Some(key.clone()), ValueKind::Base).unwrap(),
            40.0
        );
        assert_eq!(
            target
                .value(Some(key.clone()), ValueKind::Computed)
                .unwrap(),
            40.0
        );
        let handle = target.lookup(Some(&key)).unwrap();
        assert!(target.instance(&handle).unwrap().modifiers().is_empty());
        assert!(
            target
                .instance(&handle)
                .unwrap()
                .permanent_modifiers()
                .is_empty()
        );
        assert_eq!(
            target
                .value(
                    Some(target.key("minecraft:movement_speed").unwrap()),
                    ValueKind::Base
                )
                .unwrap(),
            0.25
        );
        // The source's scale was never instantiated; the zombie has no scale
        // attribute, so it is skipped either way.
        let target_scale = target.key("minecraft:scale").unwrap();
        assert!(target.lookup(Some(&target_scale)).is_none());
    }

    #[test]
    fn assign_permanent_modifiers_copies_only_permanent_modifiers() {
        let c = catalog();
        let mut source = live(&c, "minecraft:player");
        let health = ensure(&mut source, "minecraft:max_health");
        source
            .edit(&health, |a, o| a.set_base_value(30.0, o))
            .unwrap();
        add_modifier(&mut source, &health, "test:temp", 2.0, false);
        add_modifier(&mut source, &health, "test:perm", 4.0, true);
        // Source instance with no modifiers still forces target creation.
        let speed = ensure(&mut source, "minecraft:movement_speed");
        source
            .edit(&speed, |a, o| a.set_base_value(0.5, o))
            .unwrap();

        let mut target = live(&c, "minecraft:zombie");
        target.assign_permanent_modifiers(&source).unwrap();

        let key = target.key("minecraft:max_health").unwrap();
        assert_eq!(
            target.value(Some(key.clone()), ValueKind::Base).unwrap(),
            20.0
        );
        assert_eq!(
            target
                .value(Some(key.clone()), ValueKind::Computed)
                .unwrap(),
            24.0
        );
        let handle = target.lookup(Some(&key)).unwrap();
        assert_eq!(
            target
                .instance(&handle)
                .unwrap()
                .modifiers()
                .iter()
                .map(Modifier::id)
                .collect::<Vec<_>>(),
            ["test:perm"]
        );
        let speed_key = target.key("minecraft:movement_speed").unwrap();
        assert_eq!(
            target
                .value(Some(speed_key.clone()), ValueKind::Base)
                .unwrap(),
            0.23
        );
        assert!(target.lookup(Some(&speed_key)).is_some());
        // Adding the same permanent modifier again is the duplicate error of
        // AttributeInstance.addModifier.
        assert!(matches!(
            target.assign_permanent_modifiers(&source),
            Err(Error::DuplicateModifier(id)) if id == "test:perm"
        ));
    }
}
