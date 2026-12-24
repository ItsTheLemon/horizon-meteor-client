//! Commands over items: give, enchant, nbt, peek, ender-chest, inventory, save-map, and locate and
//! name-history, which read one.
use crate::pathing;
use super::systems::{hover, styled};
use super::{Candidates, Command, Ctx, Custom, Reads, Run, Ty, arg, args, lit};
use crate::modules::render::better_tooltips::{component, compound, field, open_container, string};
use crate::{chat, client as game, inv, utils};
use mod_api::text::{TextClick, TextStyle};
use mod_api::{ClientHost, Compound, HostBlockStates, ItemStack, Tag, Text};
use std::cell::RefCell;
use std::collections::HashMap;

pub static COMMANDS: &[Command] = &[GIVE, ENCHANT, NBT, PEEK, ENDER_CHEST, SAVE_MAP, LOCATE, NAME_HISTORY, INVENTORY];

type Host<'a> = &'a mut dyn ClientHost;

const NOT_IN_CREATIVE: &str = "You must be in creative mode to use this.";

fn give(c: &Ctx, host: Host, count: i32) -> Run {
    if !game::instabuild() {
        return Err(NOT_IN_CREATIVE.to_owned());
    }
    let (id, components) = c.item("item");
    let slot = inv::find_range(host, &|s| s.is_none(), 0, 8);
    let slot = if slot.found() { Some(slot.slot) } else { None };
    game::give(&id, components, count as u32, slot).unwrap_or(Ok(()))
}

const GIVE: Command = Command::new("give", "Gives you any item.", &[], |b| {
    b.then(
        arg("item", Ty::Item)
            .executes(|c, host| give(c, host, 1))
            .then(arg("number", Ty::Int(1, 99)).executes(|c, host| give(c, host, c.int("number")))),
    )
});

/// The patch as the game keeps it: values by id, `!id` for a removed default.
type Patch = Compound;

fn patch_of(stack: &ItemStack) -> Patch {
    let mut patch = stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    if stack.damage() != 0 {
        patch.insert("minecraft:damage".into(), Tag::Int(stack.damage() as i32));
    }
    patch
}
/// `PatchedDataComponentMap.set`: a value equal to the item's default leaves the patch.
fn set_component(host: &dyn ClientHost, stack: &ItemStack, patch: &mut Patch, id: &str, value: Tag) {
    patch.remove(&format!("!{id}").as_str().into());
    if host.item_default_component(stack.item(), id).as_ref() == Some(&value) {
        patch.remove(&id.into());
    } else {
        patch.insert(id.into(), value);
    }
}
/// `ItemStack.set` of the held stack, here only.
pub(crate) fn set_held_component(host: &dyn ClientHost, id: &str, value: Tag) {
    set_hand_component(host, false, id, value);
}
pub(crate) fn set_hand_component(host: &dyn ClientHost, offhand: bool, id: &str, value: Tag) {
    let stack = if offhand { inv::off_hand(host) } else { inv::main_hand(host) };
    let Some(stack) = stack else { return };
    let mut patch = patch_of(&stack);
    set_component(host, &stack, &mut patch, id, value);
    game::patch_hand(patch, offhand);
}
/// `PatchedDataComponentMap.remove`
fn remove_component(host: &dyn ClientHost, stack: &ItemStack, patch: &mut Patch, id: &str) {
    patch.remove(&id.into());
    if host.item_default_component(stack.item(), id).is_some() {
        patch.insert(format!("!{id}").as_str().into(), Tag::Compound(Compound::default()));
    }
}
/// `stack.getComponents().keySet()`
fn component_ids(host: &dyn ClientHost, stack: &ItemStack) -> Vec<String> {
    let all = game::registry_ids("minecraft:data_component_type");
    let patch = patch_of(stack);
    all.iter()
        .filter(|id| {
            !patch.contains_key(&format!("!{id}").as_str().into())
                && (patch.contains_key(&id.as_str().into()) || host.item_default_component(stack.item(), id).is_some())
        })
        .cloned()
        .collect()
}

