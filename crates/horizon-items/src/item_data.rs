//! Item stack components beyond count and damage: enchantments, stored
//! (book) enchantments, `repair_cost`, `custom_name`, `potion_contents` and
//! `trim`, with their NBT form in vanilla's `components` compound.
use crate::items::ItemStack;
use horizon_world::nbt::{JavaString, Tag};
use std::sync::Arc;

/// Enchantment id and level, in insertion order.
pub type Levels = Vec<(Arc<str>, u32)>;

#[derive(Clone, Debug, Default)]
pub struct StackData {
    /// `minecraft:enchantments`.
    pub enchantments: Levels,
    /// `minecraft:stored_enchantments` (enchanted books).
    pub stored_enchantments: Levels,
    /// `minecraft:repair_cost` (anvil prior-work penalty).
    pub repair_cost: u32,
    /// The original `minecraft:custom_name` component; plain text is derived
    /// when gameplay needs it, so styled names have one source of truth.
    pub custom_name: Option<Tag>,
    /// `minecraft:potion_contents.potion`.
    pub potion: Option<Arc<str>>,
    /// The rest of `minecraft:potion_contents` (`custom_color`, `custom_effects`,
    /// `custom_name`), kept as saved.
    pub potion_extra: Vec<(String, Tag)>,
    /// `minecraft:trim`: (material, pattern).
    pub trim: Option<(Arc<str>, Arc<str>)>,
    /// `minecraft:container` (shulker boxes): the non-empty slots.
    pub container: Vec<(u8, ItemStack)>,
    /// `minecraft:charged_projectiles` (a loaded crossbow).
    pub charged: Vec<ItemStack>,
    /// `minecraft:fireworks`: flight duration and explosions (None: the
    /// item's default).
    pub fireworks: Option<(u8, Vec<crate::firework::FireworkExplosion>)>,
    /// `minecraft:map_id` (filled maps).
    pub map_id: Option<i32>,
    /// `minecraft:writable_book_content` pages.
    pub writable_pages: Vec<String>,
    /// `minecraft:written_book_content`.
    pub written: Option<WrittenBook>,
    /// `minecraft:banner_patterns` (banners and shields).
    pub banner_patterns: Vec<crate::banner_layer::BannerLayer>,
    /// `minecraft:base_color` (a shield's dye).
    pub base_color: Option<Arc<str>>,
    /// The raid captain's banner: `minecraft:banner_patterns` with the
    /// ominous layers, its item name, rarity and hidden tooltip.
    pub ominous_banner: bool,
    /// `minecraft:ominous_bottle_amplifier` (None: the item's default, 0).
    pub ominous_amplifier: Option<u8>,
    /// `minecraft:dyed_color` (leather armour, wolf armour, ... as RGB).
    pub dyed_color: Option<i32>,
    /// `minecraft:firework_explosion` (a firework star).
    pub firework_explosion: Option<crate::firework::FireworkExplosion>,
    /// `minecraft:pot_decorations`: back, left, right, front sherds.
    pub pot_decorations: Option<Box<[Option<ItemStack>; 4]>>,
    /// `minecraft:bundle_contents`.
    pub bundle_contents: Vec<ItemStack>,
    /// `BundleContents.selectedItem`: runtime only, never saved or sent.
    pub bundle_selected: BundleSelected,
    /// `minecraft:suspicious_stew_effects`: (effect id, duration).
    pub stew_effects: Vec<(Arc<str>, i32)>,
    /// `minecraft:map_post_processing`: 0 lock, 1 scale.
    pub map_post_processing: Option<u8>,
    /// Components Horizon does not model (lore, custom data, item name,
    /// max stack size...), kept as their saved values in key order.
    pub other: Vec<(String, Tag)>,
    /// What the server sent for this stack, for sending it back unchanged.
    pub wire: Wire,
}
/// `ItemEnchantments.equals`: the levels are an `Object2IntOpenHashMap`, so the
/// component is equal whatever order its enchantments were added in.
fn levels_eq(a: &Levels, b: &Levels) -> bool {
    a.len() == b.len()
        && a.iter()
            .all(|(id, level)| b.iter().any(|(other, l)| other == id && l == level))
}
impl PartialEq for StackData {
    fn eq(&self, other: &Self) -> bool {
        levels_eq(&self.enchantments, &other.enchantments)
            && levels_eq(&self.stored_enchantments, &other.stored_enchantments)
            && self.repair_cost == other.repair_cost
            && self.custom_name == other.custom_name
            && self.potion == other.potion
            && self.potion_extra == other.potion_extra
            && self.trim == other.trim
            && self.container == other.container
            && self.charged == other.charged
            && self.fireworks == other.fireworks
            && self.map_id == other.map_id
            && self.writable_pages == other.writable_pages
            && self.written == other.written
            && self.banner_patterns == other.banner_patterns
            && self.base_color == other.base_color
            && self.ominous_banner == other.ominous_banner
            && self.ominous_amplifier == other.ominous_amplifier
            && self.dyed_color == other.dyed_color
            && self.firework_explosion == other.firework_explosion
            && self.pot_decorations == other.pot_decorations
            && self.bundle_contents == other.bundle_contents
            && self.bundle_selected == other.bundle_selected
            && self.stew_effects == other.stew_effects
            && self.map_post_processing == other.map_post_processing
            && self.other == other.other
            && self.wire == other.wire
    }
}
/// The component patch a server sent for a stack, as the creative slot packet
/// writes it, and the stack Horizon decoded from it, to tell whether anything
/// changed since. Like vanilla's `BundleContents.selectedItem` it is left out
/// when stacks are compared.
#[derive(Clone, Debug, Default)]
pub struct Wire(Option<Arc<(ItemStack, Arc<[u8]>)>>);
impl Wire {
    pub fn new(decoded: ItemStack, patch: Arc<[u8]>) -> Self {
        Self(Some(Arc::new((decoded, patch))))
    }
    /// The server's patch, whether or not the stack changed since.
    pub fn patch(&self) -> Option<&[u8]> {
        self.0.as_deref().map(|(_, patch)| &**patch)
    }
}
impl PartialEq for Wire {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
/// A bundle's selected item index (-1: none). Like vanilla's
/// `BundleContents.equals` it is left out when stacks are compared.
#[derive(Clone, Copy, Debug)]
pub struct BundleSelected(pub i32);
impl Default for BundleSelected {
    fn default() -> Self {
        Self(-1)
    }
}
impl PartialEq for BundleSelected {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
/// The components `components_tag` writes from modelled fields.
const MODELLED: &[&str] = &[
    "minecraft:banner_patterns",
    "minecraft:base_color",
    "minecraft:bundle_contents",
    "minecraft:charged_projectiles",
    "minecraft:container",
    "minecraft:custom_name",
    "minecraft:damage",
    "minecraft:dyed_color",
    "minecraft:enchantments",
    "minecraft:firework_explosion",
    "minecraft:fireworks",
    "minecraft:map_id",
    "minecraft:map_post_processing",
    "minecraft:ominous_bottle_amplifier",
    "minecraft:pot_decorations",
    "minecraft:potion_contents",
    "minecraft:repair_cost",
    "minecraft:stored_enchantments",
    "minecraft:suspicious_stew_effects",
    "minecraft:trim",
    "minecraft:writable_book_content",
    "minecraft:written_book_content",
];
impl StackData {
    pub fn custom_name_plain(&self) -> Option<String> {
        self.custom_name.as_ref().and_then(read_text)
    }

