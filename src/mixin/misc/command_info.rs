// `CommandSuggestionsMixin.onRefresh`: text behind Meteor's prefix is parsed and completed with Meteor's dispatcher.
fn meteor_command_info(screen: &mut ChatScreen, m: &Measure, c: &Commands<'_>) -> ::core::ops::ControlFlow<()> {
    use ::core::ops::ControlFlow;
    let command = screen.input.value.clone();
    let prefix = mod_meteor_client::commands::prefix();
    if screen.layout.commands_only || prefix.is_empty() || !command.starts_with(prefix.as_str()) {
        return ControlFlow::Continue(());
    }
    let Some(tree) = mod_meteor_client::commands::tree() else {
        return ControlFlow::Continue(());
    };
    let Some(tree) = tree.downcast_ref::<crate::command::Dispatcher>() else {
        return ControlFlow::Continue(());
    };
    // the head of `updateCommandInfo`
    if screen.parse.as_ref().is_some_and(|p| p.input != command) {
        screen.parse = None;
    }
    if !screen.keep_suggestions {
        screen.input.suggestion = None;
        screen.suggestions = None;
    }
    screen.usage.clear();
    screen.chat_query = ChatQuery::Closed;
    if screen.parse.is_none() {
        let mut parse = tree.parse_at(&command, prefix.len(), c.registries);
        for (_, e) in &mut parse.errors {
            // Meteor's own exceptions carry no context
            if e.key.is_empty() && !e.literal_incorrect {
                e.input = None;
            }
        }
        screen.parse = Some(parse);
    }
    let cursor = screen.input.cursor;
    if cursor >= prefix.chars().count() && (screen.suggestions.is_none() || !screen.keep_suggestions) {
        let at = byte_at(&command, cursor);
        if let Some(parse) = screen.parse.as_ref() {
            let context = parse.context.last_child();
            let typed = context.args.iter().filter_map(|a| Some((a.name.clone(), command.get(a.range.0..a.range.1)?.to_owned())));
            mod_meteor_client::commands::set_typed(typed.collect());
            let (range, list, _) = tree.client_suggestions_asking(parse, at, c.registries);
            screen.awaiting = None;
            screen.pending = Some((range.0, list));
        }
        let own = Commands { dispatcher: tree, registries: c.registries };
        screen.update_usage_info(m, &own);
    }
    ControlFlow::Break(())
}
