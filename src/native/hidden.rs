// NoRender `entities` (`EntityRendererMixin.shouldRender`) and `falling-blocks`: a support module compiled
// inside the game's `game::remote` module (horizon-mod.toml, [[native.module]] "meteor_hidden"). The lists
// are set aside while the frame's entities are gathered, with their shadows, flames, leashes and name tags,
// and put back right after. Not here: the own fishing bobber and thrown potions, whose lists the game keeps
// to itself.
use super::*;
use mod_meteor_client::modules::render::no_render::{listed, on};

type Back = Box<dyn FnOnce(&mut Game<'_>)>;
thread_local! {
    static ASIDE: std::cell::RefCell<Vec<Back>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn hides(id: &str) -> bool {
    listed(|v| &v.entities, id)
}

pub fn before(game: &mut Game<'_>) {
    let mut aside: Vec<Back> = Vec::new();
    macro_rules! whole {
        ($hidden:expr, $($list:tt)+) => {
            // an empty one is either empty or already set aside by another mod, which then puts it back itself
            if $hidden && !game.$($list)+.is_empty() {
                let list = std::mem::take(&mut game.$($list)+);
                aside.push(Box::new(move |game| game.$($list)+ = list));
            }
        };
    }
    // the whole list steps aside; what still shows of it is drawn from a copy
    macro_rules! some {
        (|$e:ident| $hidden:expr, $($list:tt)+) => {
            if game.$($list)+.iter().any(|$e| $hidden) {
                let list = std::mem::take(&mut game.$($list)+);
                for $e in list.iter() {
                    if !$hidden {
                        game.$($list)+.push($e.clone());
                    }
                }
                aside.push(Box::new(move |game| game.$($list)+ = list));
            }
        };
    }
    whole!(on(|v| &v.falling_blocks) || hides("minecraft:falling_block"), falling);
    whole!(hides("minecraft:tnt"), tnts);
    whole!(hides("minecraft:painting"), paintings);
    whole!(hides("minecraft:experience_orb"), orbs);
    whole!(hides("minecraft:end_crystal"), crystals);
    whole!(hides("minecraft:item"), dropped);
    whole!(hides("minecraft:trident"), tridents);
    whole!(hides("minecraft:firework_rocket"), rockets);
    whole!(hides("minecraft:ominous_item_spawner"), ominous_spawners);
    whole!(hides("minecraft:armor_stand"), armor_stands);
    whole!(hides("minecraft:cushion"), cushions);
    whole!(hides("minecraft:fishing_bobber"), remote_hooks);
    whole!(hides("minecraft:evoker_fangs"), fangs.list);
    whole!(hides("minecraft:eye_of_ender"), end.eyes);
    some!(|e| hides(if e.glow { "minecraft:glow_item_frame" } else { "minecraft:item_frame" }), item_frames);
    some!(|e| hides(&e.entity_type()), boats);
    some!(|e| hides(&format!("minecraft:{}", e.kind.id().trim_start_matches("minecraft:"))), carts);
    some!(|e| hides(&format!("minecraft:{}", e.entity_type().trim_start_matches("minecraft:"))), creatures.projectiles);
    // the event before a living entity keeps its model back; removed it has no flames, invisible no shadow
    let mut living = Vec::new();
    for m in game.mobs.iter_mut().filter(|m| hides(&m.kind.id)) {
        living.push((m.id, m.removed, m.invisible));
        (m.removed, m.invisible) = (true, true);
    }
    if !living.is_empty() {
        aside.push(Box::new(move |game| {
            for m in game.mobs.iter_mut() {
                if let Some((_, removed, invisible)) = living.iter().find(|(id, ..)| *id == m.id) {
                    (m.removed, m.invisible) = (*removed, *invisible);
                }
            }
        }));
    }
    ASIDE.set(aside);
}

pub fn after(game: &mut Game<'_>) {
    for back in ASIDE.take() {
        back(game);
    }
}