    /// A preserved component's saved value.
    pub fn other(&self, id: &str) -> Option<&Tag> {
        if id == "minecraft:custom_name" {
            return self.custom_name.as_ref();
        }
        self.other.iter().find(|(k, _)| k == id).map(|(_, v)| v)
    }
    /// `SetNameFunction.run`: retain a loot name as its original component.
    pub fn set_loot_name(&mut self, id: &str, text: &serde_json::Value) {
        let tag = horizon_client_core::scoreboard::json_to_tag(text);
        self.set_other(id, Some(tag));
    }
    /// `SetComponentsFunction`: one component of a loot patch, in its JSON
    /// form. Trim is modelled; the rest keep their saved components.
    /// A null value removes the component.
    pub fn set_loot_component(&mut self, id: &str, value: &serde_json::Value) {
        let tag = (!value.is_null()).then(|| horizon_client_core::scoreboard::json_to_tag(value));
        match id {
            "minecraft:trim" => {
                self.trim = match (value["material"].as_str(), value["pattern"].as_str()) {
                    (Some(material), Some(pattern)) => {
                        Some((Arc::from(material), Arc::from(pattern)))
                    }
                    _ => None,
                };
            }
            "minecraft:written_book_content" => {
                self.written = (!value.is_null()).then(|| WrittenBook::from_component_json(value));
            }
            "minecraft:banner_patterns" => {
                self.banner_patterns = crate::banner_layer::layers_from_nbt(tag.as_ref());
            }
            "minecraft:firework_explosion" => {
                self.firework_explosion = tag.as_ref().map(explosion_from);
            }
            "minecraft:fireworks" => {
                self.fireworks = tag
                    .as_ref()
                    .map(|t| {
                        let flight = t
                            .get("flight_duration")
                            .and_then(int)
                            .unwrap_or(0)
                            .clamp(0, 255) as u8;
                        let explosions = match t.get("explosions") {
                            Some(Tag::List(list)) => list.iter().map(explosion_from).collect(),
                            _ => Vec::new(),
                        };
                        (flight, explosions)
                    })
                    .filter(|(flight, explosions)| !(*flight == 1 && explosions.is_empty()));
            }
            "minecraft:container" => {
                self.container = match tag.as_ref() {
                    Some(Tag::List(list)) => list
                        .iter()
                        .filter_map(|entry| {
                            Some((
                                entry.get("slot").and_then(int)?.clamp(0, 255) as u8,
                                template_from(entry.get("item")?)?,
                            ))
                        })
                        .collect(),
                    _ => Vec::new(),
                };
            }
            "minecraft:bundle_contents" => {
                self.bundle_contents = match tag.as_ref() {
                    Some(Tag::List(list)) => list.iter().filter_map(template_from).collect(),
                    _ => Vec::new(),
                };
            }
            "minecraft:charged_projectiles" => {
                self.charged = match tag.as_ref() {
                    Some(Tag::List(list)) => list
                        .iter()
                        .filter_map(crate::item_nbt::item_from_nbt)
                        .collect(),
                    _ => Vec::new(),
                };
            }
            _ => self.set_other(id, tag),
        }
    }
    /// Set (or with None remove) a preserved component.
    pub fn set_other(&mut self, id: &str, value: Option<Tag>) {
        self.other.retain(|(k, _)| k != id);
        if id == "minecraft:custom_name" {
            self.custom_name = value
                .filter(|tag| read_text(tag).is_some())
                .map(collapsed_text);
            return;
        }
        if let Some(v) = value {
            self.other.push((id.to_owned(), v));
            self.other.sort_by(|a, b| a.0.cmp(&b.0));
        }
    }
    /// `DebugStickState.properties().get(block)`: the property selected for
    /// `block` in `minecraft:debug_stick_state`.
    pub fn debug_stick_property(&self, block: &str) -> Option<String> {
        let Tag::Compound(map) = self.other("minecraft:debug_stick_state")? else {
            return None;
        };
        match map.get(&JavaString::from(block))? {
            Tag::String(property) => Some(property.to_string_lossy()),
            _ => None,
        }
    }
    /// `DebugStickState.withProperty(block, property)`.
    pub fn set_debug_stick_property(&mut self, block: &str, property: &str) {
        let mut map = match self.other("minecraft:debug_stick_state") {
            Some(Tag::Compound(map)) => map.clone(),
            _ => Default::default(),
        };
        map.insert(
            JavaString::from(block),
            Tag::String(JavaString::from(property)),
        );
        self.set_other("minecraft:debug_stick_state", Some(Tag::Compound(map)));
    }
}
/// `Raid.getBannerComponentPatch`: the ominous banner's pattern layers.
pub const OMINOUS_LAYERS: [(&str, &str); 8] = [
    ("rhombus", "cyan"),
    ("stripe_bottom", "light_gray"),
    ("stripe_center", "gray"),
    ("border", "light_gray"),
    ("stripe_middle", "black"),
    ("half_horizontal", "light_gray"),
    ("circle", "light_gray"),
    ("border", "black"),
];

/// The raid captain banner's default tooltip setting, stored by vanilla as a
/// component but represented by `StackData::ominous_banner` in Horizon.
fn ominous_tooltip_display() -> Tag {
    Tag::compound([(
        "hidden_components",
        Tag::List(vec![Tag::String("minecraft:banner_patterns".into())]),
    )])
}

/// `WrittenBookContent` with the pages as plain text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WrittenBook {
    pub title: String,
    pub author: String,
    pub generation: u8,
    pub pages: Vec<String>,
    /// Each page's component when it is not a plain string, so that its
    /// click events survive; empty or one per page.
    pub page_tags: Vec<Tag>,
    /// `WrittenBookContent.resolved`: the pages' selectors have been replaced.
    pub resolved: bool,
}
/// A `Filterable<T>` JSON value's raw value: `{raw: .., filtered: ..}` or the
/// value itself.
fn filterable_json_raw(v: &serde_json::Value) -> &serde_json::Value {
    match v {
        serde_json::Value::Object(o)
            if o.contains_key("raw") && o.keys().all(|k| k == "raw" || k == "filtered") =>
        {
            &o["raw"]
        }
        _ => v,
    }
}
/// A page component as its `Filterable<Component>` JSON writes it.
fn written_page_from_json(v: &serde_json::Value) -> (String, Tag) {
    let tag = plain_component(&horizon_client_core::scoreboard::json_to_tag(
        filterable_json_raw(v),
    ));
    let text = read_text(&tag).unwrap_or_default();
    (text, tag)
}
impl WrittenBook {
    pub const PAGE_LENGTH: usize = 32767;
    /// A resolved component JSON value as the NBT its codec writes, simple
    /// literal text collapsed to a string (for `resolvePage` results).
    pub fn component_tag(json: &serde_json::Value) -> Tag {
        fn convert(v: &serde_json::Value) -> Tag {
            match v {
                serde_json::Value::Array(a) => Tag::List(a.iter().map(convert).collect()),
                serde_json::Value::Object(o) => Tag::compound(
                    o.iter()
                        .map(|(k, v)| (k.as_str(), convert(v)))
                        .collect::<Vec<_>>(),
                ),
                other => horizon_client_core::scoreboard::json_to_tag(other),
            }
        }
        plain_component(&convert(json))
    }
    /// `WrittenBookContent.EMPTY`: no title, author or pages, resolved.
    pub fn empty() -> Self {
        Self {
            resolved: true,
            ..Self::default()
        }
    }
    /// `WrittenBookContent.markResolved`: the same content, flagged resolved.
    pub fn mark_resolved(&self) -> Self {
        Self {
            resolved: true,
            ..self.clone()
        }
    }
    /// `WrittenBookContent.withReplacedPages`: new pages, resolved reset.
    pub fn with_replaced_pages(&self, pages: Vec<(String, Tag)>) -> Self {
        let (pages, page_tags) = pages.into_iter().unzip();
        Self {
            pages,
            page_tags,
            resolved: false,
            ..self.clone()
        }
    }
    /// `WrittenBookContent.isPageTooLarge`: the component's JSON encoding is
    /// longer than 32767 UTF-16 units (`GsonHelper.encodesLongerThan`).
    pub fn is_page_too_large(tag: &Tag) -> bool {
        let json = horizon_client_core::scoreboard::tag_to_json(tag);
        serde_json::to_string(&json).is_ok_and(|s| s.encode_utf16().count() > Self::PAGE_LENGTH)
    }
    /// `WrittenBookContent.resolvePage`: update one page with `resolve`; a
    /// failed update keeps the original component, and a page over the limit
    /// rejects the whole book (None).
    pub fn resolve_page(
        &self,
        page: usize,
        resolve: &mut dyn FnMut(&Tag) -> Result<Tag, ()>,
    ) -> Option<(String, Tag)> {
        let raw = if self.page_tags.len() == self.pages.len() {
            self.page_tags[page].clone()
        } else {
            Tag::String(self.pages[page].as_str().into())
        };
        let tag = match resolve(&raw) {
            Ok(tag) if !Self::is_page_too_large(&tag) => tag,
            Ok(_) => return None,
            Err(()) => return Some((read_text(&raw).unwrap_or_default(), raw)),
        };
        Some((read_text(&tag).unwrap_or_default(), tag))
    }
    /// `WrittenBookContent.resolve`: every page resolved; None when already
    /// resolved or a page is too large.
    pub fn resolve(&self, resolve: &mut dyn FnMut(&Tag) -> Result<Tag, ()>) -> Option<Self> {
        if self.resolved {
            return None;
        }
        let mut pages = Vec::with_capacity(self.pages.len());
        for i in 0..self.pages.len() {
            pages.push(self.resolve_page(i, resolve)?);
        }
        Some(Self {
            resolved: true,
            ..self.with_replaced_pages(pages)
        })
    }
    /// `WrittenBookContent.resolveForItem`: resolve the written book stack in
    /// place; true when the pages resolved, false when it stays unresolved
    /// (marked resolved) or has no content.
    pub fn resolve_for_item(
        stack: &mut ItemStack,
        resolve: &mut dyn FnMut(&Tag) -> Result<Tag, ()>,
    ) -> bool {
        let Some(book) = stack.data().and_then(|d| d.written.clone()) else {
            return false;
        };
        if book.resolved {
            return false;
        }
        match book.resolve(resolve) {
            Some(resolved) => {
                stack.data_mut().written = Some(resolved);
                true
            }
            None => {
                stack.data_mut().written = Some(book.mark_resolved());
                false
            }
        }
    }
    /// A `written_book_content` component from its JSON form (a loot
    /// function's component patch or `SetComponentsFunction`).
    pub fn from_component_json(v: &serde_json::Value) -> Self {
        let obj = v.as_object();
        let text = |key: &str| -> Option<String> {
            let value = obj?.get(key)?;
            let raw = filterable_json_raw(value);
            match raw {
                serde_json::Value::String(s) => Some(s.clone()),
                _ => read_text(&horizon_client_core::scoreboard::json_to_tag(raw)),
            }
        };
        let pages = obj
            .and_then(|o| o.get("pages"))
            .and_then(serde_json::Value::as_array)
            .map(|list| list.iter().map(written_page_from_json).collect::<Vec<_>>())
            .unwrap_or_default();
        let (pages, page_tags) = pages.into_iter().unzip();
        Self {
            title: text("title").unwrap_or_default(),
            author: obj
                .and_then(|o| o.get("author"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            generation: obj
                .and_then(|o| o.get("generation"))
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0)
                .clamp(0, 3) as u8,
            pages,
            page_tags,
            resolved: obj
                .and_then(|o| o.get("resolved"))
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
        }
    }
    /// `SetWrittenBookPagesFunction.pages`: a list of `Filterable<Component>`
    /// JSON values as page text/components.
    pub fn pages_from_json(v: Option<&serde_json::Value>) -> Vec<(String, Tag)> {
        v.and_then(serde_json::Value::as_array)
            .map(|list| list.iter().map(written_page_from_json).collect())
            .unwrap_or_default()
    }
    /// `SetBookCoverFunction.apply`: the named title, author or generation
    /// replaced, the pages and resolved flag kept.
    pub fn with_cover_json(&self, f: &serde_json::Value) -> Self {
        let title = f
            .get("title")
            .map(|v| match filterable_json_raw(v) {
                serde_json::Value::String(s) => s.clone(),
                other => read_text(&horizon_client_core::scoreboard::json_to_tag(other))
                    .unwrap_or_default(),
            })
            .unwrap_or_else(|| self.title.clone());
        let author = f
            .get("author")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| self.author.clone());
        let generation = f
            .get("generation")
            .and_then(serde_json::Value::as_i64)
            .map(|g| g.clamp(0, 3) as u8)
            .unwrap_or(self.generation);
        Self {
            title,
            author,
            generation,
            ..self.clone()
        }
    }
}
impl StackData {
    pub fn is_empty(&self) -> bool {
        self.wire.0.is_none() && *self == Self::default()
    }
}

/// `BlockItem.onDestroyed` (`ItemStack.onDestroyed` for a container item): the
/// stack's `container` is emptied and the stacks it held come back in slot
/// order — `ItemUtils.onContainerDestroyed` drops each where the entity lay.
pub fn destroyed_container(stack: &mut ItemStack) -> Vec<ItemStack> {
    let Some(data) = stack.extra.as_deref_mut() else {
        return Vec::new();
    };
    if data.container.is_empty() {
        return Vec::new();
    }
    // `set(CONTAINER, ItemContainerContents.EMPTY)`: no slot left filled.
    let mut held = std::mem::take(&mut data.container);
    stack.tidy();
    // `nonEmptyItemCopyStream` walks the 256 slots in order.
    held.sort_by_key(|(slot, _)| *slot);
    held.into_iter().map(|(_, stack)| stack).collect()
}

impl ItemStack {
    pub fn new(item: &str, count: u32) -> Self {
        Self {
            item: Arc::from(item),
            count,
            damage: 0,
            extra: None,
        }
    }
    pub fn data(&self) -> Option<&StackData> {
        self.extra.as_deref()
    }
    /// The stack's own `max_stack_size` component: `Some(1)` when the stack
    /// removes it (`!minecraft:max_stack_size`, `ItemStack.getMaxStackSize`'s
    /// `getOrDefault` default of 1), `None` when it leaves the item's.
    pub fn own_max_stack_size(&self) -> Option<u32> {
        let data = self.data();
        if data.is_some_and(|d| d.other("!minecraft:max_stack_size").is_some()) {
            return Some(1);
        }
        match data.and_then(|d| d.other("minecraft:max_stack_size")) {
            Some(Tag::Int(n)) => Some((*n).clamp(1, 99) as u32),
            _ => None,
        }
    }
    /// `ItemStack.getMaxStackSize` without Carpet's shulker rule: the stack's
    /// own `max_stack_size`, else the item's. A removed component is 1, not
    /// the item's size.
    pub fn max_stack_size(&self, items: &crate::items::Items) -> u32 {
        self.own_max_stack_size()
            .unwrap_or_else(|| items.get(&self.item).map_or(64, |i| i.max_stack))
    }
    /// The patch the server sent for this stack, while the stack is still what
    /// it decoded to (its count aside); None once anything else changed.
    pub fn wire_patch(&self) -> Option<Arc<[u8]>> {
        let (decoded, patch) = &**self.data()?.wire.0.as_ref()?;
        let none = StackData::default();
        (decoded.item == self.item
            && decoded.damage == self.damage
            && decoded.data().unwrap_or(&none) == self.data().unwrap_or(&none))
        .then(|| patch.clone())
    }
    pub fn data_mut(&mut self) -> &mut StackData {
        self.extra.get_or_insert_with(Box::default)
    }
    /// Drops an all-default component box so equal stacks compare equal.
    pub fn tidy(&mut self) {
        if self.extra.as_ref().is_some_and(|d| d.is_empty()) {
            self.extra = None;
        }
    }
    pub fn enchantments(&self) -> &[(Arc<str>, u32)] {
        self.data().map_or(&[], |d| &d.enchantments)
    }
    pub fn stored_enchantments(&self) -> &[(Arc<str>, u32)] {
        self.data().map_or(&[], |d| &d.stored_enchantments)
    }
    /// `EnchantmentHelper.getItemEnchantmentLevel` (0 when absent).
    pub fn enchantment_level(&self, id: &str) -> u32 {
        self.enchantments()
            .iter()
            .find(|(e, _)| &**e == id)
            .map_or(0, |(_, l)| *l)
    }
    /// The component an anvil/grindstone works on: stored for books.
    pub fn crafting_enchantments(&self) -> &[(Arc<str>, u32)] {
        if &*self.item == "minecraft:enchanted_book" {
            self.stored_enchantments()
        } else {
            self.enchantments()
        }
    }
    pub fn set_crafting_enchantments(&mut self, levels: Levels) {
        if &*self.item == "minecraft:enchanted_book" {
            self.data_mut().stored_enchantments = levels;
        } else {
            self.data_mut().enchantments = levels;
        }
        self.tidy();
    }
    /// `ItemStack.enchant`: upgrade to the higher level.
    pub fn enchant(&mut self, id: &str, level: u32) {
        let book = &*self.item == "minecraft:enchanted_book";
        let data = self.data_mut();
        let list = if book {
            &mut data.stored_enchantments
        } else {
            &mut data.enchantments
        };
        upgrade(list, id, level);
    }
    pub fn has_any_enchantments(&self) -> bool {
        !self.enchantments().is_empty() || !self.stored_enchantments().is_empty()
    }
    /// `ItemStack.hasFoil`: an explicit `minecraft:enchantment_glint_override`
    /// component wins, then the item's default override (`item_glint`), then a
    /// non-empty `minecraft:enchantments` component (`Item.isFoil` is
    /// `ItemStack.isEnchanted`; stored book enchantments do not count).
    pub fn has_foil(&self, item_glint: bool) -> bool {
        if let Some(Tag::Byte(flag)) = self
            .data()
            .and_then(|d| d.other("minecraft:enchantment_glint_override"))
        {
            return *flag != 0;
        }
        item_glint || !self.enchantments().is_empty()
    }
    pub fn repair_cost(&self) -> u32 {
        self.data().map_or(0, |d| d.repair_cost)
    }
    pub fn custom_name(&self) -> Option<String> {
        self.data()?.custom_name_plain()
    }
    /// `ResolvableProfile.name`: a bare profile string or its `name` field.
    pub fn profile_name(&self) -> Option<String> {
        let profile = self.data()?.other("minecraft:profile")?;
        string(profile).or_else(|| profile.get("name").and_then(string))
    }
    /// `minecraft:item_name` in the current language (`getItemName`'s
    /// component). It stays in the patch as loaded, so a translatable name
    /// saves and reaches clients unchanged; the ominous banner's is modelled
    /// by `ominous_banner` instead.
    pub fn item_name(&self) -> Option<String> {
        let name = self.data()?.other("minecraft:item_name")?;
        Some(horizon_client_core::component::name_text(name).plain())
    }
    pub fn potion(&self) -> Option<&str> {
        self.data().and_then(|d| d.potion.as_deref())
    }
    /// `PotionContents.customEffects` as saved: (id, duration, amplifier). Both
    /// default to 0 like `MobEffectInstance.CODEC`.
    pub fn custom_potion_effects(&self) -> Vec<(String, i32, i32)> {
        let Some((_, Tag::List(list))) = self
            .data()
            .and_then(|d| d.potion_extra.iter().find(|(k, _)| k == "custom_effects"))
        else {
            return Vec::new();
        };
        list.iter()
            .filter_map(|e| {
                Some((
                    string(e.get("id")?)?,
                    e.get("duration").and_then(int).unwrap_or(0) as i32,
                    e.get("amplifier").and_then(int).unwrap_or(0).clamp(0, 255) as i32,
                ))
            })
            .collect()
    }
    /// `DataComponents.POTION_DURATION_SCALE` with the item's default: 0.125
    /// for a tipped arrow, 0.25 for a lingering potion, else 1.
    pub fn potion_duration_scale(&self) -> f32 {
        match self
            .data()
            .and_then(|d| d.other("minecraft:potion_duration_scale"))
        {
            Some(Tag::Float(bits)) => f32::from_bits(*bits),
            Some(Tag::Double(bits)) => f64::from_bits(*bits) as f32,
            Some(t) if int(t).is_some() => int(t).unwrap_or(1) as f32,
            _ => match &*self.item {
                "minecraft:tipped_arrow" => 0.125,
                "minecraft:lingering_potion" => 0.25,
                _ => 1.0,
            },
        }
    }
    pub fn with_potion(mut self, potion: &str) -> Self {
        self.data_mut().potion = Some(Arc::from(potion));
        self
    }
    /// `ItemStack.isSameItemSameComponents`.
    pub fn same_item_same_components(&self, other: &Self) -> bool {
        self.item == other.item && self.damage == other.damage && self.data() == other.data()
    }
    /// `ItemStack.transmuteCopy`: another item keeping every component.
    pub fn transmute(&self, item: &str, count: u32) -> Self {
        let mut stack = Self {
            item: Arc::from(item),
            count,
            ..self.clone()
        };
        stack.tidy();
        stack
    }
}
/// `ItemEnchantments.Mutable.upgrade`.
pub fn upgrade(list: &mut Levels, id: &str, level: u32) {
    if level == 0 {
        return;
    }
    match list.iter_mut().find(|(e, _)| &**e == id) {
        Some((_, l)) => *l = (*l).max(level),
        None => list.push((Arc::from(id), level)),
    }
}
/// `ItemEnchantments.Mutable.set` (level 0 removes).
pub fn set_level(list: &mut Levels, id: &str, level: u32) {
    if level == 0 {
        list.retain(|(e, _)| &**e != id);
    } else {
        match list.iter_mut().find(|(e, _)| &**e == id) {
            Some((_, l)) => *l = level,
            None => list.push((Arc::from(id), level)),
        }
    }
}

fn levels_tag(levels: &Levels) -> Tag {
    Tag::compound(levels.iter().map(|(id, l)| (&**id, Tag::Int(*l as i32))))
}
fn int(t: &Tag) -> Option<i64> {
    match t {
        Tag::Byte(v) => Some(i64::from(*v)),
        Tag::Short(v) => Some(i64::from(*v)),
        Tag::Int(v) => Some(i64::from(*v)),
        Tag::Long(v) => Some(*v),
        _ => None,
    }
}
fn string(t: &Tag) -> Option<String> {
    match t {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}
/// The persistent `ItemEnchantments` codec uses integer levels in 1..=255.
/// `TagValueInput.read` keeps the partial map when an entry fails decoding.
fn read_levels(t: Option<&Tag>) -> Levels {
    let Some(Tag::Compound(map)) = t else {
        return Vec::new();
    };
    // Pre-1.21.5 worlds wrap the map in {levels: {...}}.
    let map = match map.get(&JavaString::from("levels")) {
        Some(Tag::Compound(inner)) => inner,
        _ => map,
    };
    // The keys are enchantment Identifiers: `knockback` is `minecraft:knockback`.
    map.iter()
        .filter_map(|(k, v)| {
            let level = horizon_world::datafix::dynamic::as_number(v)?.int_value();
            if !(1..=255).contains(&level) {
                return None;
            }
            let id = horizon_world::datafix::dynamic::namespaced(&k.to_string_lossy());
            Some((Arc::from(id), level as u32))
        })
        .collect()
}
/// A text component as stored by vanilla: a plain string or `{"text": ...}`.
/// A `Filterable<String/Component>`: the value itself or `{raw: value}`.
/// `ComponentSerialization.CODEC`'s short form: a plain text component with
/// no style and no siblings is written as its string.
fn plain_component(t: &Tag) -> Tag {
    if let Tag::Compound(c) = t
        && let Some(text @ Tag::String(_)) = c.get(&"text".into())
        && c.iter().all(|(k, v)| {
            k.to_string_lossy() == "text"
                || (k.to_string_lossy() == "type"
                    && matches!(v, Tag::String(s) if s.to_string_lossy() == "text"))
        })
    {
        return text.clone();
    }
    t.clone()
}
fn filterable_text(t: &Tag) -> Option<String> {
    match t.get("raw") {
        Some(raw) => read_text(raw),
        None => read_text(t),
    }
}
fn read_text(t: &Tag) -> Option<String> {
    match t {
        Tag::String(s) => Some(s.to_string_lossy()),
        // A component's root `text` may be empty with the visible words in
        // `extra` (every legacy display name ViaVersion produces looks like
        // this), so flatten the whole component instead of reading one key.
        // ComponentSerialization.CODEC also takes a list (its first element
        // styling the rest), as servers behind ViaVersion send book pages.
        Tag::Compound(_) | Tag::List(_) => {
            Some(horizon_client_core::component::name_text(t).plain())
        }
        _ => None,
    }
}

/// `Component.tryCollapseToString`: `ComponentSerialization.CODEC` writes
/// plain text with no style and no siblings as a bare string.
fn collapsed_text(tag: Tag) -> Tag {
    if let Tag::Compound(map) = &tag
        && let Some(Tag::String(text)) = tag.get("text")
        && map
            .iter()
            .all(|(key, value)| match key.to_string_lossy().as_str() {
                "text" => true,
                "type" => matches!(value, Tag::String(s) if s.to_string_lossy() == "text"),
                "extra" => matches!(value, Tag::List(l) if l.is_empty()),
                _ => false,
            })
    {
        return Tag::String(text.clone());
    }
    tag
}

/// A `FireworkExplosion` as vanilla's codec writes it (defaults omitted).
fn explosion_tag(e: &crate::firework::FireworkExplosion) -> Tag {
    let colors = |c: &[u32]| Tag::List(c.iter().map(|c| Tag::Int(*c as i32)).collect());
    let mut fields = vec![("shape", Tag::String(e.shape.name().into()))];
    if !e.colors.is_empty() {
        fields.push(("colors", colors(&e.colors)));
    }
    if !e.fade.is_empty() {
        fields.push(("fade_colors", colors(&e.fade)));
    }
    if e.trail {
        fields.push(("has_trail", Tag::Byte(1)));
    }
    if e.twinkle {
        fields.push(("has_twinkle", Tag::Byte(1)));
    }
    Tag::compound(fields)
}
fn explosion_from(e: &Tag) -> crate::firework::FireworkExplosion {
    let ints = |t: Option<&Tag>| match t {
        Some(Tag::IntArray(v)) => v.iter().map(|c| *c as u32).collect(),
        Some(Tag::List(v)) => v.iter().filter_map(int).map(|c| c as u32).collect(),
        _ => Vec::new(),
    };
    crate::firework::FireworkExplosion {
        shape: crate::firework::FireworkShape::from_name(
            e.get("shape")
                .and_then(string)
                .as_deref()
                .map_or("small_ball", |s| s.strip_prefix("minecraft:").unwrap_or(s)),
        ),
        colors: ints(e.get("colors")),
        fade: ints(e.get("fade_colors")),
        trail: e.get("has_trail").and_then(int).unwrap_or(0) != 0,
        twinkle: e.get("has_twinkle").and_then(int).unwrap_or(0) != 0,
    }
}
/// An `ItemStackTemplate`: `{id, count, components?}`.
fn template_tag(stack: &ItemStack) -> Tag {
    let mut entries = vec![
        ("id", Tag::String((&*stack.item).into())),
        ("count", Tag::Int(stack.count as i32)),
    ];
    if let Some(components) = encode_components(stack) {
        entries.push(("components", components));
    }
    Tag::compound(entries)
}
/// The pot prototype's decorations: a brick on every side.
pub fn all_bricks(sides: &[Option<ItemStack>; 4]) -> bool {
    sides.iter().all(|s| {
        s.as_ref()
            .is_some_and(|s| &*s.item == "minecraft:brick" && s.count == 1 && s.extra.is_none())
    })
}
fn template_from(tag: &Tag) -> Option<ItemStack> {
    match tag {
        Tag::String(id) => Some(ItemStack::new(&id.to_string_lossy(), 1)),
        _ => {
            let id = tag.get("id").and_then(string)?;
            let (damage, extra) = decode_components(tag.get("components"));
            Some(ItemStack {
                item: Arc::from(id.as_str()),
                count: tag.get("count").and_then(int).unwrap_or(1).max(1) as u32,
                damage,
                extra,
            })
        }
    }
}
/// The stack a `show_item` hover event holds (`HoverEvent.ShowItem`): its
/// `{id, count?, components?}` object.
pub fn stack_from_hover(event: &serde_json::Value) -> Option<ItemStack> {
    template_from(&horizon_client_core::scoreboard::json_to_tag(event))
}
/// Sorted-key, type-annotated text of a tag (the differential harnesses
/// print the same form from the vanilla side).
pub fn canon_tag(tag: &Tag) -> String {
    fn list(out: &mut String, prefix: &str, items: impl Iterator<Item = String>) {
        out.push_str(prefix);
        out.push_str(&items.collect::<Vec<_>>().join(","));
        out.push(']');
    }
    fn go(tag: &Tag, out: &mut String) {
        use std::fmt::Write as _;
        match tag {
            Tag::End => {}
            Tag::Byte(v) => write!(out, "{v}b").unwrap(),
            Tag::Short(v) => write!(out, "{v}s").unwrap(),
            Tag::Int(v) => write!(out, "{v}").unwrap(),
            Tag::Long(v) => write!(out, "{v}L").unwrap(),
            Tag::Float(v) => write!(out, "{}f", f32::from_bits(*v)).unwrap(),
            Tag::Double(v) => write!(out, "{}d", f64::from_bits(*v)).unwrap(),
            Tag::String(s) => write!(
                out,
                "\"{}\"",
                s.to_string_lossy()
                    .replace('\\', "\\\\")
                    .replace('"', "\\\"")
            )
            .unwrap(),
            Tag::ByteArray(v) => list(out, "[B;", v.iter().map(|b| (*b as i8).to_string())),
            Tag::IntArray(v) => list(out, "[I;", v.iter().map(i32::to_string)),
            Tag::LongArray(v) => list(out, "[L;", v.iter().map(i64::to_string)),
            Tag::List(items) => {
                out.push('[');
                for (i, t) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    go(t, out);
                }
                out.push(']');
            }
            Tag::Compound(map) => {
                let mut keys: Vec<(String, &Tag)> =
                    map.iter().map(|(k, v)| (k.to_string_lossy(), v)).collect();
                keys.sort_by(|a, b| a.0.cmp(&b.0));
                out.push('{');
                for (i, (k, v)) in keys.into_iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&k);
                    out.push(':');
                    go(v, out);
                }
                out.push('}');
            }
        }
    }
    let mut out = String::new();
    go(tag, &mut out);
    out
}
/// `canon_tag` of a stack as `ItemStack.CODEC` writes it; "-" for none.
pub fn canon_stack(stack: Option<&ItemStack>) -> String {
    stack.map_or_else(
        || "-".to_owned(),
        |s| canon_tag(&crate::item_nbt::item_to_nbt(s)),
    )
}
/// The stack of an SNBT `ItemStack.CODEC` compound; None for "-".
pub fn parse_stack(snbt: &str) -> Result<Option<ItemStack>, String> {
    if snbt == "-" {
        return Ok(None);
    }
    let (tag, _) = horizon_world::nbt::parse_snbt(snbt)?;
    Ok(crate::item_nbt::item_from_nbt(&tag))
}
/// The `components` compound for a stack, or None when every component is default.
pub fn encode_components(stack: &ItemStack) -> Option<Tag> {
    components_tag(stack.damage, stack.data())
}
/// `encode_components` from the damage value and extra components.
pub fn components_tag(damage: u32, data: Option<&StackData>) -> Option<Tag> {
    let mut entries: Vec<(&str, Tag)> = Vec::new();
    if damage > 0 {
        entries.push(("minecraft:damage", Tag::Int(damage as i32)));
    }
    if let Some(d) = data {
        if !d.enchantments.is_empty() {
            entries.push(("minecraft:enchantments", levels_tag(&d.enchantments)));
        }
        if !d.stored_enchantments.is_empty() {
            entries.push((
                "minecraft:stored_enchantments",
                levels_tag(&d.stored_enchantments),
            ));
        }
        if d.repair_cost > 0 {
            entries.push(("minecraft:repair_cost", Tag::Int(d.repair_cost as i32)));
        }
        if let Some(name) = &d.custom_name {
            entries.push(("minecraft:custom_name", name.clone()));
        }
        if d.potion.is_some() || !d.potion_extra.is_empty() {
            let potion = d
                .potion
                .as_ref()
                .map(|p| ("potion", Tag::String((&**p).into())));
            let extra = d.potion_extra.iter().map(|(k, v)| (k.as_str(), v.clone()));
            entries.push((
                "minecraft:potion_contents",
                Tag::compound(potion.into_iter().chain(extra)),
            ));
        }
        if let Some((material, pattern)) = &d.trim {
            entries.push((
                "minecraft:trim",
                Tag::compound([
                    ("material", Tag::String((&**material).into())),
                    ("pattern", Tag::String((&**pattern).into())),
                ]),
            ));
        }
        if let Some(id) = d.map_id {
            entries.push(("minecraft:map_id", Tag::Int(id)));
        }
        if !d.banner_patterns.is_empty() {
            entries.push((
                "minecraft:banner_patterns",
                crate::banner_layer::layers_to_nbt(&d.banner_patterns),
            ));
        }
        if let Some(color) = &d.base_color {
            entries.push(("minecraft:base_color", Tag::String((&**color).into())));
        }
        // Filterable values are saved as {raw: ..}.
        let raw = |t: Tag| Tag::compound([("raw", t)]);
        if !d.writable_pages.is_empty() {
            let pages = d
                .writable_pages
                .iter()
                .map(|p| raw(Tag::String(p.as_str().into())))
                .collect();
            entries.push((
                "minecraft:writable_book_content",
                Tag::compound([("pages", Tag::List(pages))]),
            ));
        }
        if let Some(w) = &d.written {
            let pages = if w.page_tags.len() == w.pages.len() {
                w.page_tags.iter().cloned().map(raw).collect()
            } else {
                w.pages
                    .iter()
                    .map(|p| raw(Tag::String(p.as_str().into())))
                    .collect()
            };
            entries.push((
                "minecraft:written_book_content",
                Tag::compound({
                    let mut fields = vec![
                        ("title", raw(Tag::String(w.title.as_str().into()))),
                        ("author", Tag::String(w.author.as_str().into())),
                    ];
                    // `optionalFieldOf("pages", List.of())`: no pages, no field.
                    if !w.pages.is_empty() {
                        fields.push(("pages", Tag::List(pages)));
                    }
                    if w.generation != 0 {
                        fields.push(("generation", Tag::Int(i32::from(w.generation))));
                    }
                    if w.resolved {
                        fields.push(("resolved", Tag::Byte(1)));
                    }
                    fields
                }),
            ));
        }
        if let Some((flight, explosions)) = &d.fireworks {
            let mut fields = Vec::new();
            if *flight != 0 {
                fields.push(("flight_duration", Tag::Byte(*flight as i8)));
            }
            if !explosions.is_empty() {
                fields.push((
                    "explosions",
                    Tag::List(explosions.iter().map(explosion_tag).collect()),
                ));
            }
            entries.push(("minecraft:fireworks", Tag::compound(fields)));
        }
        if let Some(e) = &d.firework_explosion {
            entries.push(("minecraft:firework_explosion", explosion_tag(e)));
        }
        if let Some(color) = d.dyed_color {
            entries.push(("minecraft:dyed_color", Tag::Int(color)));
        }
        // A value equal to the item's default (a brick on every side) is not in the patch.
        if let Some(sides) = d.pot_decorations.as_ref().filter(|s| {
            !s.iter()
                .all(|s| s.as_ref().is_none_or(|s| &*s.item == "minecraft:brick"))
        }) {
            // 1.21.5's `PotDecorations.CODEC`: four item ids (back, left, right, front),
            // a brick for a side without a sherd.
            let ids = sides.iter().map(|side| {
                Tag::String(side.as_ref().map_or("minecraft:brick", |s| &*s.item).into())
            });
            entries.push(("minecraft:pot_decorations", Tag::List(ids.collect())));
        }
        if !d.bundle_contents.is_empty() {
            entries.push((
                "minecraft:bundle_contents",
                Tag::List(d.bundle_contents.iter().map(template_tag).collect()),
            ));
        }
        if !d.stew_effects.is_empty() {
            entries.push((
                "minecraft:suspicious_stew_effects",
                Tag::List(
                    d.stew_effects
                        .iter()
                        .map(|(id, duration)| {
                            // The codec leaves out the default duration (160).
                            let mut e = vec![("id", Tag::String((&**id).into()))];
                            if *duration != 160 {
                                e.push(("duration", Tag::Int(*duration)));
                            }
                            Tag::compound(e)
                        })
                        .collect(),
                ),
            ));
        }
        // minecraft:map_post_processing is transient: ItemStack.CODEC never
        // saves it (only the network carries it).
        if !d.charged.is_empty() {
            entries.push((
                "minecraft:charged_projectiles",
                Tag::List(d.charged.iter().map(template_tag).collect()),
            ));
        }
        if d.ominous_banner {
            let layer = |pattern: &str, color: &str| {
                Tag::compound([
                    (
                        "pattern",
                        Tag::String(format!("minecraft:{pattern}").as_str().into()),
                    ),
                    ("color", Tag::String(color.into())),
                ])
            };
            entries.push((
                "minecraft:banner_patterns",
                Tag::List(OMINOUS_LAYERS.iter().map(|(p, c)| layer(p, c)).collect()),
            ));
            if d.other("minecraft:tooltip_display").is_none() {
                entries.push(("minecraft:tooltip_display", ominous_tooltip_display()));
            }
            entries.push((
                "minecraft:item_name",
                Tag::compound([(
                    "translate",
                    Tag::String("block.minecraft.ominous_banner".into()),
                )]),
            ));
            entries.push(("minecraft:rarity", Tag::String("uncommon".into())));
        }
        if let Some(a) = d.ominous_amplifier {
            entries.push(("minecraft:ominous_bottle_amplifier", Tag::Int(i32::from(a))));
        }
        if !d.container.is_empty() {
            let slots = d
                .container
                .iter()
                .map(|(slot, stack)| {
                    Tag::compound([
                        ("slot", Tag::Int(i32::from(*slot))),
                        ("item", template_tag(stack)),
                    ])
                })
                .collect();
            entries.push(("minecraft:container", Tag::List(slots)));
        }
    }
    let mut out: horizon_world::nbt::Compound = entries
        .into_iter()
        .map(|(k, v)| (JavaString::from(k), v))
        .collect();
    if let Some(d) = data {
        for (k, v) in &d.other {
            out.entry(JavaString::from(k.as_str()))
                .or_insert_with(|| v.clone());
        }
    }
    (!out.is_empty()).then_some(Tag::Compound(out))
}
/// Damage and extra components from a stack's `components` compound.
pub fn decode_components(components: Option<&Tag>) -> (u32, Option<Box<StackData>>) {
    let Some(c) = components else {
        return (0, None);
    };
    let damage = c.get("minecraft:damage").and_then(int).unwrap_or(0).max(0) as u32;
    let potion = match c.get("minecraft:potion_contents") {
        Some(Tag::String(s)) => Some(Arc::from(s.to_string_lossy().as_str())),
        Some(t) => t
            .get("potion")
            .and_then(string)
            .map(|s| Arc::from(s.as_str())),
        None => None,
    };
    let potion_extra = match c.get("minecraft:potion_contents") {
        Some(Tag::Compound(map)) => map
            .iter()
            .filter(|(k, _)| k.to_string_lossy() != "potion")
            .map(|(k, v)| (k.to_string_lossy(), v.clone()))
            .collect(),
        _ => Vec::new(),
    };
    let data = StackData {
        enchantments: read_levels(c.get("minecraft:enchantments")),
        stored_enchantments: read_levels(c.get("minecraft:stored_enchantments")),
        repair_cost: c
            .get("minecraft:repair_cost")
            .and_then(int)
            .unwrap_or(0)
            .max(0) as u32,
        custom_name: c
            .get("minecraft:custom_name")
            .filter(|tag| read_text(tag).is_some())
            .cloned()
            .map(collapsed_text),
        potion,
        potion_extra,
        map_id: c.get("minecraft:map_id").and_then(int).map(|v| v as i32),
        banner_patterns: crate::banner_layer::layers_from_nbt(c.get("minecraft:banner_patterns")),
        base_color: c
            .get("minecraft:base_color")
            .and_then(string)
            .map(|s| Arc::from(s.as_str())),
        writable_pages: match c
            .get("minecraft:writable_book_content")
            .and_then(|b| b.get("pages"))
        {
            Some(Tag::List(pages)) => pages.iter().filter_map(filterable_text).collect(),
            _ => Vec::new(),
        },
        written: c
            .get("minecraft:written_book_content")
            .map(|b| WrittenBook {
                title: b.get("title").and_then(filterable_text).unwrap_or_default(),
                author: b.get("author").and_then(string).unwrap_or_default(),
                generation: b.get("generation").and_then(int).unwrap_or(0).clamp(0, 3) as u8,
                pages: match b.get("pages") {
                    Some(Tag::List(pages)) => pages.iter().filter_map(filterable_text).collect(),
                    _ => Vec::new(),
                },
                page_tags: match b.get("pages") {
                    Some(Tag::List(pages)) => pages
                        .iter()
                        .map(|p| plain_component(p.get("raw").unwrap_or(p)))
                        .collect(),
                    _ => Vec::new(),
                },
                resolved: matches!(b.get("resolved"), Some(Tag::Byte(v)) if *v != 0)
                    || matches!(b.get("resolved"), Some(Tag::Int(v)) if *v != 0),
            }),
        fireworks: c
            .get("minecraft:fireworks")
            .map(|f| {
                let flight = f
                    .get("flight_duration")
                    .and_then(int)
                    .unwrap_or(0)
                    .clamp(0, 255) as u8;
                let explosions = match f.get("explosions") {
                    Some(Tag::List(list)) => list.iter().map(explosion_from).collect(),
                    _ => Vec::new(),
                };
                (flight, explosions)
            })
            .filter(|(flight, explosions)| !(*flight == 1 && explosions.is_empty())),
        firework_explosion: c.get("minecraft:firework_explosion").map(explosion_from),
        dyed_color: c
            .get("minecraft:dyed_color")
            .and_then(int)
            .map(|v| v as i32),
        pot_decorations: c
            .get("minecraft:pot_decorations")
            .map(|p| {
                // A list of item ids (1.21.5); the compound 26.x saves is read too.
                let side = |i: usize, name: &str| match p {
                    Tag::List(list) => list.get(i).and_then(template_from),
                    _ => p.get(name).and_then(template_from),
                };
                Box::new([
                    side(0, "back"),
                    side(1, "left"),
                    side(2, "right"),
                    side(3, "front"),
                ])
            })
            .filter(|sides| !all_bricks(sides)),
        bundle_contents: match c.get("minecraft:bundle_contents") {
            Some(Tag::List(list)) => list.iter().filter_map(template_from).collect(),
            _ => Vec::new(),
        },
        stew_effects: match c.get("minecraft:suspicious_stew_effects") {
            Some(Tag::List(list)) => list
                .iter()
                .filter_map(|e| {
                    Some((
                        Arc::from(e.get("id").and_then(string)?.as_str()),
                        e.get("duration").and_then(int).unwrap_or(160) as i32,
                    ))
                })
                .collect(),
            _ => Vec::new(),
        },
        map_post_processing: match c.get("minecraft:map_post_processing") {
            Some(Tag::String(s)) => Some(u8::from(s.to_string_lossy() != "lock")),
            Some(t) => int(t).map(|v| v.clamp(0, 1) as u8),
            None => None,
        },
        charged: match c.get("minecraft:charged_projectiles") {
            Some(Tag::List(list)) => list
                .iter()
                .filter_map(crate::item_nbt::item_from_nbt)
                .collect(),
            _ => Vec::new(),
        },
        container: match c.get("minecraft:container") {
            Some(Tag::List(list)) => list
                .iter()
                .filter_map(|e| {
                    Some((
                        e.get("slot").and_then(int)?.clamp(0, 255) as u8,
                        template_from(e.get("item")?)?,
                    ))
                })
                .collect(),
            _ => Vec::new(),
        },
        ominous_banner: c
            .get("minecraft:item_name")
            .and_then(|n| n.get("translate"))
            .and_then(string)
            .as_deref()
            == Some("block.minecraft.ominous_banner")
            && matches!(
                c.get("minecraft:banner_patterns"),
                Some(Tag::List(layers)) if layers.len() == OMINOUS_LAYERS.len()),
        ominous_amplifier: c
            .get("minecraft:ominous_bottle_amplifier")
            .and_then(int)
            .map(|v| v.clamp(0, 4) as u8),
        trim: c.get("minecraft:trim").and_then(|t| {
            Some((
                Arc::from(t.get("material").and_then(string)?.as_str()),
                Arc::from(t.get("pattern").and_then(string)?.as_str()),
            ))
        }),
        bundle_selected: BundleSelected::default(),
        other: Vec::new(),
        wire: Wire::default(),
    };
    let mut data = data;
    if let Tag::Compound(map) = c {
        for (k, v) in map {
            let key = k.to_string_lossy();
            let ominous_part = data.ominous_banner
                && (matches!(key.as_str(), "minecraft:item_name" | "minecraft:rarity")
                    || (key == "minecraft:tooltip_display" && v == &ominous_tooltip_display()));
            if !MODELLED.contains(&key.as_str()) && !ominous_part {
                data.other.push((key, v.clone()));
            }
        }
        data.other.sort_by(|a, b| a.0.cmp(&b.0));
    }
    (damage, (!data.is_empty()).then(|| Box::new(data)))
}

