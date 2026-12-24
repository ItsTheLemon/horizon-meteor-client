//! `gui.screens.settings`: the screens that choose from the game's registries.
use super::containers::{self, View};
use super::controls::*;
use super::data;
use super::render::Renderer;
use super::screens::{distance, in_words};
use super::settings_ui::{window_page, window_root};
use super::textbox::{Number, number_edit, text_box};
use super::theme::Theme;
use super::widget::*;
use super::{Page, back, open};
use crate::settings::*;
use crate::utils::names;
use mod_api::{ClientHost, Identifier, ItemStack, MobCategory};
use std::cell::{Cell as Shared, RefCell};
use std::rc::Rc;

// ---------------------------------------------------------------- registries

/// `BuiltInRegistries`, for the screens opened outside a world.
fn builtin(name: &str) -> Vec<String> {
    let line = include_str!("../../assets/meteor_client/registries.txt").lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(' '));
    line.map(|l| l.split(' ').map(|id| format!("minecraft:{id}")).collect()).unwrap_or_default()
}

/// The ids of a registry in its order.
pub fn registry(host: &dyn ClientHost, name: &str) -> Vec<String> {
    match host.registry_entries(&format!("minecraft:{name}")) {
        Some(ids) if !ids.is_empty() => ids.iter().map(ToString::to_string).collect(),
        _ => builtin(name),
    }
}

fn path(id: &str) -> &str {
    id.split_once(':').map_or(id, |(_, p)| p)
}

/// `block.asItem()`; air for a block without one.
fn block_item(host: &dyn ClientHost, id: &str) -> String {
    let item = Identifier::parse(id).ok().and_then(|i| host.block_key(&i.to_string())).and_then(|b| host.block_item(b));
    match item.and_then(|i| crate::inv::id_of(host, i)) {
        Some(id) => id,
        // no world: most blocks' items have the block's name
        None if host.registry_entries("minecraft:block").is_none() && builtin("item").iter().any(|i| i == id) => id.to_owned(),
        None => "minecraft:air".to_owned(),
    }
}

// ---------------------------------------------------------------- icons

#[derive(Clone)]
pub enum Icon {
    /// `theme.label`: none.
    None,
    Item(String),
    Stack(Box<ItemStack>),
}

/// `WItem` of a stack.
struct StackItem {
    base: Base,
    stack: Box<ItemStack>,
}
impl Widget for StackItem {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        (self.base.w, self.base.h) = (th.s(32.0), th.s(32.0));
    }
    fn draw(&mut self, _: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        r.sized_stack(&self.stack, self.base.x, self.base.y, self.base.w);
    }
}

/// `WTexture` of the empty spawn egg.
struct EmptyEgg {
    base: Base,
}
impl Widget for EmptyEgg {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        (self.base.w, self.base.h) = (th.s(32.0), th.s(32.0));
    }
    fn draw(&mut self, _: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        let b = &self.base;
        r.image("meteor_client:textures/empty_spawn_egg.png", b.x, b.y, b.w, b.h, [16, 16], [16, 16], !0);
    }
}

/// `theme.itemWithLabel`
pub fn item_with_label(icon: &Icon, text: &str) -> HList {
    let mut list = HList::default();
    match icon {
        Icon::None => {}
        Icon::Item(id) => {
            list.add(item(id.clone()));
        }
        Icon::Stack(stack) => {
            list.add(StackItem { base: Base::default(), stack: stack.clone() });
        }
    }
    list.add(label(text.to_owned()));
    list
}

/// A potion with this one field in its contents.
fn potion(host: &dyn ClientHost, field: &str, value: mod_api::Tag) -> Icon {
    let stack = crate::inv::key(host, "minecraft:potion").and_then(|key| {
        let mut stack = ItemStack::new(key, 1)?;
        let contents = mod_api::Tag::compound([(field, value)]);
        if let mod_api::Tag::Compound(patch) = mod_api::Tag::compound([("minecraft:potion_contents", contents)]) {
            let _ = stack.apply_components(&patch);
        }
        Some(stack)
    });
    stack.map_or(Icon::Item("minecraft:potion".to_owned()), |s| Icon::Stack(Box::new(s)))
}