fn try_get_stack(host: &dyn ClientHost) -> Result<ItemStack, String> {
    if !crate::interact::is_creative(host) {
        return Err(NOT_IN_CREATIVE.to_owned());
    }
    inv::main_hand(host).ok_or_else(|| "You need to hold some item to enchant.".to_owned())
}
/// `EnchantmentHelper.getComponentType`
fn enchantments_id(host: &dyn ClientHost, stack: &ItemStack) -> &'static str {
    if inv::is(host, Some(stack), "minecraft:enchanted_book") {
        "minecraft:stored_enchantments"
    } else {
        "minecraft:enchantments"
    }
}
/// Changes the held stack's enchantments and sends it, as `syncItem` does by opening and closing the
/// creative inventory.
fn edit_enchantments(host: Host, f: impl FnOnce(&dyn ClientHost, &ItemStack, &mut Compound)) -> Run {
    let stack = try_get_stack(host)?;
    let id = enchantments_id(host, &stack);
    let mut levels = component(host, &stack, id).as_ref().and_then(compound).cloned().unwrap_or_default();
    f(host, &stack, &mut levels);
    let mut patch = patch_of(&stack);
    set_component(host, &stack, &mut patch, id, Tag::Compound(levels));
    game::set_held(patch, stack.count() as i32);
    Ok(())
}
/// `ItemEnchantments.Mutable.set`
fn set_level(levels: &mut Compound, id: &str, level: i32) {
    if level <= 0 {
        levels.remove(&id.into());
    } else {
        levels.insert(id.into(), Tag::Int(level.min(255)));
    }
}
fn enchant_one(c: &Ctx, host: Host, level: Option<i32>) -> Run {
    let id = c.str("enchantment").to_owned();
    edit_enchantments(host, |host, _, levels| {
        let max = || host.enchantments().iter().find(|e| e.id == id).map_or(1, |e| e.max_level as i32);
        set_level(levels, &id, level.unwrap_or_else(max));
    })
}
fn enchant_all(host: Host, only_possible: bool, level: Option<i32>) -> Run {
    edit_enchantments(host, |host, stack, levels| {
        for e in host.enchantments() {
            if !only_possible || host.enchantment_supports(&e.id, stack.item()) {
                set_level(levels, &e.id, level.unwrap_or(e.max_level as i32));
            }
        }
    })
}
const LEVEL: Ty = Ty::Int(i32::MIN, i32::MAX);
const ENCHANTMENT: Ty = Ty::Entry("minecraft:enchantment");

const ENCHANT: Command = Command::new("enchant", "Enchants the item in your hand. REQUIRES Creative mode.", &[], |mut b| {
    b = b.then(
        lit("one").then(
            arg("enchantment", ENCHANTMENT)
                .then(lit("level").then(arg("level", LEVEL).executes(|c, host| enchant_one(c, host, Some(c.int("level"))))))
                .then(lit("max").executes(|c, host| enchant_one(c, host, None))),
        ),
    );
    for (name, only_possible) in [("all_possible", true), ("all", false)] {
        b = b.then(
            lit(name)
                .then(
                    lit("level")
                        .then(arg("level", LEVEL).executes(move |c, host| enchant_all(host, only_possible, Some(c.int("level"))))),
                )
                .then(lit("max").executes(move |_, host| enchant_all(host, only_possible, None))),
        );
    }
    b.then(lit("clear").executes(|_, host| edit_enchantments(host, |_, _, levels| *levels = Compound::default())))
        .then(lit("remove").then(arg("enchantment", ENCHANTMENT).executes(|c, host| {
            edit_enchantments(host, |_, _, levels| {
                levels.remove(&c.str("enchantment").into());
            })
        })))
});