/// The `[id=value,...]` component list of an item argument (`ItemParser`)
/// as a `components` compound; `!id` removals are skipped.
pub fn command_components(text: &str) -> Result<Tag, String> {
    let inner = text
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .ok_or("expected '['")?;
    let mut entries = horizon_world::nbt::Compound::new();
    let mut rest = inner.trim_start();
    while !rest.is_empty() {
        let end = rest.find(['=', ',']).unwrap_or(rest.len());
        let key = rest[..end].trim();
        rest = &rest[end..];
        if let Some(value) = rest.strip_prefix('=') {
            let (tag, used) = horizon_world::nbt::parse_snbt(value)?;
            let id = horizon_world::datafix::dynamic::namespaced(key);
            entries.insert(JavaString::from(id.as_str()), tag);
            rest = &value[used..];
        }
        rest = rest.trim_start();
        rest = rest.strip_prefix(',').unwrap_or(rest).trim_start();
    }
    Ok(Tag::Compound(entries))
}
#[cfg(test)]
mod tests {
    use super::*;

    /// `ItemEnchantments.equals` compares the enchantments as a map: the
    /// insertion order does not make two stacks different components.
    #[test]
    fn enchantment_components_ignore_insertion_order() {
        let mut a = ItemStack::new("minecraft:diamond_axe", 1);
        a.enchant("minecraft:efficiency", 2);
        a.enchant("minecraft:unbreaking", 2);
        let mut b = ItemStack::new("minecraft:diamond_axe", 1);
        b.enchant("minecraft:unbreaking", 2);
        b.enchant("minecraft:efficiency", 2);
        assert!(a.same_item_same_components(&b));
        let mut different = ItemStack::new("minecraft:diamond_axe", 1);
        different.enchant("minecraft:unbreaking", 2);
        different.enchant("minecraft:efficiency", 3);
        assert!(!a.same_item_same_components(&different));
    }