/// `getPotionStack(effect)`
pub fn effect_icon(host: &dyn ClientHost, id: &str) -> Icon {
    potion(host, "custom_color", mod_api::Tag::Int(data::effect_color(id).unwrap_or(0)))
}

// ---------------------------------------------------------------- search

/// `SortingHelper.sort`: the rows that fit the filter, best first; every row in its order without one.
pub fn sort<'a>(rows: impl Iterator<Item = &'a Entry>, filter: &str) -> Vec<&'a Entry> {
    if filter.trim().is_empty() {
        return rows.collect();
    }
    let mut found: Vec<(usize, &Entry)> = Vec::new();
    for row in rows {
        let (mut words, mut best, mut relevancy) = (false, usize::MAX, 0f32);
        for name in &row.names {
            let distance = distance(filter, name);
            words |= in_words(name, filter);
            best = best.min(distance);
            relevancy = relevancy.max(1.0 - distance as f32 / name.encode_utf16().count() as f32);
        }
        if words || relevancy >= 0.5 {
            found.push((best, row));
        }
    }
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|f| f.1).collect()
}

/// The focused filter box every one of these screens starts with.
pub fn filter_box(view: &mut View, filter: &Rc<RefCell<String>>, min_width: f64) {
    let (get, set) = (filter.clone(), filter.clone());
    let mut tb = text_box(move || get.borrow().clone(), move |_, t| *set.borrow_mut() = t.trim().to_owned()).focused();
    tb.base.min_width = min_width;
    view.add(tb).expand_x();
}

// ---------------------------------------------------------------- lists

/// One value a list can hold.
pub struct Entry {
    pub id: String,
    /// `getValueNames`: what the filter looks at.
    pub names: Vec<String>,
    pub icon: Icon,
    pub label: String,
}

impl Entry {
    fn new(id: String, icon: Icon, label: String) -> Entry {
        Entry { names: vec![label.clone(), id.clone()], id, icon, label }
    }
}

/// Every block but air, for `BlockDataSettingScreen`.
pub fn every_block(host: &dyn ClientHost) -> Vec<Entry> {
    let ids = registry(host, "block").into_iter().filter(|id| id != "minecraft:air");
    ids.map(|id| { let (i, n) = (block_item(host, &id), names::block(host, &id)); Entry::new(id, Icon::Item(i), n) }).collect()
}

