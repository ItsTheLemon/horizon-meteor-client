//! `systems.modules.render.EntityOwner`.
use crate::gui::font::Writer;
use crate::gui::nametag;
use crate::gui::render::Renderer;
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::rgba;
use crate::settings::{Setting, Settings, double};
use crate::utils;
use mod_api::{ClientHost, DrawContext, EntityRef};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Default)]
struct Names {
    /// `uuidToName`.
    of: HashMap<u128, String>,
    /// Requests in flight, by the token each was made with.
    asked: HashMap<u64, u128>,
    token: u64,
    /// Looked up while drawing, to ask for on the next tick.
    wanted: Vec<u128>,
}

thread_local! {
    static NAMES: RefCell<Names> = RefCell::default();
}

/// The session server's answer to a lookup of this mod's.
pub fn response(token: u64, outcome: &mod_api::HttpOutcome) {
    NAMES.with_borrow_mut(|n| {
        let Some(uuid) = n.asked.remove(&token) else { return };
        let name = match outcome {
            mod_api::HttpOutcome::Response { status: 200, body } => profile_name(&String::from_utf8_lossy(body)),
            _ => None,
        };
        n.of.insert(uuid, name.unwrap_or_else(|| "Failed to get name".to_owned()));
    });
}

/// `ProfileResponse.name`.
fn profile_name(body: &str) -> Option<String> {
    let after = body.split_once("\"name\"")?.1;
    let value = after.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    Some(value.split_once('"')?.0.to_owned())
}

struct EntityOwner {
    scale: Setting<f64>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "entity-owner", "Displays the name of the player who owns the entity you're looking at."),
        |settings: &Settings| EntityOwner { scale: settings.default_group().add(double("scale", "The scale of the text.", 1.0).min(0.0)) },
    );
}

/// The name of the player with this uuid: from the world if they are there, else looked up.
fn owner_name(host: &dyn ClientHost, entities: &[EntityRef], uuid: u128) -> String {
    let me = utils::player_entity(host);
    let listed = host
        .client_session()
        .client_tab_list()
        .and_then(|t| t.entries.into_iter().find(|e| e.uuid == uuid).map(|e| e.name));
    if let Some(name) = &listed {
        if me.and_then(|p| p.name(host)).is_some_and(|mine| mine == *name) {
            return name.clone();
        }
    }
    let loaded = crate::mobs::id_of(uuid).and_then(|id| entities.iter().find(|e| e.id() == id && utils::kind(host, **e) == "minecraft:player"));
    if let Some(name) = loaded.and_then(|e| e.name(host)) {
        return name;
    }
    NAMES.with_borrow_mut(|n| {
        n.of.entry(uuid)
            .or_insert_with(|| {
                n.wanted.push(uuid);
                "Retrieving".to_owned()
            })
            .clone()
    })
}

impl Behaviour for EntityOwner {
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        NAMES.with_borrow_mut(|n| {
            n.of.clear();
            n.wanted.clear();
            // an answer that arrives after this is dropped, as Java's `isActive` check does
            n.asked.clear();
        });
    }

    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let wanted = NAMES.with_borrow_mut(|n| std::mem::take(&mut n.wanted));
        for uuid in wanted {
            let token = NAMES.with_borrow_mut(|n| {
                n.token += 1;
                n.asked.insert(n.token, uuid);
                n.token
            });
            let url = format!("https://sessionserver.mojang.com/session/minecraft/profile/{uuid:032x}");
            if host.http_get(&url, token).is_err() {
                response(token, &mod_api::HttpOutcome::Failed(mod_api::HttpFailure::Connection));
            }
        }
    }

    fn render_2d(&mut self, _: &Module, host: &dyn ClientHost, draw: &mut dyn DrawContext) {
        let Some(camera) = host.camera() else { return };
        let window = utils::window(host);
        let partial = camera.partial_tick;
        let entities = utils::entities(host);
        let me = utils::player_entity(host);
        let mut r = Renderer::new();
        for &e in &entities {
            let owner = match utils::kind(host, e).as_str() {
                "minecraft:wolf" | "minecraft:cat" | "minecraft:parrot" | "minecraft:nautilus" | "minecraft:zombie_nautilus" => {
                    crate::mobs::spawn(e.id()).and_then(|s| s.owner).map(|uuid| owner_name(host, &entities, uuid))
                }
                "minecraft:ender_pearl" => crate::mobs::spawn(e.id()).and_then(|s| {
                    // the player's own entity has no spawn packet
                    if let Some(p) = me.filter(|p| p.id() as i32 == s.data) {
                        p.name(host)
                    } else {
                        s.data_uuid.map(|uuid| owner_name(host, &entities, uuid))
                    }
                }),
                _ => None,
            };
            let Some(name) = owner else { continue };
            let (Some(at), Some(eye), Some(now)) = (utils::lerped_position(host, e, partial), e.eye_position(host), e.position(host)) else {
                continue;
            };
            let pos = [at[0], at[1] + (eye[1] - now[1]) + 0.75, at[2]];
            let Some((at, scale)) = nametag::to_2d(&camera, window, pos, self.scale.get(), true) else { continue };
            let text = Writer::begin_big(1.0);
            let (w, h) = (text.width(&name, false), text.height(false));
            let (x, y) = (-w / 2.0, -h);
            nametag::around(&mut r, at, scale, |r| {
                nametag::background(r, x, y, w, h, rgba(0, 0, 0, 75));
                text.render(r, &name, x, y, rgba(255, 255, 255, 255), false);
            });
        }
        r.finish(draw, host, crate::gui::gui_scale(host));
    }
}