    #[test]
    fn components_round_trip() {
        let mut stack = ItemStack::new("minecraft:diamond_sword", 1);
        stack.damage = 12;
        stack.enchant("minecraft:sharpness", 3);
        stack.enchant("minecraft:unbreaking", 2);
        stack.data_mut().repair_cost = 3;
        stack.data_mut().custom_name = Some(Tag::String("Blade".into()));
        let tag = encode_components(&stack).expect("components");
        let (damage, extra) = decode_components(Some(&tag));
        assert_eq!(damage, 12);
        let back = ItemStack {
            damage,
            extra,
            ..ItemStack::new("minecraft:diamond_sword", 1)
        };
        assert_eq!(back.enchantment_level("minecraft:sharpness"), 3);
        assert_eq!(back.enchantment_level("minecraft:unbreaking"), 2);
        assert_eq!(back.repair_cost(), 3);
        assert_eq!(back.custom_name().as_deref(), Some("Blade"));
    }

    #[test]
    fn enchantment_ids_without_a_namespace_are_minecraft_ones() {
        let levels = Tag::compound([
            ("knockback", Tag::Int(2)),
            ("minecraft:sharpness", Tag::Int(1)),
        ]);
        let components = Tag::compound([("minecraft:enchantments", levels)]);
        let (_, extra) = decode_components(Some(&components));
        let stack = ItemStack {
            extra,
            ..ItemStack::new("minecraft:wooden_sword", 1)
        };
        assert_eq!(stack.enchantment_level("minecraft:knockback"), 2);
        assert_eq!(stack.enchantment_level("minecraft:sharpness"), 1);
    }