/// The registry behind a list, as its screen shows it, and the screen's title.
fn entries(host: &dyn ClientHost, of: ListOf, filter: Option<Filter>, chosen: &[String]) -> (&'static str, Vec<Entry>) {
    let passes = |id: &String| filter.is_none_or(|f| f(host, id));
    match of {
        ListOf::Block => {
            let ids = registry(host, "block").into_iter().filter(|id| !id.ends_with("_wall_banner"));
            let ids = ids.filter(|id| if filter.is_none() { id != "minecraft:air" } else { passes(id) });
            ("Select Blocks", ids.map(|id| { let (i, n) = (block_item(host, &id), names::block(host, &id)); Entry::new(id, Icon::Item(i), n) }).collect())
        }
        ListOf::Item => {
            let ids = registry(host, "item").into_iter().filter(|id| passes(id) && id != "minecraft:air");
            ("Select Items", ids.map(|id| { let n = names::item(host, &id); Entry::new(id.clone(), Icon::Item(id), n) }).collect())
        }
        ListOf::Enchantment => {
            let mut ids = chosen.to_vec();
            for id in registry(host, "enchantment") {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            ("Select Enchantments", ids.into_iter().map(|id| { let n = enchantment(host, &id); Entry::new(id, Icon::None, n) }).collect())
        }
        ListOf::Module => {
            let modules = crate::modules::all();
            let all = modules.iter().map(|m| {
                let names = std::iter::once(m.title.clone()).chain(m.info.aliases.iter().map(|a| (*a).to_owned())).collect();
                Entry { id: m.info.name.to_owned(), names, icon: Icon::None, label: m.title.clone() }
            });
            ("Select Modules", all.collect())
        }
        ListOf::PacketType | ListOf::ClientPacket | ListOf::ServerPacket => {
            let all = data::packets().into_iter().filter(|id| passes(id) && of.has_packet(id));
            ("Select Packets", all.map(|id| Entry { names: vec![id.clone()], icon: Icon::None, label: id.clone(), id }).collect())
        }
        ListOf::ParticleType => {
            let all = registry(host, "particle_type").into_iter();
            ("Select Particles", all.map(|id| { let n = names::particle(&id); Entry::new(id, Icon::None, n) }).collect())
        }
        ListOf::ScreenHandler => {
            let all = registry(host, "menu").into_iter();
            ("Select Screen Handlers", all.map(|id| Entry { names: vec![id.clone()], icon: Icon::None, label: id.clone(), id }).collect())
        }
        ListOf::SoundEvent => {
            let all = registry(host, "sound_event").into_iter().map(|id| {
                let name = names::translated(host, &format!("subtitles.{}", path(&id)));
                Entry { names: vec![id.clone(), name], icon: Icon::None, label: path(&id).to_owned(), id }
            });
            ("Select Sounds", all.collect())
        }
        ListOf::StatusEffect => {
            let all = registry(host, "mob_effect").into_iter();
            ("Select Effects", all.map(|id| { let (i, n) = (effect_icon(host, &id), names::effect(host, &id)); Entry::new(id, i, n) }).collect())
        }
        ListOf::BlockEntityType => {
            let all = crate::modules::render::storage_esp::STORAGE.iter().map(|id| {
                Entry::new((*id).to_owned(), Icon::Item((*id).to_owned()), crate::settings::name_to_title(&path(id).replace('_', "-")))
            });
            ("Select Storage Blocks", all.collect())
        }
        ListOf::EntityType | ListOf::Potion | ListOf::Strings => ("", Vec::new()),
    }
}

/// `Names.get(ResourceKey<Enchantment>)`
fn enchantment(host: &dyn ClientHost, id: &str) -> String {
    let key = format!("enchantment.{}", id.replacen(':', ".", 1));
    match names::enchantment(host, id) {
        name if name == key => id.to_owned(),
        name => name,
    }
}

/// A list's own screen.
pub fn list_page(host: &dyn ClientHost, of: ListOf, v: Setting<Vec<String>>) -> Page {
    if of == ListOf::EntityType {
        return entity_page(host, v);
    }
    let (title, entries) = entries(host, of, v.filter(), &v.get());
    let entries = Rc::new(entries);
    let filter: Rc<RefCell<String>> = Rc::default();
    let manual: Rc<RefCell<String>> = Rc::new(RefCell::new("minecraft:".to_owned()));
    window_page(title.to_owned(), move |_, _, view| {
        filter_box(view, &filter, 400.0);
        let sync = crate::systems::config::get().sync_list_setting_widths.clone();
        let (k, f, sync2) = (v.clone(), filter.clone(), sync.clone());
        let (f2, v, entries, manual) = (filter.clone(), v.clone(), entries.clone(), manual.clone());
        view.add(dynamic(
            move || format!("{}\n{}\n{:?}", f.borrow(), sync2.get(), k.get()),
            move || {
                // the table is made anew, and with it the box for an id typed by hand
                "minecraft:".clone_into(&mut manual.borrow_mut());
                Box::new(sides(of, &entries, &v, &f2.borrow(), sync.get(), &manual))
            },
        ))
        .expand_x();
    })
}

/// `initTable`: what can be chosen on the left, the chosen on the right.
fn sides(of: ListOf, entries: &[Entry], v: &Setting<Vec<String>>, filter: &str, sync: bool, manual: &Rc<RefCell<String>>) -> Table {
    let chosen = v.get();
    let side = |rows: Vec<&Entry>, left: bool| {
        let mut t = Table::default();
        for e in rows {
            match e.icon {
                Icon::None => t.add(label(e.label.clone())),
                _ => t.add(item_with_label(&e.icon, &e.label)),
            };
            let (v, id) = (v.clone(), e.id.clone());
            let other = if of == ListOf::Block { wall_banner(&id) } else { None };
            let press = move |_: &mut Cx, _: i32| {
                for id in std::iter::once(&id).chain(&other) {
                    if left { add(&v, id) } else { remove(&v, id) }
                }
            };
            t.add(if left { plus(press) } else { minus(press) }).expand_cell_x().right();
            t.row();
        }
        t
    };
    let mut table = Table::default();
    let mut left = side(sort(entries.iter().filter(|e| !chosen.contains(&e.id)), filter), true);
    let some = !left.cells.is_empty();
    if of == ListOf::Enchantment {
        if some {
            left.add(separator("")).expand_x();
            left.row();
        }
        let mut entry = HList::default();
        let (get, set) = (manual.clone(), manual.clone());
        let mut tb = text_box(move || get.borrow().clone(), move |_, t| *set.borrow_mut() = t.to_owned());
        tb.base.min_width = 120.0;
        entry.add(tb).expand_x();
        let (v, manual) = (v.clone(), manual.clone());
        entry
            .add(plus(move |_, _| {
                let text = manual.borrow().trim().to_owned();
                let text = if text.contains(':') { text } else { format!("minecraft:{text}") };
                if let Ok(id) = Identifier::parse(&text) {
                    add(&v, &id.to_string());
                }
            }))
            .expand_cell_x()
            .right();
        left.add(entry).expand_x();
    }
    let cell = table.add(left).top();
    cell.group = sync.then_some("sync-width");
    if some {
        cell.expand_x();
    }
    if sync || some {
        table.add(vseparator()).expand_widget_y = true;
    }
    // an enchantment typed in by hand is in no list
    let extra: Vec<Entry> = match of {
        ListOf::Enchantment => {
            let new = chosen.iter().filter(|id| !entries.iter().any(|e| e.id == **id));
            new.map(|id| Entry::new(id.clone(), Icon::None, id.clone())).collect()
        }
        _ => Vec::new(),
    };
    let picked = chosen.iter().filter_map(|id| entries.iter().chain(&extra).find(|e| e.id == *id));
    let right = side(sort(picked, filter), false);
    let some = !right.cells.is_empty();
    let cell = table.add(right).top();
    cell.group = sync.then_some("sync-width");
    if some {
        cell.expand_x();
    }
    table
}

/// `getAdditionalValue` of a block: the wall's banner with the standing one.
fn wall_banner(id: &str) -> Option<String> {
    path(id).strip_suffix("banner").filter(|p| p.ends_with('_')).map(|p| format!("minecraft:{p}wall_banner"))
}

fn add(v: &Setting<Vec<String>>, id: &str) {
    let mut list = v.get();
    if !list.iter().any(|n| n == id) {
        list.push(id.to_owned());
        v.set(list);
    }
}
fn remove(v: &Setting<Vec<String>>, id: &str) {
    let mut list = v.get();
    if let Some(i) = list.iter().position(|n| n == id) {
        list.remove(i);
        v.set(list);
    }
}

// ---------------------------------------------------------------- entities

struct EntityRow {
    id: String,
    name: String,
    egg: bool,
    /// Its place in [`SECTIONS`].
    section: usize,
}

const SECTIONS: [&str; 5] = ["Animals", "Water Animals", "Monsters", "Ambient", "Misc"];

/// `EntityTypeListSettingScreen`.
fn entity_page(host: &dyn ClientHost, v: Setting<Vec<String>>) -> Page {
    let filter = v.filter();
    let items = registry(host, "item");
    let rows: Vec<EntityRow> = registry(host, "entity_type")
        .into_iter()
        .filter(|id| filter.is_none_or(|f| f(host, id)))
        .map(|id| {
            let section = match mod_api::__private::resolved_entity_type_key(&id).and_then(|k| k.category(host)) {
                Some(MobCategory::Creature) => 0,
                Some(
                    MobCategory::WaterAmbient | MobCategory::WaterCreature | MobCategory::UndergroundWaterCreature | MobCategory::Axolotls,
                ) => 1,
                Some(MobCategory::Monster) => 2,
                Some(MobCategory::Ambient) => 3,
                _ => 4,
            };
            EntityRow { name: names::entity_type(host, &id), egg: items.contains(&format!("{id}_spawn_egg")), section, id }
        })
        .collect();
    let water = v.with(|v| rows.iter().filter(|r| r.section == 1 && v.contains(&r.id)).count());
    let open: Rc<[Shared<bool>; 5]> = Rc::new(std::array::from_fn(|_| Shared::new((water + 8) / 2 <= 20)));
    let first = Rc::new(Shared::new(true));
    let rows = Rc::new(rows);
    let filter: Rc<RefCell<String>> = Rc::default();
    window_page("Select entities".to_owned(), move |_, _, view| {
        filter_box(view, &filter, 400.0);
        let (f, f2, rows, v, open, first) = (filter.clone(), filter.clone(), rows.clone(), v.clone(), open.clone(), first.clone());
        view.add(dynamic(
            move || f.borrow().clone(),
            move || {
                let filter = f2.borrow().clone();
                let mut shown: Vec<(usize, &EntityRow)> = rows.iter().map(|r| (0, r)).collect();
                if !filter.is_empty() {
                    for s in &mut shown {
                        s.0 = distance(&filter, &s.1.name);
                    }
                    shown.retain(|(d, r)| in_words(&r.name, &filter) || *d < r.name.encode_utf16().count() / 2);
                    shown.sort_by_key(|s| s.0);
                }
                let first = first.replace(false);
                let mut list = VList::default();
                for (i, title) in SECTIONS.into_iter().enumerate() {
                    let mut table = Table::default();
                    let mut ids = Vec::new();
                    for (_, r) in shown.iter().filter(|(_, r)| r.section == i) {
                        ids.push(r.id.clone());
                        entity_row(&mut table, r, &v);
                    }
                    if ids.is_empty() {
                        continue;
                    }
                    let (get, set, all) = (v.clone(), v.clone(), rows.clone());
                    let every = checkbox(
                        move || get.with(|v| all.iter().any(|r| r.section == i && v.contains(&r.id))),
                        move |_, on| {
                            let mut list = set.get();
                            if on {
                                for id in &ids {
                                    if !list.contains(id) {
                                        list.push(id.clone());
                                    }
                                }
                            } else {
                                list.retain(|n| !ids.contains(n));
                            }
                            set.set(list);
                        },
                    );
                    let state = open.clone();
                    let mut section =
                        containers::section_with(title, open[i].get(), Some(Box::new(every)), table, move |e| state[i].set(e));
                    if first {
                        section.from_closed();
                    }
                    list.add(section).expand_x();
                }
                Box::new(list)
            },
        ))
        .expand_x();
    })
}

fn entity_row(t: &mut Table, r: &EntityRow, v: &Setting<Vec<String>>) {
    if r.egg {
        t.add(item(format!("{}_spawn_egg", r.id)));
    } else {
        t.add(EmptyEgg { base: Base::default() });
    }
    t.add(label(r.name.clone()));
    let (get, set, id, id2) = (v.clone(), v.clone(), r.id.clone(), r.id.clone());
    t.add(checkbox(
        move || get.with(|v| v.contains(&id)),
        move |_, on| if on { add(&set, &id2) } else { remove(&set, &id2) },
    ))
    .expand_cell_x()
    .right();
    t.row();
}

// ---------------------------------------------------------------- one value

/// `BlockSettingScreen` and `ItemSettingScreen`.
pub fn id_page(host: &dyn ClientHost, of: ListOf, v: Setting<String>) -> Page {
    let filter = v.filter();
    let block = of == ListOf::Block;
    let ids = registry(host, if block { "block" } else { "item" }).into_iter();
    let ids = ids.filter(|id| filter.is_none_or(|f| f(host, id)) && id != "minecraft:air" && !(block && id.ends_with("_wall_banner")));
    let rows: Rc<Vec<Entry>> = Rc::new(
        ids.map(|id| match block {
            true => { let (i, n) = (block_item(host, &id), names::block(host, &id)); Entry::new(id, Icon::Item(i), n) }
            false => { let n = names::item(host, &id); Entry::new(id.clone(), Icon::Item(id), n) }
        })
        .collect(),
    );
    let filter: Rc<RefCell<String>> = Rc::default();
    window_page(if block { "Select Block" } else { "Select item" }.to_owned(), move |_, _, view| {
        filter_box(view, &filter, 400.0);
        let (f, f2, rows, v) = (filter.clone(), filter.clone(), rows.clone(), v.clone());
        view.add(dynamic(
            move || f.borrow().clone(),
            move || {
                let words = f2.borrow().to_lowercase();
                let mut t = Table::default();
                for r in rows.iter().filter(|r| r.label.to_lowercase().contains(&words)) {
                    t.add(item_with_label(&r.icon, &r.label));
                    let (v, id) = (v.clone(), r.id.clone());
                    t.add(button("Select", move |cx, _| {
                        v.set(id.clone());
                        cx.later(back);
                    }))
                    .expand_cell_x()
                    .right();
                    t.row();
                }
                Box::new(t)
            },
        ))
        .expand_x();
    })
}

/// The icon of a `BlockSetting` or `ItemSetting`.
pub struct IdItem {
    base: Base,
    of: ListOf,
    get: Box<dyn Fn() -> String>,
    /// The value last drawn and its item.
    seen: (String, String),
}
pub fn id_item(of: ListOf, get: impl Fn() -> String + 'static) -> IdItem {
    IdItem { base: Base::default(), of, get: Box::new(get), seen: Default::default() }
}
impl Widget for IdItem {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        (self.base.w, self.base.h) = (th.s(32.0), th.s(32.0));
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        let id = (self.get)();
        if self.seen.0 != id {
            let item = if self.of == ListOf::Block { block_item(cx.host, &id) } else { id.clone() };
            self.seen = (id, item);
        }
        if self.seen.1 != "minecraft:air" {
            r.item(&self.seen.1, self.base.x, self.base.y, self.base.w);
        }
    }
}

