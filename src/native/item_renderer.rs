// Inside the module that resolves the registered entity renderers: ItemPhysics' renderer.
pub(in crate::game) fn item_physics() -> std::sync::Arc<horizon_client::game::native_entity_renderers::Resolved<dyn mod_api::EntityRenderer>> {
    static OURS: std::sync::LazyLock<std::sync::Arc<horizon_client::game::native_entity_renderers::Resolved<dyn mod_api::EntityRenderer>>> =
        std::sync::LazyLock::new(|| {
            let inner: std::sync::Arc<dyn mod_api::EntityRenderer> =
                std::sync::Arc::new(mod_meteor_client::modules::render::item_physics::Renderer);
            std::sync::Arc::new(horizon_client::game::native_entity_renderers::Resolved::new(inner))
        });
    OURS.clone()
}