thread_local! {
    /// The held stack and its component ids, for the completions of `.nbt remove`.
    static HELD: RefCell<(Option<ItemStack>, Vec<String>)> = RefCell::default();
}
/// Called while a command is being typed.
pub fn note_held(host: &dyn ClientHost) {
    let stack = inv::main_hand(host);
    if HELD.with_borrow(|h| h.0 != stack) {
        let mut ids = stack.as_ref().map_or_else(Vec::new, |s| component_ids(host, s));
        // no codec
        ids.retain(|id| id != "minecraft:creative_slot_lock" && id != "minecraft:map_post_processing");
        HELD.set((stack, ids));
    }
}

/// `ResourceKeyArgument.key(DATA_COMPONENT_TYPE)`, completed from the held stack.
static HELD_COMPONENT: Custom = Custom {
    id: "meteor:held_component",
    reads: Reads::Id,
    parse: |s| Ok(if s.contains(':') { s.to_owned() } else { format!("minecraft:{s}") }),
    suggest: |_| Candidates::Ids(HELD.with_borrow(|h| h.1.clone())),
};

/// `validBasic`
fn valid(host: Host) -> Option<ItemStack> {
    if !game::instabuild() {
        NBT.error(host, "Creative mode only.");
        return None;
    }
    let stack = inv::main_hand(host);
    if stack.is_none() {
        NBT.error(host, "You must hold an item in your main hand.");
    }
    stack
}
/// `ItemStack.validateStrict(..).getOrThrow(MALFORMED_ITEM_EXCEPTION)`, then `setStack`
fn checked(host: Host, stack: &ItemStack, test: &Patch, patch: Patch) -> Run {
    if let Some(error) = game::validate_held(test) {
        let format = host.translate("arguments.item.malformed").unwrap_or_else(|| "Malformed item: '%s'".to_owned());
        return Err(format.replacen("%s", &error, 1));
    }
    game::set_held(patch, stack.count() as i32);
    Ok(())
}
fn added(host: &dyn ClientHost, stack: &ItemStack, new: &Compound) -> Patch {
    let mut patch = patch_of(stack);
    for (id, value) in new {
        set_component(host, stack, &mut patch, &id.to_string_lossy(), value.clone());
    }
    patch
}

/// `copyButton`, then the held stack as `EntityDataAccessor(player)`'s `SelectedItem` shows it.
fn held_text() -> (Text, String) {
    let mut style = TextStyle::default();
    style.underlined = Some(true);
    style.click = Some(chat::command_click(&format!("{} copy", NBT.text())));
    style.hover = hover(Text::literal("Copy the NBT data to your clipboard."));
    let text = Text::literal("").append(Text::literal("NBT").with_style(style));
    match game::held_nbt() {
        Some((pretty, nbt)) => (text.append(Text::literal(" ")).append(pretty), nbt),
        None => (text.append(Text::literal("{}")), "{}".to_owned()),
    }
}

