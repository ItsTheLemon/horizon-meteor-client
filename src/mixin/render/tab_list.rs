// BetterTab's `tablist-size` and `column-height`: Horizon's own `draw_tab_list` (LGPL-3.0) with the layout
// of `native/tab.rs`, only while they change the list.
fn meteor_tab_list(game: &mut Game<'_>, batch: &mut HudBatch) -> ::core::ops::ControlFlow<()> {
    use ::core::ops::ControlFlow;
    use horizon_client::tab_list::{self, TabInputs};
    let [column, size] = mod_meteor_client::tab::layout();
    let listed = game.remote.as_ref().map_or(0, |r| r.listed_player_count());
    if column == 0 || column == 20 && (size <= 80 || listed <= 80) {
        return ControlFlow::Continue(());
    }
    // Player heads and the player list both draw from the same skin
    // slots: a new frame, with what the last one drew.
    game.flush_skin_slots();
    let key = game.screen == crate::game::Screen::Playing && game.keys.held(Action::Playerlist);
    let count = game.remote.as_ref().map_or_else(
        || {
            1 + game
                .lan
                .as_ref()
                .map_or(0, |h| h.hub.guests.iter().filter(|g| g.placed).count())
        },
        |r| r.listed_player_count(),
    );
    let has_objective = game.score.board.display_objective(sb::SLOT_LIST).is_some();
    let shown = tab_list::visible(
        // `Hud.extractRenderState` draws the list inside `if (!isHidden)`.
        !game.ui.hide_gui,
        key,
        game.has_singleplayer_server(),
        count,
        has_objective,
    );
    let changed = game.tab_list.set_visible(shown);
    if !tab_players_needed(shown, changed) {
        // World skins still need download polling and atlas residency checks.
        game.update_remote_skins();
        game.publish_tab_object_skins();
        return ControlFlow::Break(());
    }
    let (mut players, online_mode, upside_down) = match game.remote_tab_players() {
        Some(remote) => remote,
        None => {
            // The integrated server: the local player, online mode, no ping.
            let uuid = game.level.player_uuid.map_or(0, |u| {
                u.iter()
                    .fold(0u128, |a, &w| (a << 32) | u128::from(w as u32))
            });
            let mut me = TabPlayer::new(uuid, PLAYER_NAME);
            me.game_mode = game.mode_id();
            me.skin = "entity/player/wide/steve".into();
            let guests = game.lan.as_ref().map_or(&[][..], |h| &h.hub.guests);
            let players = local_tab_players(me, guests);
            let upside_down = players
                .iter()
                .filter(|p| p.name == "Dinnerbone" || p.name == "Grumm")
                .map(|p| p.uuid)
                .collect();
            (players, true, upside_down)
        }
    };
    game.modded_tab_players(&mut players);
    if changed {
        // PlayerTabOverlay.setVisible: the names, said as the list comes up.
        game.say_system_now(&tab_list::narration(&players, &game.score.board));
    }
    if !shown {
        return ControlFlow::Break(());
    }
    // the faces of the players the list shows
    let faces: ::std::collections::HashSet<u128> =
        tab_list::ordered_players(&players, &game.score.board).iter().take(size as usize).map(|p| p.uuid).collect();
    for p in players.iter_mut().filter(|p| faces.contains(&p.uuid)) {
        p.skin = game.face_skin(p.uuid, &p.skin);
    }
    let mut latency_width = tab_list::LATENCY_WIDTH;
    game.native_tab_list_latency_width(&mut latency_width);
    let board = &game.score.board;
    let objective = board.display_objective(sb::SLOT_LIST);
    let up = |id: u128| upside_down.contains(&id);
    let marked = horizon_hooks::engine::player_mark;

    let inputs = TabInputs {
        players: &players,
        board,
        objective,
        screen_width: batch.width as i32,
        online_mode,
        gui_ticks: game.visual_ticks() as i64,
        // Horizon has no "chat background only" option: vanilla's default (on).
        background: tab_list::row_background(
            true,
            f64::from(game.settings.text_background_opacity),
        ),
        upside_down: &up,
        mark: &marked,
    };
    crate::game::remote::meteor_tab::draw(game, batch, &inputs, latency_width);
    ControlFlow::Break(())
}
