//! `systems.modules.render.ItemHighlight`: behind the stacks of open containers.
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, argb, rgba};
use crate::settings::{ListOf, Setting, Settings, color, list};
use mod_api::{ClientHost, DrawContext};

struct ItemHighlight {
    items: Setting<Vec<String>>,
    color: Setting<Color>,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "item-highlight", "Highlights selected items when in guis"), |s: &Settings| {
        let g = s.default_group();
        ItemHighlight {
            items: g.add(list(ListOf::Item, "items", "Items to highlight.", &[])),
            color: g.add(color("color", "The color to highlight the items with.", rgba(225, 25, 255, 50))),
        }
    });
}

impl Behaviour for ItemHighlight {
    fn item_icon(&mut self, _: &Module, host: &dyn ClientHost, item: mod_api::ItemKey, at: [f32; 2], draw: &mut dyn DrawContext) {
        // the hotbar is not a container screen
        if crate::screen_id(host).is_some() && self.items.with(|l| {
            l.iter().any(|i| mod_api::Identifier::parse(i).ok().and_then(|id| host.item_key(&id)) == Some(item))
        }) {
            draw.fill([at[0], at[1], 16.0, 16.0], argb(self.color.get()));
        }
    }
}
