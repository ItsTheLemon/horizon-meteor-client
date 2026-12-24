// `SplashManagerMixin.onApply`
fn meteor_splash(value: &str) -> &str {
    mod_meteor_client::title_screen::splash().unwrap_or(value)
}
