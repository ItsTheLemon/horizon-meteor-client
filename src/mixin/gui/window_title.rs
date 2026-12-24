// `MinecraftMixin.setTitle`: Config's custom window title.
fn meteor_window_title() -> ::core::ops::ControlFlow<String> {
    match mod_meteor_client::title_screen::window_title() {
        Some(title) => ::core::ops::ControlFlow::Break(title),
        None => ::core::ops::ControlFlow::Continue(()),
    }
}
