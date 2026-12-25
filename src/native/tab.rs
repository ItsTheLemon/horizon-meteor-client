// The player list with BetterTab's column height and number of players: a support module compiled inside
// the game's `game::remote` module (horizon-mod.toml, [[native.module]] "meteor_tab"). The layout is
// Horizon's own (`horizon-client-render/src/tab_list.rs`, LGPL-3.0) with those two numbers in place of
// 20 and 80.
use super::*;
use horizon_client::hud::HudBatch;
use horizon_client::hud_layout::{Blend, GuiDraw, paint};
use horizon_client::scoreboard::{NumberFormat, RenderType, Scoreboard};
use horizon_client::tab_list::{self, LATENCY_WIDTH, MAX_LATENCY_WIDTH, SPECTATOR, TabInputs, TabPlayer};
use horizon_client::text::Text;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;

const WHITE: u32 = 0xFFFF_FFFF;

/// `String.compareTo`: UTF-16 code unit order.
fn compare_utf16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}
/// `String.compareToIgnoreCase` (per code point: upper then lower case).
fn compare_ignore_case(a: &str, b: &str) -> Ordering {
    fn simple(c: char, upper: bool) -> char {
        let pair = if upper {
            let mut it = c.to_uppercase();
            (it.next(), it.next())
        } else {
            let mut it = c.to_lowercase();
            (it.next(), it.next())
        };
        match pair {
            (Some(m), None) => m,
            _ => c,
        }
    }
    let (mut x, mut y) = (a.chars(), b.chars());
    loop {
        match (x.next(), y.next()) {
            (Some(c1), Some(c2)) => {
                if c1 != c2 {
                    let (u1, u2) = (simple(c1, true), simple(c2, true));
                    if u1 != u2 {
                        let (l1, l2) = (simple(u1, false), simple(u2, false));
                        if l1 != l2 {
                            return l1.cmp(&l2);
                        }
                    }
                }
            }
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
        }
    }
}

/// `tab_list::sorted_players`' order, with every player.
pub fn ordered_players<'a>(players: &'a [TabPlayer], board: &Scoreboard) -> Vec<&'a TabPlayer> {
    let mut out: Vec<_> = players
        .iter()
        .map(|p| {
            (
                p,
                board.players_team(&p.name).map_or("", |t| t.name.as_str()),
            )
        })
        .collect();
    out.sort_by(|(a, team_a), (b, team_b)| {
        a.list_order
            .wrapping_neg()
            .cmp(&b.list_order.wrapping_neg())
            .then_with(|| (a.game_mode == SPECTATOR).cmp(&(b.game_mode == SPECTATOR)))
            .then_with(|| compare_utf16(team_a, team_b))
            .then_with(|| compare_ignore_case(&a.name, &b.name))
    });
    out.into_iter().map(|(p, _)| p).collect()
}

/// `PlayerTabOverlay.HealthState`
struct Health {
    last: i32,
    displayed: i32,
    updated: i64,
    blink_until: i64,
}

thread_local! {
    static HEALTH: RefCell<HashMap<u128, Health>> = RefCell::new(HashMap::new());
}

