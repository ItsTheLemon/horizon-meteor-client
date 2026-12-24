//! `utils.render.NametagUtils`: coordinates are window pixels around a projected point, scaled by
//! the nametag's own scale.
use super::render::Renderer;
use super::theme::Col;
use mod_api::client::hud_layout::PoseOp;
use mod_api::{Camera, ClientHost};

/// `NametagUtils.to2D`: the window point (top left origin) and the scale, or None behind the camera.
pub fn to_2d(camera: &Camera, window: [f64; 2], pos: [f64; 3], scale: f64, distance_scaling: bool) -> Option<([f64; 2], f64)> {
    let [x, y, w] = crate::utils::to_screen(camera, window, pos);
    if w <= 0.0 || !x.is_finite() || !y.is_finite() {
        return None;
    }
    let mut scale = scale * crate::modules::render::zoom::current_scaling();
    if distance_scaling {
        let distance = crate::utils::squared_distance(camera.position, pos).sqrt();
        scale *= (1.0 - distance * 0.01).max(0.5);
    }
    Some(([x, y], scale))
}

/// `NametagUtils.begin`/`end` around `draw`, which works in pixels around `at`.
pub fn around(r: &mut Renderer, at: [f64; 2], scale: f64, draw: impl FnOnce(&mut Renderer)) {
    r.push(vec![PoseOp::Translate(at[0] as f32, at[1] as f32), PoseOp::Scale(scale as f32, scale as f32)]);
    draw(r);
    r.pop();
}

/// The dark box behind a nametag (`drawBg`).
pub fn background(r: &mut Renderer, x: f64, y: f64, w: f64, h: f64, color: Col) {
    r.quad(x - 1.0, y - 1.0, w + 2.0, h + 2.0, color);
}

/// The window's size, for `to_2d`.
pub fn window(host: &dyn ClientHost) -> [f64; 2] {
    crate::utils::window(host)
}