const NBT: Command = Command::new(
    "nbt",
    "Modifies NBT data for an item, example: .nbt add {display:{Name:'{\"text\":\"$cRed Name\"}'}}",
    &[],
    |b| {
        b.then(lit("add").then(arg("component", Ty::Components).executes(|c, host| {
            let Some(stack) = valid(host) else { return Ok(()) };
            let patch = added(host, &stack, &c.components("component"));
            checked(host, &stack, &patch, patch.clone())
        })))
        .then(lit("set").then(arg("component", Ty::Components).executes(|c, host| {
            let Some(stack) = valid(host) else { return Ok(()) };
            let new = c.components("component");
            let test = added(host, &stack, &new);
            let mut patch = test.clone();
            for id in component_ids(host, &stack) {
                if !new.contains_key(&id.as_str().into()) {
                    remove_component(host, &stack, &mut patch, &id);
                }
            }
            checked(host, &stack, &test, patch)
        })))
        .then(lit("remove").then(arg("component", Ty::Custom(&HELD_COMPONENT)).executes(|c, host| {
            let Some(stack) = valid(host) else { return Ok(()) };
            let mut patch = patch_of(&stack);
            remove_component(host, &stack, &mut patch, c.str("component"));
            game::set_held(patch, stack.count() as i32);
            Ok(())
        })))
        .then(lit("get").executes(|_, host| {
            NBT.info_text(host, held_text().0);
            Ok(())
        }))
        .then(lit("copy").executes(|_, host| {
            let (text, nbt) = held_text();
            let _ = host.set_clipboard_text(&nbt);
            NBT.info_text(host, text.append(Text::literal(" data copied!")));
            Ok(())
        }))
        .then(lit("count").then(arg("count", Ty::Int(-127, 127)).executes(|c, host| {
            let Some(stack) = valid(host) else { return Ok(()) };
            let count = c.int("count");
            game::set_held(patch_of(&stack), count);
            NBT.info(host, &format!("Set mainhand stack count to {count}."));
            Ok(())
        })))
    },
);

const PEEK: Command = Command::new("peek", "Lets you see what's inside storage block items.", &[], |b| {
    b.executes(|_, host| {
        let frame = match host.crosshair_target() {
            Some(mod_api::CrosshairTarget::Entity { entity, .. }) => game::frame_item(entity.id()),
            _ => None,
        };
        let frame = frame.and_then(|t| ItemStack::from_nbt(&*host, &t));
        for stack in [inv::main_hand(host), inv::off_hand(host), frame].into_iter().flatten() {
            if open_container(host, &stack) {
                return Ok(());
            }
        }
        Err("You must be holding a storage block or looking at an item frame.".to_owned())
    })
});

const ENDER_CHEST: Command =
    Command::new("ender-chest", "Allows you to preview memory of your ender chest.", &["ec", "echest"], |b| {
        b.executes(|_, host| {
            if let Some(stack) = inv::key(host, "minecraft:ender_chest").and_then(|k| ItemStack::new(k, 1)) {
                open_container(host, &stack);
            }
            Ok(())
        })
    });

/// The held filled map's id, main hand first.
fn held_map(host: &dyn ClientHost) -> Option<i32> {
    let map = [inv::main_hand(host), inv::off_hand(host)].into_iter().flatten().find(|s| inv::is(host, Some(s), "minecraft:filled_map"))?;
    match component(host, &map, "minecraft:map_id") {
        Some(Tag::Int(id)) => Some(id),
        _ => None,
    }
}
fn save_map(host: Host, scale: i32) -> Run {
    let not_held = "You must be holding a filled map.";
    let state = held_map(host).and_then(|id| host.map_data(id)).ok_or(not_held)?;
    // the map's texture, 128 pixels wide
    let pixels: Vec<[u8; 4]> =
        state.colors.iter().map(|c| host.block_states().map_color_rgba(*c).unwrap_or_default()).collect();
    crate::file_dialog::save("png", move |host, path| {
        let path = if path.ends_with(".png") { path } else { format!("{path}.png") };
        let scale = scale as usize;
        // Graphics.drawImage without hints takes the nearest pixel
        let mut data = Vec::with_capacity(scale * scale * 4);
        for y in 0..scale {
            for x in 0..scale {
                let at = (y * 128 / scale) * 128 + x * 128 / scale;
                data.extend(pixels.get(at).copied().unwrap_or_default());
            }
        }
        if let Err(e) = std::fs::write(&path, crate::file_dialog::png(scale as u32, scale as u32, &data)) {
            SAVE_MAP.error(host, "Error writing map texture");
            eprintln!("[meteor-client] {e}");
        }
    });
    Ok(())
}

const SAVE_MAP: Command = Command::new("save-map", "Saves a map to an image.", &["sm"], |b| {
    b.executes(|_, host| save_map(host, 128))
        .then(arg("scale", Ty::Int(1, i32::MAX)).executes(|c, host| save_map(host, c.int("scale"))))
});