// ---------------------------------------------------------------- potions

/// `WItemWithLabel.getStringToAppend`
fn potion_suffix(p: &data::Potion) -> String {
    let level = if p.amplifier > 0 { format!("{} ", p.amplifier + 1) } else { String::new() };
    let s = p.ticks / 20;
    format!(" {level}({:02}:{:02})", s / 60, s % 60)
}

/// A `MyPotion`'s icon, its label, and the label it gets once the row was set again.
pub fn potion_parts(host: &dyn ClientHost, value: &str) -> (Icon, String, String) {
    let base = names::translated(host, "item.minecraft.potion");
    let Some(p) = data::POTIONS.iter().find(|p| p.value.eq_ignore_ascii_case(value)) else { return (Icon::None, base.clone(), base) };
    let hover = names::translated(host, &format!("item.minecraft.potion.effect.{}", p.name));
    let end = potion_suffix(p);
    (potion(host, "potion", mod_api::Tag::String(format!("minecraft:{}", p.id).as_str().into())), format!("{base}{end}"), format!("{hover}{end}"))
}

pub fn is_potion(names: &[&str]) -> bool {
    names.iter().copied().eq(data::POTIONS.iter().map(|p| p.value))
}

/// The label of a `PotionSetting`'s row. Java keeps the potion the row was made with: closing the
/// screen and resetting set that one again, which only changes its name.
pub struct PotionItem {
    base: Base,
    value: String,
    again: Rc<Shared<bool>>,
    shown: Option<(bool, Icon, String, String)>,
}
pub fn potion_item(value: String) -> (PotionItem, Rc<Shared<bool>>) {
    let again: Rc<Shared<bool>> = Rc::default();
    (PotionItem { base: Base::default(), value, again: again.clone(), shown: None }, again)
}
impl PotionItem {
    fn text(&self) -> &str {
        self.shown.as_ref().map_or("", |(again, _, first, then)| if *again { then } else { first })
    }
}
impl Widget for PotionItem {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        self.base.w = th.s(32.0) + th.s(3.0) + th.text_width(self.text(), false);
        self.base.h = th.s(32.0);
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        let again = self.again.get();
        if self.shown.as_ref().is_none_or(|s| s.0 != again) {
            let (icon, first, then) = potion_parts(cx.host, &self.value);
            self.shown = Some((again, icon, first, then));
            cx.dirty = true;
        }
        let th = cx.th.clone();
        let (x, y, s) = (self.base.x, self.base.y, th.s(32.0));
        if let Some((_, Icon::Stack(stack), ..)) = &self.shown {
            r.sized_stack(stack, x, y, s);
        }
        let at = (y + s / 2.0 - th.text_height(false) / 2.0).round();
        r.text(&th, self.text(), x + s + th.s(3.0), at, th.text.get(), false);
    }
}

