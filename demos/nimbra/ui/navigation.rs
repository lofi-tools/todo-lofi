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

#[component]
pub fn Tooltip(label: String, icon: &'static str, onclick: EventHandler<MouseEvent>) -> Element {
    let mut dismissed = use_signal(|| false);
    rsx! {
        span {
            class: "tooltip",
            onmouseenter: move |_| dismissed.set(false),
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    dismissed.set(true);
                }
            },
            button {
                r#type: "button",
                class: "action ghost",
                aria_label: "{label}",
                onfocus: move |_| dismissed.set(false),
                onclick: move |event| {
                    dismissed.set(true);
                    onclick.call(event);
                },
                Icon { name: icon }
            }
            if !dismissed() {
                span { role: "tooltip", "{label}" }
            }
        }
    }
}

#[component]
pub fn Popover(id: String, label: String, icon: &'static str, children: Element) -> Element {
    rsx! {
        FloatingPanel {
            id,
            label,
            icon,
            menu: false,
            {children}
        }
    }
}

#[component]
pub fn ActionMenu(id: String, label: String, children: Element) -> Element {
    rsx! {
        FloatingPanel {
            id,
            label,
            icon: "chevron-down",
            menu: true,
            {children}
        }
    }
}

#[component]
pub fn MenuItem(label: String, icon: &'static str, onclick: EventHandler<MouseEvent>) -> Element {
    rsx! {
        button {
            r#type: "button",
            role: "menuitem",
            tabindex: "-1",
            onclick,
            Icon { name: icon }
            "{label}"
        }
    }
}

#[component]
fn FloatingPanel(
    id: String,
    label: String,
    icon: &'static str,
    menu: bool,
    children: Element,
) -> Element {
    let role = if menu { "menu" } else { "dialog" };
    let mut failed = use_signal(|| false);
    let panel_id = id.clone();
    rsx! {
        button {
            r#type: "button",
            class: "action",
            id: "{id}-trigger",
            aria_haspopup: role,
            "popovertarget": "{id}",
            "{label}"
            Icon { name: icon }
        }
        div {
            id: "{id}",
            class: "floating-panel",
            role,
            aria_label: "{label}",
            "popover": "auto",
            onmounted: move |_| {
                let id = panel_id.clone();
                async move {
                    if let Err(error) = bind_panel(id).await {
                        eprintln!("Could not position popover: {error}");
                        failed.set(true);
                    }
                }
            },
            if !menu {
                div { class: "floating-heading",
                    strong { "{label}" }
                    button {
                        r#type: "button",
                        aria_label: "Close {label}",
                        "popovertarget": "{id}",
                        "popovertargetaction": "hide",
                        Icon { name: "plus" }
                    }
                }
            }
            {children}
        }
        if failed() {
            span { role: "alert", "Could not initialize {label}." }
        }
    }
}

async fn bind_panel(id: String) -> Result<(), document::EvalError> {
    let command = document::eval(include_str!("popover.js"));
    command.send(id)?;
    command.join().await
}