/// The throws of `.locate stronghold`.
#[derive(Default)]
struct Throws {
    /// Subscribed to the packets.
    on: bool,
    starts: [Option<[f64; 3]>; 2],
    ends: [Option<[f64; 3]>; 2],
    /// Where each flying eye was last.
    eyes: HashMap<u32, [f64; 3]>,
    /// The eyes that went, since the last tick.
    gone: Vec<[f64; 3]>,
}
thread_local! {
    static THROWS: RefCell<Throws> = RefCell::default();
}

fn located(host: Host, what: &str, at: [f64; 3]) {
    LOCATE.info_text(host, Text::literal(format!("{what} located at ")).append(chat::format_coords(at)).append(Text::literal(".")));
}
/// A held explorer map: its name, what it is for, the icon it has and the thing it leads to.
fn locate_by_map(host: Host, map: &str, icon: &str) -> Option<Result<[f64; 3], &'static str>> {
    let stack = inv::main_hand(host).filter(|s| inv::is(host, Some(s), "minecraft:filled_map"))?;
    let name = game::plain(&component(host, &stack, "minecraft:item_name")?)?;
    if Some(name) != host.translate(map) {
        return None;
    }
    let Some(icons) = component(host, &stack, "minecraft:map_decorations") else {
        return Some(Err("Couldn't locate the map icons!"));
    };
    let found = compound(&icons).and_then(|c| {
        c.iter().filter_map(|(_, d)| compound(d)).find(|d| string(field(d, "type")).is_some_and(|t| t == icon)).map(|d| {
            let at = |k| crate::modules::render::better_tooltips::number(field(d, k)).unwrap_or(0.0);
            [at("x"), 62.0, at("z")]
        })
    });
    Some(found.ok_or(""))
}
fn locate_map(host: Host, [map, icon, need, what, none]: [&str; 5]) -> Run {
    match locate_by_map(host, map, icon) {
        None => LOCATE.error(host, need),
        Some(Err("")) => LOCATE.error(host, none),
        Some(Err(e)) => LOCATE.error(host, e),
        Some(Ok(at)) => located(host, what, at),
    }
    Ok(())
}
/// `findByBlockList`, and what is said about it.
fn locate_by_blocks(host: Host, blocks: &[&str], what: &str, none: &str) -> Run {
    let found = pathing::scan(host, blocks);
    let Some(first) = found.first() else {
        LOCATE.error(host, none);
        return Ok(());
    };
    if found.len() < 3 {
        LOCATE.warning(host, &format!("Only {} block(s) found. This search might be a false positive.", found.len()));
    }
    located(host, what, first.map(f64::from));
    Ok(())
}
fn locate_in(host: Host, dimension: &str, wrong: &str, blocks: &[&str], what: &str, none: &str) -> Run {
    if host.client_session().client_level().map(|l| l.dimension_id()) != Some(dimension) {
        LOCATE.error(host, wrong);
    } else if !pathing::AVAILABLE {
        LOCATE.error(host, "Locating this structure requires Baritone.");
    } else {
        return locate_by_blocks(host, blocks, what, none);
    }
    Ok(())
}
fn cancel_locate(host: Host) {
    LOCATE.warning(host, "Locate canceled");
    THROWS.with_borrow_mut(|t| t.on = false);
}