/// `extractRenderState`
pub fn draw(game: &Game<'_>, batch: &mut HudBatch, i: &TabInputs<'_>, latency_width: i32) {
    let [column, size] = mod_meteor_client::tab::layout().map(|n| n as i32);
    let atlas = &game.gui.atlas;
    let font = &atlas.font;
    let width = |t: &Text| font.width_text(t) as i32;
    let mut players = ordered_players(i.players, i.board);
    players.truncate(size as usize);
    let count = players.len() as i32;
    let (mut rows, mut cols) = (count, 1);
    while rows > column {
        cols += 1;
        rows = (count + cols - 1) / cols;
    }
    let hearts = i.objective.is_some_and(|o| o.render_type == RenderType::Hearts);
    let spacer = font.width(" ") as i32;
    let (mut max_name, mut max_score) = (0, 0);
    let mut entries = Vec::with_capacity(players.len());
    for p in &players {
        let name = tab_list::name_for_display(p, i.board).resolve_legacy();
        max_name = max_name.max(width(&name));
        let score = i.objective.and_then(|o| i.board.score(&p.name, &o.name));
        let mut formatted = None;
        if let (Some(objective), Some(s), false) = (i.objective, score, hearts) {
            let default = objective.format_or_default(NumberFormat::player_list_default());
            let text = s.number_format.as_ref().unwrap_or(&default).format(s.value).resolve_legacy();
            let w = width(&text);
            if w > 0 {
                max_score = max_score.max(spacer + w);
            }
            formatted = Some((text, w));
        }
        entries.push((name, score.map_or(0, |s| s.value), formatted));
    }
    let score_width = if hearts { 90 } else { max_score };
    let sw = i.screen_width;
    let head = if i.online_mode { 9 } else { 0 };
    let max_slot = sw.saturating_sub(50) / cols;
    let content = head + max_name + score_width;
    let latency_width = latency_width.clamp(LATENCY_WIDTH, MAX_LATENCY_WIDTH).min(max_slot.saturating_sub(content).max(LATENCY_WIDTH));
    let slot = content.saturating_add(latency_width).min(max_slot);
    let total = slot * cols + (cols - 1) * 5;
    let left = sw / 2 - total / 2;
    let split = |t: &Option<Text>| -> Vec<Text> {
        t.as_ref().map_or_else(Vec::new, |t| {
            font.split_lines(&t.resolve_legacy(), (sw - 50) as f32).into_iter().map(|(line, _)| line).collect()
        })
    };
    let (header, footer) = (split(&game.tab_list.header), split(&game.tab_list.footer));
    let max_line = header.iter().chain(&footer).map(&width).fold(total, i32::max);
    let band = |y0: i32, y1: i32| fill(sw / 2 - max_line / 2 - 1, y0, sw / 2 + max_line / 2 + 1, y1, 0x8000_0000);
    let centred = |line: &Text, y: i32| text(line.clone(), sw / 2 - width(line) / 2, y, WHITE);
    let mut out = Vec::new();
    let mut y = 10;
    if !header.is_empty() {
        out.push(band(y - 1, y + header.len() as i32 * 9));
        for line in &header {
            out.push(centred(line, y));
            y += 9;
        }
        y += 1;
    }
    out.push(band(y - 1, y + rows * 9));
    HEALTH.with_borrow_mut(|h| h.retain(|id, _| hearts && players.iter().any(|p| p.uuid == *id)));
    for (n, (p, (name, score, formatted))) in players.iter().zip(entries).enumerate() {
        let (col, row) = (n as i32 / rows, n as i32 % rows);
        let mut x = left + col * (slot + 5);
        let y = y + row * 9;
        let right = x + slot;
        out.push(fill(x, y, right, y + 8, i.background));
        if i.online_mode {
            tab_list::face(&mut out, &p.skin, x, y, 8, p.show_hat, (i.upside_down)(p.uuid), WHITE);
            x += 9;
        }
        let spectator = p.game_mode == SPECTATOR;
        out.push(text(name, x, y, if spectator { 0x90FF_FFFF } else { WHITE }));
        let from = x + max_name + 1;
        if !spectator && score_width > 5 {
            if hearts {
                draw_hearts(&mut out, y, from, from + score_width, p.uuid, score, i.gui_ticks, &width);
            } else if let Some((value, w)) = formatted {
                out.push(text(value, from + score_width - w, y, WHITE));
            }
        }
        // a mod may draw the latency itself, in the room beside the name and the score
        paint(batch, atlas, &out);
        out.clear();
        let content_right = x + max_name + if score_width > 5 { score_width + 2 } else { 1 };
        let bounds = [(right - latency_width).max(content_right).min(right), y, right, y + 8];
        let mark = batch.vertices.len();
        let mut canceled = false;
        game.native_tab_list_latency_draw(p.uuid, &p.name, p.latency, bounds, batch, &mut canceled);
        if batch.vertices.len() != mark {
            let [x0, y0, x1, y1] = bounds.map(|n| n as f32);
            batch.clip_since(mark, x0, y0, x1, y1);
        }
        if !canceled {
            out.push(sprite(tab_list::ping_sprite(p.latency), right - 11, y, 10, 8));
        }
    }
    if !footer.is_empty() {
        y += rows * 9 + 1;
        out.push(band(y - 1, y + footer.len() as i32 * 9));
        for line in &footer {
            out.push(centred(line, y));
            y += 9;
        }
    }
    paint(batch, atlas, &out);
}

