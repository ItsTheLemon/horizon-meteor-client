// `ScreenMixin.onDefaultHandleClickEvent`: a click on one of Meteor's own texts runs its command.
fn meteor_click(command: &str) -> ::core::ops::ControlFlow<()> {
    if mod_meteor_client::commands::clicked(command) {
        ::core::ops::ControlFlow::Break(())
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