    #[test]
    fn invalid_enchantment_levels_leave_the_other_entries_intact() {
        for component in ["minecraft:enchantments", "minecraft:stored_enchantments"] {
            for level in [-1, 0, 256, i32::MAX] {
                let components = Tag::compound([
                    ("minecraft:damage", Tag::Int(12)),
                    (
                        component,
                        Tag::compound([("looting", Tag::Int(level)), ("sharpness", Tag::Int(3))]),
                    ),
                ]);
                let (damage, extra) = decode_components(Some(&components));
                let data = extra.unwrap();
                let levels = if component == "minecraft:enchantments" {
                    data.enchantments
                } else {
                    data.stored_enchantments
                };
                assert_eq!(damage, 12);
                assert_eq!(levels, vec![(Arc::from("minecraft:sharpness"), 3)]);
            }
        }
    }

    #[test]
    fn custom_name_reads_the_extra_spans() {
        let name = Tag::compound([
            (
                "extra",
                Tag::List(vec![
                    Tag::compound([("text", Tag::String("Games ".into()))]),
                    Tag::compound([("text", Tag::String("Right click".into()))]),
                ]),
            ),
            ("text", Tag::String("".into())),
        ]);
        let components = Tag::compound([("minecraft:custom_name", name)]);
        let (_, extra) = decode_components(Some(&components));
        assert_eq!(
            extra.and_then(|d| d.custom_name_plain()).as_deref(),
            Some("Games Right click")
        );
    }

