//! `utils.render.prompts`: `YesNoPrompt` and `OkPrompt`.
use super::controls::{button, checkbox, label, separator};
use super::settings_ui::window_page;
use super::widget::*;
use mod_api::ClientHost;
use std::cell::Cell as Value;
use std::rc::Rc;

pub struct Prompt {
    title: String,
    messages: Vec<String>,
    id: Option<&'static str>,
    ask_again: bool,
}

type Action = Rc<dyn Fn(&mut dyn ClientHost)>;

impl Prompt {
    pub fn new(title: &str) -> Self {
        Prompt { title: title.to_owned(), messages: Vec::new(), id: None, ask_again: true }
    }
    pub fn message(mut self, text: impl Into<String>) -> Self {
        self.messages.push(text.into());
        self
    }
    /// What "Don't show this again." remembers.
    pub fn id(mut self, id: &'static str) -> Self {
        self.id = Some(id);
        self
    }
    /// `dontShowAgainCheckboxVisible(false)`
    pub fn always(mut self) -> Self {
        self.ask_again = false;
        self
    }
    /// `YesNoPrompt`: `false` when the user asked not to see it again.
    pub fn yes_no(
        self,
        host: &mut dyn ClientHost,
        yes: impl Fn(&mut dyn ClientHost) + 'static,
        no: impl Fn(&mut dyn ClientHost) + 'static,
    ) -> bool {
        self.show(host, vec![("Yes", Rc::new(yes)), ("No", Rc::new(no))])
    }
    /// `OkPrompt`
    pub fn ok(self, host: &mut dyn ClientHost) -> bool {
        self.show(host, vec![("Ok", Rc::new(|_: &mut dyn ClientHost| {}))])
    }
    fn show(self, host: &mut dyn ClientHost, buttons: Vec<(&'static str, Action)>) -> bool {
        let config = crate::systems::config::get();
        if self.id.is_some_and(|id| config.dont_show_again_prompts.borrow().iter().any(|p| p == id)) {
            return false;
        }
        let checked = Rc::new(Value::new(false));
        super::open(host, window_page(self.title.clone(), move |_, _, view| {
            for line in &self.messages {
                view.add(label(line.as_str())).expand_x();
            }
            view.add(separator("")).expand_x();
            if self.ask_again {
                let mut list = HList::default();
                let (get, set) = (checked.clone(), checked.clone());
                list.add(checkbox(move || get.get(), move |_, v| set.set(v)));
                list.add(label("Don't show this again.")).expand_x();
                view.add(list).expand_x();
            }
            let mut list = HList::default();
            for (name, action) in &buttons {
                let (action, checked, id) = (action.clone(), checked.clone(), self.id);
                list.add(button(*name, move |cx, _| {
                    if let Some(id) = id.filter(|_| checked.get()) {
                        crate::systems::config::get().dont_show_again_prompts.borrow_mut().push(id.to_owned());
                    }
                    let action = action.clone();
                    cx.later(move |host| {
                        action(host);
                        super::back(host);
                    });
                }))
                .expand_x();
            }
            view.add(list).expand_x();
        }));
        true
    }
}

/// `ConfigScreen`'s look at the command prefix when it closes.
pub fn check_prefix(host: &mut dyn ClientHost) {
    let prefix = crate::systems::config::get().prefix.get();
    let prompt = if prefix.trim().is_empty() {
        Prompt::new("Empty command prefix")
            .message("You have set your command prefix to nothing.")
            .message("This WILL prevent you from sending chat messages.")
            .message("Do you want to reset your prefix back to '.'?")
            .id("empty-command-prefix")
    } else if prefix == "/" {
        Prompt::new("Potential prefix conflict")
            .message("You have set your command prefix to '/', which is used by minecraft.")
            .message("This can cause conflict issues between meteor and minecraft commands.")
            .message("Do you want to reset your prefix to '.'?")
            .id("minecraft-prefix-conflict")
    } else if prefix.encode_utf16().count() > 7 {
        Prompt::new("Long command prefix")
            .message("You have set your command prefix to a very long string.")
            .message(format!(
                "This means that in order to execute any command, you will need to type {prefix} followed by the command you want to run."
            ))
            .message("Do you want to reset your prefix back to '.'?")
            .id("long-command-prefix")
    } else {
        return;
    };
    prompt.yes_no(
        host,
        |_| {
            crate::systems::config::get().prefix.set(".".to_owned());
        },
        |_| {},
    );
}
