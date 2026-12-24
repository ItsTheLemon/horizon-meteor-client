//! `systems.modules.render.Breadcrumbs`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, rgba};
use crate::settings::{Setting, Settings, color, double, int};
use mod_api::{ClientHost, DimensionKey};
use std::collections::VecDeque;

struct Breadcrumbs {
    color: Setting<Color>,
    max_sections: Setting<i32>,
    length: Setting<f64>,
    sections: VecDeque<([f64; 3], [f64; 3])>,
    start: [f64; 3],
    dimension: Option<DimensionKey>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "breadcrumbs", "Displays a trail behind where you have walked."),
        Breadcrumbs::new,
    );
}

fn position(host: &dyn ClientHost) -> Option<[f64; 3]> {
    crate::utils::me(host)?.position(host)
}

fn dimension(host: &dyn ClientHost) -> Option<DimensionKey> {
    Some(host.client_session().client_level()?.dimension())
}

impl Breadcrumbs {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        Breadcrumbs {
            color: g.add(color("color", "The color of the Breadcrumbs trail.", rgba(225, 25, 25, 255))),
            max_sections: g.add(int("max-sections", "The maximum number of sections.", 1000).min(1).slider(1, 5000)),
            length: g.add(double("section-length", "The section length in blocks.", 0.5).min(0).slider_max(1)),
            sections: VecDeque::new(),
            start: [0.0; 3],
            dimension: None,
        }
    }
}

impl Behaviour for Breadcrumbs {
    fn on_activate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.start = position(host).unwrap_or_default();
        self.dimension = dimension(host);
    }

    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.sections.clear();
    }

    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let Some(p) = position(host) else { return };
        let now = dimension(host);
        if self.dimension != now {
            self.sections.clear();
        }
        let length = self.length.get();
        if (0..3).any(|i| (p[i] - self.start[i]).abs() >= length) {
            if self.sections.len() >= self.max_sections.get() as usize {
                self.sections.pop_front();
            }
            self.sections.push_back((self.start, p));
            self.start = p;
        }
        self.dimension = now;
    }

    fn render_3d(&mut self, _: &Module, _: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let mut r = Renderer3D::default();
        let color = self.color.get();
        // one strip: each section's end joins the last one
        let mut last: Option<[f64; 3]> = None;
        for (a, b) in &self.sections {
            r.line(last.unwrap_or(*a), *b, color);
            last = Some(*b);
        }
        r.flush(&mut *event.draw);
    }
}
