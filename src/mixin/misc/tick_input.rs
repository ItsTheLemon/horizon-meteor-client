// `MinecraftMixin.afterHandleInputEvents`: with frame input the tick digs on as the last frame's
// `handleKeybinds` said. Clicks no frame has taken yet are taken by the tick itself.
fn meteor_tick_input(value: (bool, bool)) -> (bool, bool) {
    (crate::game::remote::meteor_misc::tick_breaking().unwrap_or(value.0), value.1)
}