    #[test]
    fn plain_custom_name_is_saved_as_a_string() {
        // Component.tryCollapseToString: `{text:"Cool"}` is written "Cool";
        // a style or a sibling keeps the compound.
        let decode = |name: Tag| {
            let components = Tag::compound([("minecraft:custom_name", name)]);
            decode_components(Some(&components)).1.unwrap().custom_name
        };
        let plain = Tag::compound([("text", Tag::String("Cool".into()))]);
        assert_eq!(decode(plain), Some(Tag::String("Cool".into())));
        let styled = Tag::compound([
            ("text", Tag::String("Cool".into())),
            ("color", Tag::String("red".into())),
        ]);
        assert_eq!(decode(styled.clone()), Some(styled));
        let mut data = StackData::default();
        data.set_other(
            "minecraft:custom_name",
            Some(Tag::compound([("text", Tag::String("Loot".into()))])),
        );
        assert_eq!(data.custom_name, Some(Tag::String("Loot".into())));
    }

    #[test]
    fn rich_custom_name_is_the_single_saved_value_after_rename() {
        let name = Tag::compound([
            ("text", Tag::String("".into())),
            (
                "extra",
                Tag::List(vec![
                    Tag::compound([
                        ("text", Tag::String("A".into())),
                        ("color", Tag::String("#ff0000".into())),
                    ]),
                    Tag::compound([
                        ("text", Tag::String("B".into())),
                        ("color", Tag::String("#0000ff".into())),
                    ]),
                ]),
            ),
        ]);
        let components = Tag::compound([("minecraft:custom_name", name.clone())]);
        let (_, extra) = decode_components(Some(&components));
        let mut stack = ItemStack {
            extra,
            ..ItemStack::new("minecraft:stick", 1)
        };
        assert_eq!(stack.custom_name().as_deref(), Some("AB"));
        assert_eq!(encode_components(&stack), Some(components));
        stack
            .data_mut()
            .set_other("minecraft:custom_name", Some(Tag::String("Changed".into())));
        assert_eq!(stack.custom_name().as_deref(), Some("Changed"));
        assert_eq!(
            encode_components(&stack)
                .unwrap()
                .get("minecraft:custom_name"),
            Some(&Tag::String("Changed".into()))
        );
    }