fn fill(x0: i32, y0: i32, x1: i32, y1: i32, color: u32) -> GuiDraw {
    GuiDraw::Fill { x0, y0, x1, y1, color }
}
fn text(text: Text, x: i32, y: i32, color: u32) -> GuiDraw {
    GuiDraw::Text { text, x, y, color, shadow: true }
}
fn sprite(name: &'static str, x: i32, y: i32, w: i32, h: i32) -> GuiDraw {
    GuiDraw::Sprite { sprite: name.into(), x, y, w, h, region: None, color: WHITE, blend: Blend::Textured }
}

/// `extractTablistHearts`
fn draw_hearts(out: &mut Vec<GuiDraw>, y: i32, left: i32, right: i32, id: u128, score: i32, tick: i64, width: &dyn Fn(&Text) -> i32) {
    let (displayed, blink) = HEALTH.with_borrow_mut(|all| {
        let h = all.entry(id).or_insert(Health { last: score, displayed: score, updated: 0, blink_until: 0 });
        if score != h.last {
            h.blink_until = tick + if score < h.last { 20 } else { 10 };
            h.last = score;
            h.updated = tick;
        }
        if tick - h.updated > 20 {
            h.displayed = score;
        }
        (h.displayed, h.blink_until > tick && (h.blink_until - tick) % 6 >= 3)
    });
    let full = -((-score.max(displayed)).div_euclid(2));
    let shown = score.max(displayed.max(20)) / 2;
    if full <= 0 {
        return;
    }
    let step = ((right - left - 4) as f32 / shown as f32).min(9.0).floor() as i32;
    if step <= 3 {
        let part = (score as f32 / 20.0).clamp(0.0, 1.0);
        let color = 0xFF00_0000 | (((1.0 - part) * 255.0) as u32) << 16 | ((part * 255.0) as u32) << 8;
        let hearts = Text::literal(format!("{:?}", score as f32 / 2.0));
        let hp = Text::translate("multiplayer.player.list.hp", &[hearts.clone()]);
        let label = if right - width(&hp) >= left { hp } else { hearts };
        let w = width(&label);
        out.push(text(label, (right + left - w) / 2, y, color));
        return;
    }
    let heart = |name, n: i32| sprite(name, left + n * step, y, 9, 9);
    let container = if blink { "hud/heart/container_blinking" } else { "hud/heart/container" };
    out.extend((full..shown).map(|n| heart(container, n)));
    for n in 0..full {
        out.push(heart(container, n));
        let half = n * 2 + 1;
        if blink && half <= displayed {
            out.push(heart(if half < displayed { "hud/heart/full_blinking" } else { "hud/heart/half_blinking" }, n));
        }
        if half <= score {
            out.push(heart(
                match (half < score, n >= 10) {
                    (true, true) => "hud/heart/absorbing_full_blinking",
                    (true, false) => "hud/heart/full",
                    (false, true) => "hud/heart/absorbing_half_blinking",
                    (false, false) => "hud/heart/half",
                },
                n,
            ));
        }
    }
}
