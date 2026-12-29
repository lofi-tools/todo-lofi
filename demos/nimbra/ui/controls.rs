use dioxus::prelude::*;

#[derive(Clone, Copy, Default, PartialEq)]
pub enum ButtonVariant {
    Primary,
    #[default]
    Secondary,
    Ghost,
    Danger,
}

#[component]
pub fn Button(
    #[props(default)] variant: ButtonVariant,
    #[props(default)] disabled: bool,
    onclick: EventHandler<MouseEvent>,
    children: Element,
) -> Element {
    let style = match variant {
        ButtonVariant::Primary => "primary",
        ButtonVariant::Secondary => "secondary",
        ButtonVariant::Ghost => "ghost",
        ButtonVariant::Danger => "danger",
    };
    rsx! {
        button {
            class: "action {style}",
            r#type: "button",
            disabled,
            onclick,
            {children}
        }
    }
}

#[component]
pub fn TextField(
    label: String,
    value: String,
    #[props(default)] placeholder: String,
    #[props(default)] disabled: bool,
    oninput: EventHandler<String>,
) -> Element {
    rsx! {
        label { class: "field",
            "{label}"
            input {
                r#type: "text",
                value,
                placeholder,
                disabled,
                oninput: move |event| oninput.call(event.value()),
            }
        }
    }
}

#[component]
pub fn TextArea(
    label: String,
    value: String,
    #[props(default)] placeholder: String,
    #[props(default)] disabled: bool,
    oninput: EventHandler<String>,
) -> Element {
    rsx! {
        label { class: "field",
            "{label}"
            textarea {
                rows: "3",
                value,
                placeholder,
                disabled,
                oninput: move |event| oninput.call(event.value()),
            }
        }
    }
}

#[component]
pub fn Select(
    label: String,
    value: String,
    #[props(default)] disabled: bool,
    onchange: EventHandler<String>,
    children: Element,
) -> Element {
    rsx! {
        label { class: "field",
            "{label}"
            span { class: "select-control",
                select {
                    value,
                    disabled,
                    onchange: move |event| onchange.call(event.value()),
                    {children}
                }
                crate::Icon { name: "chevron-down" }
            }
        }
    }
}

#[component]
pub fn Checkbox(
    label: String,
    checked: bool,
    #[props(default)] disabled: bool,
    onchange: EventHandler<bool>,
) -> Element {
    rsx! {
        label { class: "choice",
            input {
                r#type: "checkbox",
                checked,
                disabled,
                onchange: move |event| onchange.call(event.checked()),
            }
            "{label}"
        }
    }
}

#[component]
pub fn Switch(
    label: String,
    checked: bool,
    #[props(default)] disabled: bool,
    onchange: EventHandler<bool>,
) -> Element {
    rsx! {
        label { class: "choice",
            input {
                r#type: "checkbox",
                role: "switch",
                checked,
                disabled,
                onchange: move |event| onchange.call(event.checked()),
            }
            "{label}"
        }
    }
}

#[component]
pub fn Radio(
    name: String,
    label: String,
    value: String,
    checked: bool,
    #[props(default)] disabled: bool,
    onchange: EventHandler<String>,
) -> Element {
    rsx! {
        label { class: "choice",
            input {
                r#type: "radio",
                name,
                value,
                checked,
                disabled,
                onchange: move |event| onchange.call(event.value()),
            }
            "{label}"
        }
    }
}

#[component]
pub fn Card(children: Element) -> Element {
    rsx! {
        div { class: "card", {children} }
    }
}

#[component]
pub fn Divider() -> Element {
    rsx! {
        hr { class: "divider" }
    }
}

#[component]
pub fn Badge(children: Element) -> Element {
    rsx! {
        span { class: "badge", {children} }
    }
}

#[component]
pub fn Notice(children: Element) -> Element {
    rsx! {
        div { class: "notice", role: "status", {children} }
    }
}