/// `PotionSettingScreen`.
pub fn potion_page(host: &dyn ClientHost, set: Rc<dyn Fn(&str)>) -> Page {
    let rows: Vec<_> = data::POTIONS.iter().map(|p| (p.value, potion_parts(host, p.value))).collect();
    window_page("Select Potion".to_owned(), move |_, _, view| {
        let mut t = Table::default();
        for (value, (icon, text, _)) in &rows {
            t.add(item_with_label(icon, text));
            let (set, value) = (set.clone(), *value);
            t.add(button("Select", move |cx, _| {
                set(value);
                cx.later(back);
            }));
            t.row();
        }
        view.add(t).expand_x();
    })
}

// ---------------------------------------------------------------- amplifiers

/// `StatusEffectAmplifierMapSettingScreen`.
pub fn amplifier_page(host: &dyn ClientHost, v: Setting<AmplifierMap>) -> Page {
    let ids: Vec<String> = v.with(|m| m.0.iter().map(|(id, _)| id.clone()).collect());
    let mut rows: Vec<Entry> =
        ids.into_iter().map(|id| { let (i, n) = (effect_icon(host, &id), names::effect(host, &id)); Entry::new(id, i, n) }).collect();
    rows.sort_by(|a, b| a.label.cmp(&b.label));
    let rows = Rc::new(rows);
    let filter: Rc<RefCell<String>> = Rc::default();
    window_page("Modify Amplifiers".to_owned(), move |_, _, view| {
        filter_box(view, &filter, 400.0);
        let (f, f2, rows, v) = (filter.clone(), filter.clone(), rows.clone(), v.clone());
        view.add(dynamic(
            move || f.borrow().clone(),
            move || {
                let words = f2.borrow().to_lowercase();
                let mut t = Table::default();
                for r in rows.iter().filter(|r| r.label.to_lowercase().contains(&words)) {
                    t.add(item_with_label(&r.icon, &r.label)).expand_cell_x();
                    let n = Number {
                        min: 0.0,
                        max: i32::MAX as f64,
                        slider_min: 0.0,
                        slider_max: 0.0,
                        places: None,
                        no_slider: true,
                        on_release: false,
                    };
                    let (get, set, id, id2) = (v.clone(), v.clone(), r.id.clone(), r.id.clone());
                    let mut level = number_edit(
                        n,
                        move || get.with(|m| m.0.get(&id).map_or(0.0, |l| *l as f64)),
                        move |x| {
                            let mut map = set.get();
                            map.0.insert(id2.clone(), x as i32);
                            set.set(map)
                        },
                    );
                    level.base_mut().min_width = 50.0;
                    t.add(level);
                    t.row();
                }
                Box::new(t)
            },
        ))
        .expand_x();
    })
}