const LOCATE: Command = Command::new("locate", "Locates structures", &["loc"], |b| {
    b.then(lit("buried_treasure").executes(|_, host| {
        locate_map(
            host,
            [
                "item.minecraft.buried_treasure_map",
                "minecraft:red_x",
                "You need to hold a (highlight)buried treasure map(default)!",
                "Buried Treasure",
                "Couldn't locate the buried treasure!",
            ],
        )
    }))
    .then(lit("mansion").executes(|_, host| {
        locate_map(
            host,
            [
                "item.minecraft.woodland_mansion_map",
                "minecraft:mansion",
                "You need to hold a (highlight)woodland mansion map(default)!",
                "Mansion",
                "Couldn't locate the mansion!",
            ],
        )
    }))
    .then(lit("monument").executes(|_, host| {
        if pathing::AVAILABLE && locate_by_map(host, "item.minecraft.ocean_monument_map", "minecraft:monument").is_none() {
            return locate_by_blocks(
                host,
                &["minecraft:prismarine_bricks", "minecraft:sea_lantern", "minecraft:dark_prismarine"],
                "Monument",
                "No monument found. Try using an (highlight)ocean monument map(default) for more success.",
            );
        }
        locate_map(
            host,
            [
                "item.minecraft.ocean_monument_map",
                "minecraft:monument",
                "Locating this structure without an (highlight)ocean monument map(default) requires Baritone.",
                "Monument",
                "Couldn't locate the monument!",
            ],
        )
    }))
    .then(lit("stronghold").executes(|_, host| {
        let eye = |s: Option<&ItemStack>| inv::is(&*host, s, "minecraft:ender_eye");
        if inv::find_in_hotbar(&*host, &eye).found() {
            pathing::follow_kind(host, "minecraft:eye_of_ender");
            THROWS.set(Throws { on: true, ..Throws::default() });
            LOCATE.info(host, "Please throw the first Eye of Ender");
        } else if pathing::AVAILABLE {
            return locate_by_blocks(
                host,
                &["minecraft:end_portal_frame"],
                "Stronghold",
                "No stronghold found nearby. You can use (highlight)Ender Eyes(default) for more success.",
            );
        } else {
            LOCATE.error(host, "No Eyes of Ender found in hotbar.");
        }
        Ok(())
    }))
    .then(lit("nether_fortress").executes(|_, host| {
        locate_in(
            host,
            "minecraft:the_nether",
            "You need to be in the nether to locate a nether fortress.",
            &["minecraft:nether_bricks", "minecraft:nether_brick_fence", "minecraft:nether_wart"],
            "Fortress",
            "No nether fortress found.",
        )
    }))
    .then(lit("end_city").executes(|_, host| {
        locate_in(
            host,
            "minecraft:the_end",
            "You need to be in the end to locate an end city.",
            &[
                "minecraft:purpur_block",
                "minecraft:purpur_pillar",
                "minecraft:purpur_slab",
                "minecraft:purpur_stairs",
                "minecraft:end_stone_bricks",
                "minecraft:end_rod",
            ],
            "End city",
            "No end city found.",
        )
    }))
    .then(lit("lodestone").executes(|_, host| {
        let stack = inv::main_hand(host).filter(|s| inv::is(host, Some(s), "minecraft:compass"));
        let Some(stack) = stack else {
            LOCATE.error(host, "You need to hold a (highlight)lodestone(default) compass!");
            return Ok(());
        };
        let tracker = component(host, &stack, "minecraft:lodestone_tracker");
        let Some(tracker) = tracker.as_ref().and_then(compound) else {
            LOCATE.error(host, "Couldn't get the components data. Are you holding a (highlight)lodestone(default) compass?");
            return Ok(());
        };
        let pos = field(tracker, "target").and_then(compound).and_then(|t| match field(t, "pos") {
            Some(Tag::IntArray(p)) if p.len() == 3 => Some([p[0], p[1], p[2]].map(f64::from)),
            _ => None,
        });
        match pos {
            Some(at) => located(host, "Lodestone", at),
            None => LOCATE.error(host, "Couldn't get the lodestone's target!"),
        }
        Ok(())
    }))
    .then(lit("cancel").executes(|_, host| {
        cancel_locate(host);
        Ok(())
    }))
});

