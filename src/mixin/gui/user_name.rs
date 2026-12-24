// `minecraft.getUser().getName()` for the multiplayer screen and NameProtect: the name only.
fn meteor_user_name() {
    thread_local! {
        /// The generated name an offline player joins with.
        static OFFLINE: std::cell::OnceCell<String> = const { std::cell::OnceCell::new() };
    }
    if let Some(user) = horizon_client::auth::current() {
        return mod_meteor_client::gui::multiplayer::note_user(&user.name);
    }
    OFFLINE.with(|name| {
        mod_meteor_client::gui::multiplayer::note_user(name.get_or_init(|| {
            horizon_client::offline_name::kept(&horizon_client::logging::player_dir()).unwrap_or_else(|| "Player".to_owned())
        }));
    });
}