// ---------------------------------------------------------------- font

/// `FontFaceSettingScreen`.
pub fn font_page(v: Setting<FontFace>) -> Page {
    use super::font::Type;
    const TYPES: [&str; 4] = ["Regular", "Bold", "Italic", "Bold Italic"];
    let filter: Rc<RefCell<String>> = Rc::default();
    let types: Rc<RefCell<std::collections::HashMap<String, usize>>> = Rc::default();
    let shown = |filter: &str| -> Vec<String> {
        let words = filter.to_lowercase();
        super::font::families().iter().map(|f| f.name.clone()).filter(|n| n.to_lowercase().contains(&words)).collect()
    };
    let choose = Rc::new({
        let types = types.clone();
        move |name: &str| {
            let style = TYPES[types.borrow().get(name).copied().unwrap_or(0)];
            // `setting.set(null)`: a type the family does not have changes nothing
            if super::font::families().iter().any(|f| f.name == name && f.has(Type::from_name(style))) {
                v.set(FontFace { family: name.to_owned(), style: style.replace(' ', "") });
            }
        }
    });
    let (f, pick) = (filter.clone(), choose.clone());
    let enter = move |cx: &mut Cx| {
        if let Some(name) = shown(&f.borrow()).first() {
            pick(name);
            cx.later(back);
        }
    };
    Page::Custom(window_root("Select Font".to_owned(), Some(Rc::new(enter)), move |th, win, view| {
        view.scrollbar = false;
        filter_box(view, &filter, 0.0);
        let mut inner = containers::view(win[1] - th.s(128.0) - 128.0);
        inner.only_when_over = false;
        let (f, f2, types, choose) = (filter.clone(), filter.clone(), types.clone(), choose.clone());
        inner
            .add(dynamic(
                move || f.borrow().clone(),
                move || {
                    // the table is made anew, and with it the dropdowns
                    types.borrow_mut().clear();
                    let mut t = Table::default();
                    for name in shown(&f2.borrow()) {
                        t.add(label(name.clone()));
                        let (get, set, n, n2) = (types.clone(), types.clone(), name.clone(), name.clone());
                        t.add(dropdown(
                            TYPES.iter().map(|t| (*t).to_owned()).collect(),
                            move || get.borrow().get(&n).copied().unwrap_or(0),
                            move |_, i| {
                                set.borrow_mut().insert(n2.clone(), i);
                            },
                        ))
                        .right();
                        let choose = choose.clone();
                        t.add(button("Select", move |cx, _| {
                            choose(&name);
                            cx.later(back);
                        }))
                        .expand_cell_x()
                        .right();
                        t.row();
                    }
                    Box::new(t)
                },
            ))
            .expand_x();
        view.add(inner).expand_x();
    }))
}

/// Opens a page made with the host at hand.
pub fn opens(page: impl Fn(&dyn ClientHost) -> Page + 'static) -> impl FnMut(&mut Cx, i32) + 'static {
    let page = Rc::new(page);
    move |cx: &mut Cx, _: i32| {
        let page = page.clone();
        cx.later(move |host| {
            let p = page(host);
            open(host, p);
        });
    }
}