    #[test]
    fn loot_name_preserves_plain_and_styled_components() {
        let mut stack = ItemStack::new("minecraft:stone", 1);
        stack
            .data_mut()
            .set_loot_name("minecraft:custom_name", &serde_json::json!("Rock"));
        assert_eq!(
            encode_components(&stack)
                .unwrap()
                .get("minecraft:custom_name"),
            Some(&Tag::String("Rock".into()))
        );
        let styled = serde_json::json!({"text": "Rock", "color": "red"});
        stack
            .data_mut()
            .set_loot_name("minecraft:custom_name", &styled);
        assert_eq!(
            encode_components(&stack)
                .unwrap()
                .get("minecraft:custom_name"),
            Some(&horizon_client_core::scoreboard::json_to_tag(&styled))
        );
    }

    #[test]
    fn loot_component_keeps_a_styled_custom_name() {
        let name = serde_json::json!({"text":"Prize","color":"#ff8800"});
        let mut stack = ItemStack::new("minecraft:stick", 1);
        stack
            .data_mut()
            .set_loot_component("minecraft:custom_name", &name);
        assert_eq!(stack.custom_name().as_deref(), Some("Prize"));
        let expected = horizon_client_core::scoreboard::json_to_tag(&name);
        assert_eq!(
            encode_components(&stack)
                .unwrap()
                .get("minecraft:custom_name"),
            Some(&expected)
        );
        stack
            .data_mut()
            .set_loot_component("minecraft:custom_name", &serde_json::Value::Null);
        assert!(stack.custom_name().is_none());
    }

    #[test]
    fn written_book_pages_may_be_component_lists() {
        // A page as Hypixel sends it through ViaVersion: a list, not a compound.
        let page = Tag::List(vec![
            Tag::compound([("text", Tag::String("".into()))]),
            Tag::compound([("text", Tag::String("Please read ".into()))]),
            Tag::compound([("text", Tag::String("the rules".into()))]),
        ]);
        let book = Tag::compound([
            (
                "title",
                Tag::compound([("raw", Tag::String("Rules".into()))]),
            ),
            ("author", Tag::String("Server".into())),
            (
                "pages",
                Tag::List(vec![
                    page,
                    Tag::compound([("raw", Tag::String("Two".into()))]),
                ]),
            ),
        ]);
        let components = Tag::compound([("minecraft:written_book_content", book)]);
        let (_, extra) = decode_components(Some(&components));
        let pages = extra.and_then(|d| d.written.clone()).map(|w| w.pages);
        assert_eq!(
            pages,
            Some(vec!["Please read the rules".to_owned(), "Two".to_owned()])
        );
    }

    #[test]
    fn banner_layers_and_shield_base_round_trip() {
        let mut stack = ItemStack::new("minecraft:shield", 1);
        stack.data_mut().base_color = Some(Arc::from("red"));
        stack.data_mut().banner_patterns = vec![
            crate::banner_layer::BannerLayer::new("minecraft:flower", "black"),
            crate::banner_layer::BannerLayer::new("minecraft:border", "white"),
        ];
        let tag = encode_components(&stack).expect("components");
        let (_, extra) = decode_components(Some(&tag));
        let extra = extra.expect("data");
        assert_eq!(extra.base_color.as_deref(), Some("red"));
        assert_eq!(extra.banner_patterns, stack.data().unwrap().banner_patterns);
    }

    #[test]
    fn ominous_items_round_trip() {
        let mut banner = ItemStack::new("minecraft:white_banner", 1);
        banner.data_mut().ominous_banner = true;
        let tag = encode_components(&banner).unwrap();
        assert!(tag.get("minecraft:banner_patterns").is_some());
        let (_, back) = decode_components(Some(&tag));
        let back = back.unwrap();
        assert!(back.ominous_banner);
        assert!(back.other("minecraft:tooltip_display").is_none());

        banner.data_mut().set_other(
            "minecraft:tooltip_display",
            Some(Tag::Compound(Default::default())),
        );
        let (_, custom_display) = decode_components(encode_components(&banner).as_ref());
        assert_eq!(
            custom_display.unwrap().other("minecraft:tooltip_display"),
            Some(&Tag::Compound(Default::default()))
        );
        let mut bottle = ItemStack::new("minecraft:ominous_bottle", 1);
        bottle.data_mut().ominous_amplifier = Some(3);
        let (_, back) = decode_components(encode_components(&bottle).as_ref());
        assert_eq!(back.unwrap().ominous_amplifier, Some(3));
    }
    #[test]
    fn plain_stacks_have_no_components() {
        let stack = ItemStack::new("minecraft:stone", 64);
        assert!(encode_components(&stack).is_none());
        let mut named = stack.clone();
        named.data_mut();
        named.tidy();
        assert_eq!(named, stack);
    }

    #[test]
    fn books_store_enchantments() {
        let mut book = ItemStack::new("minecraft:enchanted_book", 1);
        book.enchant("minecraft:mending", 1);
        assert!(book.enchantments().is_empty());
        assert_eq!(book.stored_enchantments().len(), 1);
        upgrade(
            &mut book.data_mut().stored_enchantments,
            "minecraft:mending",
            1,
        );
        assert_eq!(book.crafting_enchantments()[0].1, 1);
        let book = ItemStack::new("minecraft:book", 1).transmute("minecraft:enchanted_book", 1);
        assert!(book.extra.is_none());
    }
    #[test]
    fn command_components_decode_fireworks() {
        let tag = command_components(
            "[fireworks={flight_duration:2,explosions:[{shape:large_ball,colors:[I;16711680],has_twinkle:true}]},damage=3]",
        )
        .unwrap();
        let (damage, data) = decode_components(Some(&tag));
        assert_eq!(damage, 3);
        let (flight, explosions) = data.unwrap().fireworks.unwrap();
        assert_eq!(flight, 2);
        assert_eq!(
            explosions[0].shape,
            crate::firework::FireworkShape::LargeBall
        );
        assert_eq!(explosions[0].colors, vec![0xFF0000]);
        assert!(explosions[0].twinkle && !explosions[0].trail);
    }

    #[test]
    fn component_keys_with_a_leading_colon_use_the_default_namespace() {
        let tag = command_components("[:max_stack_size=1]").unwrap();
        assert_eq!(tag.get("minecraft:max_stack_size"), Some(&Tag::Int(1)));
        let (_, data) = decode_components(Some(&tag));
        assert_eq!(
            data.unwrap().other("minecraft:max_stack_size"),
            Some(&Tag::Int(1))
        );
    }

    #[test]
    fn debug_stick_state_round_trips() {
        let mut stack = ItemStack::new("minecraft:debug_stick", 1);
        stack
            .data_mut()
            .set_debug_stick_property("minecraft:oak_stairs", "facing");
        stack
            .data_mut()
            .set_debug_stick_property("minecraft:oak_stairs", "half");
        stack
            .data_mut()
            .set_debug_stick_property("minecraft:stone", "axis");

        let tag = encode_components(&stack).expect("debug stick components");
        let (_, extra) = decode_components(Some(&tag));
        let data = extra.expect("debug stick state");
        assert_eq!(
            data.debug_stick_property("minecraft:oak_stairs").as_deref(),
            Some("half")
        );
        assert_eq!(
            data.debug_stick_property("minecraft:stone").as_deref(),
            Some("axis")
        );
        assert_eq!(data.debug_stick_property("minecraft:dirt"), None);
    }
}

#[cfg(test)]
mod charged_projectile_template_tests {
    use super::*;

    #[test]
    fn charged_templates_write_count_and_keep_components() {
        for count in [1, 2] {
            let mut projectile = ItemStack::new("minecraft:arrow", count);
            let marker = Tag::compound([("audit", Tag::Int(7))]);
            projectile
                .data_mut()
                .other
                .push(("minecraft:custom_data".into(), marker.clone()));
            let mut outer = ItemStack::new("minecraft:crossbow", 1);
            outer.data_mut().charged.push(projectile.clone());
            outer.data_mut().other.push((
                "minecraft:custom_data".into(),
                Tag::compound([("audit", Tag::Int(9))]),
            ));
            let encoded = encode_components(&outer).unwrap();
            let Tag::List(list) = encoded.get("minecraft:charged_projectiles").unwrap() else {
                panic!("projectile list")
            };
            assert_eq!(list.len(), 1);
            assert_eq!(list[0].get("count"), Some(&Tag::Int(count as i32)));
            assert_eq!(
                list[0]
                    .get("components")
                    .unwrap()
                    .get("minecraft:custom_data"),
                Some(&marker)
            );
            assert_eq!(
                encoded.get("minecraft:custom_data"),
                Some(&Tag::compound([("audit", Tag::Int(9))]))
            );
            // Generic ItemStack/inventory encoding retains its required count.
            assert_eq!(
                crate::item_nbt::item_to_nbt(&projectile).get("count"),
                Some(&Tag::Int(count as i32))
            );
            let (_, decoded) = decode_components(Some(&encoded));
            let restored = decoded.unwrap();
            assert_eq!(restored.charged[0].count, count);
            assert_eq!(
                restored.charged[0]
                    .data()
                    .unwrap()
                    .other("minecraft:custom_data"),
                Some(&marker)
            );
        }
    }
}