/// `ClientboundAddEntityPacket` of an eye of ender.
pub fn eye_added(id: u32, at: [f64; 3]) {
    THROWS.with_borrow_mut(|t| {
        if t.on {
            t.eyes.insert(id, at);
            let i = usize::from(t.starts[0].is_some());
            t.starts[i] = Some(at);
        }
    });
}
/// `EntityRemovedEvent`
pub fn entity_removed(id: u32) {
    THROWS.with_borrow_mut(|t| {
        if let Some(at) = t.eyes.remove(&id).filter(|_| t.on) {
            t.gone.push(at);
        }
    });
}

fn follow_eyes(host: Host) {
    if !THROWS.with_borrow(|t| t.on) {
        return;
    }
    for at in THROWS.with_borrow_mut(|t| std::mem::take(&mut t.gone)) {
        let first = THROWS.with_borrow(|t| t.ends[0].is_none());
        LOCATE.info(host, &format!("{} Eye of Ender's trajectory saved.", if first { "First" } else { "Second" }));
        THROWS.with_borrow_mut(|t| t.ends[usize::from(!first)] = Some(at));
        if first {
            LOCATE.info(host, "Please throw the second Eye Of Ender from a different location.");
        } else {
            find_stronghold(host);
        }
    }
    for e in utils::entities(host) {
        THROWS.with_borrow_mut(|t| {
            if let (Some(at), Some(now)) = (t.eyes.get_mut(&e.id()), e.position(&*host)) {
                *at = now;
            }
        });
    }
}

fn find_stronghold(host: Host) {
    pathing::stop(host);
    let (starts, ends) = THROWS.with_borrow(|t| (t.starts, t.ends));
    let ([Some(s1), Some(s2)], [Some(e1), Some(e2)]) = (starts, ends) else {
        LOCATE.error(host, "Missing position data");
        cancel_locate(host);
        return;
    };
    let [x, z] = intersection([s2[0], s2[2], e2[0], e2[2]], [s1[0], s1[2], e1[0], e1[2]]);
    if !x.is_finite() || !z.is_finite() {
        LOCATE.error(host, "Unable to calculate intersection.");
        cancel_locate(host);
        return;
    }
    THROWS.with_borrow_mut(|t| t.on = false);
    let text = Text::literal("Stronghold roughly located at ").append(chat::format_coords([x, 0.0, z])).append(Text::literal("."));
    LOCATE.info_text(host, text);
}
/// `calcIntersection`
fn intersection(line: [f64; 4], line2: [f64; 4]) -> [f64; 2] {
    let (a1, b1) = (line[3] - line[1], line[0] - line[2]);
    let c1 = a1 * line[0] + b1 * line[1];
    let (a2, b2) = (line2[3] - line2[1], line2[0] - line2[2]);
    let c2 = a2 * line2[0] + b2 * line2[1];
    let delta = a1 * b2 - a2 * b1;
    [(b2 * c1 - b1 * c2) / delta, (a1 * c2 - a2 * c1) / delta]
}

thread_local! {
    /// The players looked up, by the request's token.
    static LOOKUPS: RefCell<HashMap<u64, args::Listed>> = RefCell::default();
}

const NAME_HISTORY: Command = Command::new(
    "name-history",
    "Provides a list of a players previous names from the laby.net api.",
    &["history", "names"],
    |b| {
        b.then(arg("player", Ty::Custom(&args::LISTED)).executes(|c, host| {
            let Some(player) = args::listed(c.str("player")) else { return Ok(()) };
            let u = format!("{:032x}", player.uuid);
            let uuid = [&u[..8], &u[8..12], &u[12..16], &u[16..20], &u[20..]].join("-");
            let token = crate::http::token();
            LOOKUPS.with_borrow_mut(|l| l.insert(token, player));
            if host.http_get(&format!("https://laby.net/api/v2/user/{uuid}/get-profile"), token).is_err() {
                name_history(host, token, None);
            }
            Ok(())
        }))
    },
);

