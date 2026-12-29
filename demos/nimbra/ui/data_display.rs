use crate::Icon;
use dioxus::prelude::*;

#[component]
pub fn Table(label: String, headers: Element, children: Element) -> Element {
    rsx! {
        div {
            class: "table-scroll",
            tabindex: "0",
            role: "region",
            aria_label: "{label}",
            table { class: "data-table", aria_label: label,
                thead {
                    tr { {headers} }
                }
                tbody { {children} }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum SortDirection {
    Ascending,
    Descending,
}

#[component]
pub fn SortHeader(
    label: String,
    direction: Option<SortDirection>,
    onchange: EventHandler<SortDirection>,
) -> Element {
    use SortDirection::{Ascending, Descending};
    let (sort, icon, next) = match direction {
        Some(Ascending) => ("ascending", "chevron-up", Descending),
        Some(Descending) => ("descending", "chevron-down", Ascending),
        None => ("none", "chevron-up", Ascending),
    };
    rsx! {
        th { scope: "col", aria_sort: sort,
            button { r#type: "button", onclick: move |_| onchange.call(next),
                "{label}"
                Icon { name: icon }
            }
        }
    }
}

#[component]
pub fn ToggleButton(
    label: String,
    icon: &'static str,
    pressed: bool,
    #[props(default)] disabled: bool,
    onchange: EventHandler<bool>,
) -> Element {
    rsx! {
        button {
            class: "toggle-button",
            r#type: "button",
            aria_label: label,
            aria_pressed: pressed,
            disabled,
            onclick: move |_| onchange.call(!pressed),
            Icon { name: icon }
        }
    }
}

#[component]
pub fn Status(label: String, tone: crate::Tone) -> Element {
    let tint = tone.class();
    rsx! {
        span { class: "status",
            span { class: "status-dot {tint}", aria_hidden: "true" }
            "{label}"
        }
    }
}

#[component]
pub fn DescriptionList(items: Vec<(String, String)>) -> Element {
    rsx! {
        dl { class: "descriptions",
            for (term, description) in items {
                dt { "{term}" }
                dd { "{description}" }
            }
        }
    }
}

async fn set_dialog_open(id: String, open: bool) -> Result<(), document::EvalError> {
    // WebKit can leave pointer focus on the scroll container. Focus the invoker
    // before showModal so native Escape and close both restore the same button.
    let command = document::eval(
        r#"
        const [id, open] = await dioxus.recv();
        const dialog = document.getElementById(id);
        if (open) {
            document.getElementById(id + "-trigger").focus({preventScroll: true});
            dialog.showModal();
        } else {
            dialog.close();
        }
        return null;
        "#,
    );
    command.send((id, open))?;
    command.join().await
}

fn dialog_action(id: String, open: bool, mut error: Signal<bool>) -> impl FnMut(MouseEvent) {
    move |_| {
        let id = id.clone();
        spawn(async move {
            match set_dialog_open(id, open).await {
                Ok(()) => error.set(false),
                Err(reason) => {
                    eprintln!("Dialog command failed: {reason}");
                    error.set(true);
                }
            }
        });
    }
}

#[component]
pub fn DialogTrigger(id: String, children: Element) -> Element {
    let error = use_signal(|| false);
    rsx! {
        button {
            class: "dialog-trigger",
            id: "{id}-trigger",
            r#type: "button",
            aria_haspopup: "dialog",
            aria_controls: "{id}",
            onclick: dialog_action(id.clone(), true, error),
            {children}
        }
        if error() {
            span { role: "alert", "Could not update the dialog." }
        }
    }
}

#[component]
pub fn Dialog(id: String, title: String, children: Element) -> Element {
    let error = use_signal(|| false);
    rsx! {
        dialog { class: "modal", id: "{id}", aria_labelledby: "{id}-title",
            h2 { id: "{id}-title", "{title}" }
            {children}
            if error() {
                span { role: "alert", "Could not close the dialog. Press Escape." }
            }
            button {
                class: "action secondary",
                r#type: "button",
                onclick: dialog_action(id.clone(), false, error),
                "Close"
            }
        }
    }
}