#[cfg(test)]
mod own_max_stack_size_tests {
    use super::*;

    fn stone(size: Option<i32>) -> ItemStack {
        let mut stack = ItemStack::new("minecraft:stone", 1);
        let data = stack.data_mut();
        match size {
            Some(n) => data.set_other("minecraft:max_stack_size", Some(Tag::Int(n))),
            None => data.set_other(
                "!minecraft:max_stack_size",
                Some(Tag::Compound(Default::default())),
            ),
        };
        stack.tidy();
        stack
    }

    /// `ItemStack.getMaxStackSize` is `getOrDefault(MAX_STACK_SIZE, 1)`: the
    /// component's own value, and 1 once a stack removes it.
    #[test]
    fn a_stack_holds_its_own_max_stack_size() {
        assert_eq!(stone(Some(4)).own_max_stack_size(), Some(4));
        assert_eq!(stone(Some(500)).own_max_stack_size(), Some(99));
        assert_eq!(stone(None).own_max_stack_size(), Some(1));
        assert_eq!(
            ItemStack::new("minecraft:stone", 1).own_max_stack_size(),
            None
        );
    }
}

#[cfg(test)]
mod written_book_content_tests {
    use super::*;

    fn book_with_selector(resolved: bool) -> ItemStack {
        let mut stack = ItemStack::new("minecraft:written_book", 1);
        stack.data_mut().written = Some(WrittenBook {
            title: "Notes".into(),
            author: "Alex".into(),
            generation: 1,
            pages: vec!["@p".into(), "second".into()],
            page_tags: vec![
                Tag::compound([("selector", Tag::String("@p".into()))]),
                Tag::String("second".into()),
            ],
            resolved,
        });
        stack
    }

    /// `WrittenBookContent.resolveForItem`, `resolve`, `resolvePage` and
    /// `markResolved`: selectors are replaced once, and a failed page keeps
    /// its original text.
    #[test]
    fn a_written_book_resolves_its_pages_once_and_marks_itself_resolved() {
        let mut stack = book_with_selector(false);
        let mut calls = 0;
        let resolved = WrittenBook::resolve_for_item(&mut stack, &mut |tag| {
            calls += 1;
            if tag.get("selector").is_some() {
                Ok(Tag::String("Alice".into()))
            } else {
                Err(())
            }
        });
        assert!(resolved);
        assert_eq!(calls, 2);
        let book = stack.data().and_then(|d| d.written.clone()).unwrap();
        assert!(book.resolved);
        assert_eq!(book.pages, ["Alice", "second"]);
        assert_eq!(book.page_tags[0], Tag::String("Alice".into()));
        assert_eq!(book.page_tags[1], Tag::String("second".into()));

        // Already resolved: nothing is resolved again.
        let mut calls = 0;
        assert!(!WrittenBook::resolve_for_item(&mut stack, &mut |_| {
            calls += 1;
            Ok(Tag::String("x".into()))
        }));
        assert_eq!(calls, 0);

        // The resolved flag survives the components NBT round trip.
        let encoded = encode_components(&stack).unwrap();
        assert_eq!(
            encoded
                .get("minecraft:written_book_content")
                .and_then(|b| b.get("resolved")),
            Some(&Tag::Byte(1))
        );
        let (_, data) = decode_components(Some(&encoded));
        assert!(data.and_then(|d| d.written).unwrap().resolved);
    }

    /// A page whose resolved component is over 32767 JSON characters rejects
    /// the whole book, so `resolveForItem` marks it resolved with the raw
    /// pages kept.
    #[test]
    fn an_oversized_resolved_page_marks_the_book_resolved_unchanged() {
        let mut stack = book_with_selector(false);
        let big = Tag::String(horizon_world::nbt::JavaString::from("a".repeat(40_000).as_str()));
        assert!(WrittenBook::is_page_too_large(&big));
        let resolved = WrittenBook::resolve_for_item(&mut stack, &mut |_| Ok(big.clone()));
        assert!(!resolved);
        let book = stack.data().and_then(|d| d.written.clone()).unwrap();
        assert!(book.resolved);
        assert_eq!(book.pages, ["@p", "second"]);
        // Exactly 32767 UTF-16 units of JSON is accepted, one more is not.
        let edge = Tag::String(horizon_world::nbt::JavaString::from("a".repeat(32_765).as_str()));
        assert!(!WrittenBook::is_page_too_large(&edge));
        let over = Tag::String(horizon_world::nbt::JavaString::from("a".repeat(32_766).as_str()));
        assert!(WrittenBook::is_page_too_large(&over));
    }

    /// `WrittenBookContent.withReplacedPages` and `markResolved`; the loot
    /// functions' component JSON parses pages and cover fields.
    #[test]
    fn replaced_pages_and_cover_keep_the_other_fields() {
        let mut book = WrittenBook {
            title: "Old".into(),
            author: "Alex".into(),
            generation: 2,
            pages: vec!["one".into()],
            page_tags: vec![Tag::String("one".into())],
            resolved: true,
        };
        let replaced = book.with_replaced_pages(vec![(
            "new page".into(),
            Tag::String("new page".into()),
        )]);
        assert!(!replaced.resolved);
        assert_eq!(replaced.pages, ["new page"]);
        assert_eq!(replaced.title, "Old");
        assert_eq!(replaced.author, "Alex");
        assert_eq!(replaced.generation, 2);
        assert!(replaced.mark_resolved().resolved);
        assert!(book.mark_resolved().resolved);
        // Keep both these values used.
        assert!(book.resolved);
        book.resolved = false;
        assert!(!book.resolved);

        let json = serde_json::json!({
            "title": {"raw": "My Book"},
            "author": "Steve",
            "generation": 1,
            "pages": [{"raw": "first"}, {"raw": {"text": "second", "click_event": {"action": "change_page", "page": 2}}}],
            "resolved": false
        });
        let parsed = WrittenBook::from_component_json(&json);
        assert_eq!(parsed.title, "My Book");
        assert_eq!(parsed.author, "Steve");
        assert_eq!(parsed.generation, 1);
        assert_eq!(parsed.pages, ["first", "second"]);
        assert!(!parsed.resolved);
        assert!(parsed.page_tags[1].get("click_event").is_some());
        let covered = parsed.with_cover_json(&serde_json::json!({
            "title": {"raw": "New"}, "author": "B", "generation": 3
        }));
        assert_eq!(covered.title, "New");
        assert_eq!(covered.author, "B");
        assert_eq!(covered.generation, 3);
        assert_eq!(covered.pages, parsed.pages);
        assert_eq!(covered.resolved, parsed.resolved);

        let mut stack = ItemStack::new("minecraft:written_book", 1);
        stack
            .data_mut()
            .set_loot_component("minecraft:written_book_content", &json);
        let written = stack.data().and_then(|d| d.written.as_ref()).unwrap();
        assert_eq!(written.title, "My Book");
        assert_eq!(written.pages, ["first", "second"]);
    }
}

#[cfg(test)]
mod loot_component_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn loot_component_json_updates_modelled_components() {
        let mut data = StackData::default();
        data.set_loot_component(
            "minecraft:banner_patterns",
            &json!([{"pattern": "minecraft:bricks", "color": "red"}]),
        );
        assert_eq!(data.banner_patterns.len(), 1);
        assert_eq!(&*data.banner_patterns[0].pattern, "minecraft:bricks");
        assert_eq!(&*data.banner_patterns[0].color, "red");

        data.set_loot_component(
            "minecraft:firework_explosion",
            &json!({
                "shape": "star",
                "colors": [16711680],
                "fade_colors": [255],
                "has_trail": true,
                "has_twinkle": true
            }),
        );
        let explosion = data.firework_explosion.clone().unwrap();
        assert_eq!(explosion.shape, crate::firework::FireworkShape::Star);
        assert_eq!(explosion.colors, [16711680]);
        assert_eq!(explosion.fade, [255]);
        assert!(explosion.trail && explosion.twinkle);

        data.set_loot_component(
            "minecraft:fireworks",
            &json!({
                "flight_duration": 2,
                "explosions": [{"shape": "burst", "colors": [255], "has_twinkle": true}]
            }),
        );
        let (flight, explosions) = data.fireworks.clone().unwrap();
        assert_eq!(flight, 2);
        assert_eq!(explosions.len(), 1);
        assert_eq!(explosions[0].shape, crate::firework::FireworkShape::Burst);
        assert_eq!(explosions[0].colors, [255]);
        assert!(explosions[0].twinkle);

        data.set_loot_component(
            "minecraft:container",
            &json!([{"slot": 0, "item": {"id": "minecraft:diamond", "count": 2}}]),
        );
        assert_eq!(data.container.len(), 1);
        assert_eq!(&*data.container[0].1.item, "minecraft:diamond");
        assert_eq!(data.container[0].1.count, 2);

        data.set_loot_component(
            "minecraft:bundle_contents",
            &json!([{"id": "minecraft:stick", "count": 3}]),
        );
        assert_eq!(data.bundle_contents.len(), 1);
        assert_eq!(&*data.bundle_contents[0].item, "minecraft:stick");
        assert_eq!(data.bundle_contents[0].count, 3);

        data.set_loot_component(
            "minecraft:charged_projectiles",
            &json!([{"id": "minecraft:arrow", "count": 2}]),
        );
        assert_eq!(data.charged.len(), 1);
        assert_eq!(&*data.charged[0].item, "minecraft:arrow");
        assert_eq!(data.charged[0].count, 2);

        data.set_loot_component("minecraft:banner_patterns", &serde_json::Value::Null);
        assert!(data.banner_patterns.is_empty());
    }
}
