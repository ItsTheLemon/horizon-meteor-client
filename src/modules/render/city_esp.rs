//! `systems.modules.render.CityESP`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, ShapeMode, rgba};
use crate::settings::{Setting, Settings, color};
use mod_api::{ClientHost, GameMode};

struct CityEsp {
    mode: Setting<ShapeMode>,
    side: Setting<Color>,
    line: Setting<Color>,
    target: Option<[i32; 3]>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "city-esp", "Displays blocks that can be broken in order to city another player."),
        |s: &Settings| {
            let g = s.group("Render");
            CityEsp {
                mode: g.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both)),
                side: g.add(color("side-color", "The side color of the rendering.", rgba(225, 0, 0, 75))),
                line: g.add(color("line-color", "The line color of the rendering.", rgba(225, 0, 0, 255))),
                target: None,
            }
        },
    );
}

fn distance_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

/// `TargetUtils.getPlayerTarget` (lowest distance) then `EntityUtils.getCityBlock`.
fn find(host: &dyn ClientHost) -> Option<[i32; 3]> {
    let me = crate::utils::me(host)?;
    let p = me.position(host)?;
    // blockInteractionRange() + 2
    let range = 4.5 + 2.0;
    let level = host.client_session().client_level()?;
    let tab = host.client_session().client_tab_list().map(|t| t.entries).unwrap_or_default();
    let survival = |name: &str| tab.iter().any(|e| e.name == name && e.game_mode == GameMode::Survival);
    let target = level
        .entities_in(host, p.map(|c| c - range - 1.0), p.map(|c| c + range + 1.0))
        .unwrap_or_default()
        .into_iter()
        .filter(|e| *e != me && crate::utils::kind(host, *e) == "minecraft:player")
        .filter(|e| crate::mobs::health(host, *e).is_some_and(|h| h > 0.0))
        .filter(|e| !crate::utils::is_friend(host, *e))
        .filter(|e| e.name(host).is_some_and(|n| survival(&n)))
        .filter_map(|e| Some((e.position(host)?, e)))
        .map(|(at, _)| (distance_sq(at, p), at))
        .filter(|(d, _)| *d <= range * range)
        .min_by(|a, b| a.0.total_cmp(&b.0))?
        .1;
    let base = target.map(|c| c.floor() as i32);
    let mut best = 36.0;
    let mut found = None;
    for [dx, dz] in [[0, 1], [-1, 0], [0, -1], [1, 0]] {
        let pos = [base[0] + dx, base[1], base[2] + dz];
        let Some(block) = level.block(host, pos) else { continue };
        if !matches!(
            block.id(host).as_str(),
            "minecraft:obsidian" | "minecraft:netherite_block" | "minecraft:crying_obsidian" | "minecraft:respawn_anchor"
                | "minecraft:ancient_debris"
        ) {
            continue;
        }
        let d = distance_sq(p, pos.map(|c| f64::from(c) + 0.5));
        if d < best {
            best = d;
            found = Some(pos);
        }
    }
    found
}

impl Behaviour for CityEsp {
    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.target = find(host);
    }

    fn render_3d(&mut self, _: &Module, _: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let Some(t) = self.target else { return };
        let mut r = Renderer3D::default();
        r.block(t, self.side.get(), self.line.get(), self.mode.get(), 0);
        r.flush(&mut *event.draw);
    }
}
