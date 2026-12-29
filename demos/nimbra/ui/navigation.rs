use crate::{Icon, Kbd};
use dioxus::prelude::*;
use std::collections::BTreeMap;

#[derive(Clone, PartialEq)]
pub struct TabItem {
    pub label: &'static str,
    pub icon: &'static str,
    pub content: Element,
}

#[component]
pub fn Tabs(id: String, label: String, items: Vec<TabItem>) -> Element {
    let mut selected = use_signal(|| 0usize);
    let mut triggers = use_signal(BTreeMap::<usize, std::rc::Rc<MountedData>>::new);
    let activate = use_callback(move |next: usize| {
        selected.set(next);
        if let Some(trigger) = triggers.peek().get(&next).cloned() {
            spawn(async move {
                if let Err(error) = trigger.set_focus(true).await {
                    eprintln!("Could not focus tab: {error}");
                }
            });
        }
    });
    let count = items.len();
    if count == 0 {
        return rsx! {};
    }
    let active = selected().min(count.saturating_sub(1));
    rsx! {
        div { class: "tabs",
            div { role: "tablist", aria_label: label,
                for (index, item) in items.iter().enumerate() {
                    button {
                        key: "{index}",
                        role: "tab",
                        r#type: "button",
                        id: "{id}-tab-{index}",
                        aria_controls: "{id}-panel-{index}",
                        aria_selected: active == index,
                        tabindex: if active == index { "0" } else { "-1" },
                        onmounted: move |event| {
                            triggers.write().insert(index, event.data());
                        },
                        onclick: move |_| activate.call(index),
                        onkeydown: move |event| {
                            let next = match event.key() {
                                Key::ArrowLeft if index == 0 => count - 1,
                                Key::ArrowLeft => index - 1,
                                Key::ArrowRight => (index + 1) % count,
                                Key::Home => 0,
                                Key::End => count - 1,
                                _ => return,
                            };
                            event.prevent_default();
                            activate.call(next);
                        },
                        Icon { name: item.icon }
                        "{item.label}"
                    }
                }
            }
            for (index, item) in items.into_iter().enumerate() {
                div {
                    key: "{index}",
                    role: "tabpanel",
                    id: "{id}-panel-{index}",
                    aria_labelledby: "{id}-tab-{index}",
                    hidden: active != index,
                    tabindex: "0",
                    {item.content}
                }
            }
        }
    }
}

#[component]
pub fn ButtonGroup(label: String, children: Element) -> Element {
    rsx! {
        div { class: "button-group", role: "group", aria_label: label, {children} }
    }
}

#[component]
pub fn AccordionItem(
    title: String,
    group: Option<String>,
    #[props(default)] expanded: bool,
    children: Element,
) -> Element {
    rsx! {
        details { class: "accordion-item", "name": group, open: expanded,
            summary {
                "{title}"
                Icon { name: "chevron-down" }
            }
            div { {children} }
        }
    }
}

#[component]
pub fn KeyChord(keys: Vec<&'static str>) -> Element {
    rsx! {
        span { class: "key-chord",
            for key in keys {
                Kbd { "{key}" }
            }
        }
    }
}

#[component]
pub fn Banner(
    title: String,
    icon: &'static str,
    #[props(default)] dismissible: bool,
    children: Element,
) -> Element {
    let mut dismissed = use_signal(|| false);
    if dismissed() {
        return rsx! {};
    }
    rsx! {
        div { class: "banner",
            Icon { name: icon, tone: crate::Tone::Purple }
            div {
                strong { "{title}" }
                div { {children} }
            }
            if dismissible {
                button {
                    r#type: "button",
                    aria_label: "Dismiss {title}",
                    onclick: move |_| dismissed.set(true),
                    Icon { name: "plus" }
                }
            }
        }
    }
}