/// An answered request: true if it was this command's.
pub fn name_history(host: Host, token: u64, body: Option<&str>) -> bool {
    let Some(player) = LOOKUPS.with_borrow_mut(|l| l.remove(&token)) else { return false };
    let failed = "There was an error fetching that users name history.";
    let Some(history) = body.and_then(crate::json::parse) else {
        NAME_HISTORY.error(host, failed);
        return true;
    };
    let names = history.get("username_history").map(crate::json::Json::items).unwrap_or_default();
    if names.is_empty() {
        NAME_HISTORY.error(host, failed);
        // Java goes on into a null list when there is none
        if history.get("username_history").is_none() {
            return true;
        }
    }
    let name = &player.name;
    let entity = args::player(name);
    let white = crate::renderer::rgba(255, 255, 255, 255);
    let color = entity.map_or(white, |e| utils::player_color(host, e, white));
    let mut style = TextStyle::default();
    style.color = Some(format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b));
    style.click = Some(TextClick::OpenUrl(format!("https://laby.net/@{name}")));
    let mut tip = TextStyle::default();
    tip.color = Some("yellow".to_owned());
    tip.italic = Some(true);
    style.hover = hover(Text::literal("View on laby.net").with_style(tip));
    let title = Text::literal(name.clone())
        .append(Text::literal(if name.ends_with('s') { "'" } else { "'s" }))
        .with_style(style)
        .append(styled(" Username History:", Some("gray"), false));
    NAME_HISTORY.info_text(host, title);
    for entry in names {
        let mut style = TextStyle::default();
        style.color = Some("aqua".to_owned());
        if let Some(at) = entry.get("changed_at").and_then(|d| d.str()).and_then(crate::json::parse_date).filter(|at| *at != 0) {
            let when = styled(crate::json::local_date(at), Some("white"), false);
            style.hover = hover(styled("Changed at: ", Some("gray"), false).append(when));
        }
        let mut text = Text::literal(entry.get("name").and_then(|n| n.str()).unwrap_or_default()).with_style(style);
        if !entry.get("accurate").is_some_and(crate::json::Json::truthy) {
            let mut style = TextStyle::default();
            style.color = Some("white".to_owned());
            style.hover = hover(Text::literal("This name history entry is not accurate according to laby.net"));
            text = text.append(Text::literal("*").with_style(style));
        }
        chat::send_text(host, "", None, text);
    }
    true
}

pub fn tick_post(host: Host) {
    follow_inventory(host);
    follow_eyes(host);
}

// ---------------------------------------------------------------- inventory

thread_local! {
    static VIEWED: std::cell::Cell<Option<mod_api::EntityRef>> = const { std::cell::Cell::new(None) };
}

fn equipment(host: &dyn ClientHost, player: mod_api::EntityRef) -> Vec<Option<Compound>> {
    use mod_api::EquipmentSlot::{Chest, Feet, Head, Legs, MainHand, OffHand};
    [MainHand, OffHand, Head, Chest, Legs, Feet]
        .map(|slot| crate::mobs::equipment(host, player, slot).and_then(|s| s.to_nbt(host)))
        .to_vec()
}

/// The open screen shows what the player has now.
fn follow_inventory(host: Host) {
    let Some(player) = VIEWED.get() else { return };
    if game::viewing_inventory() {
        game::view_inventory(equipment(host, player));
    } else {
        VIEWED.set(None);
    }
}

const INVENTORY: Command = Command::new("inventory", "Allows you to see parts of another player's inventory.", &["inv", "invsee"], |b| {
    b.then(arg("player", Ty::Custom(&args::PLAYER)).executes(|c, _| {
        let Some(player) = args::player(c.str("player")) else { return Ok(()) };
        // Utils.screenToOpen
        crate::gui::later(move |host| {
            game::view_inventory(equipment(host, player));
            VIEWED.set(Some(player));
        });
        Ok(())
    }))
});
