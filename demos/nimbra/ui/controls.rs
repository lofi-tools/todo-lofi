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

#[component]
pub fn SegmentedControl(
    name: String,
    label: String,
    options: Vec<String>,
    value: String,
    onchange: EventHandler<String>,
) -> Element {
    rsx! {
        div { class: "segments", role: "radiogroup", aria_label: label,
            for option in options {
                label { key: "{option}",
                    input {
                        r#type: "radio",
                        name: "{name}",
                        value: "{option}",
                        checked: option == value,
                        onchange: move |event| onchange.call(event.value()),
                    }
                    span { "{option}" }
                }
            }
        }
    }
}

#[component]
pub fn Slider(
    label: String,
    min: usize,
    max: usize,
    value: usize,
    #[props(default)] disabled: bool,
    oninput: EventHandler<usize>,
) -> Element {
    let max = max.max(min);
    let value = value.clamp(min, max);
    rsx! {
        label { class: "scale",
            span { "{label}" }
            span { "{value}" }
            input {
                aria_label: label,
                r#type: "range",
                min: "{min}",
                max: "{max}",
                value: "{value}",
                disabled: disabled || min == max,
                oninput: move |event| match event.value().parse() {
                    Ok(value) => oninput.call(value),
                    Err(error) => eprintln!("Invalid slider value: {error}"),
                },
            }
        }
    }
}

#[component]
pub fn Progress(label: String, value: usize, max: usize) -> Element {
    let value = value.min(max);
    let limit = max.max(1);
    rsx! {
        div { class: "scale",
            span { "{label}" }
            span { "{value} / {max}" }
            progress { aria_label: label, value: "{value}", max: "{limit}" }
        }
    }
}

#[component]
pub fn Pagination(
    label: String,
    page: usize,
    pages: usize,
    onchange: EventHandler<usize>,
) -> Element {
    if pages == 0 {
        return rsx! {};
    }
    let page = page.clamp(1, pages);
    rsx! {
        nav { class: "pagination", aria_label: label,
            crate::IconButton {
                label: "Previous page",
                icon: "chevron-left",
                disabled: page == 1,
                onclick: move |_| onchange.call(page - 1),
            }
            span { aria_live: "polite", "Page {page} of {pages}" }
            crate::IconButton {
                label: "Next page",
                icon: "chevron-right",
                disabled: page == pages,
                onclick: move |_| onchange.call(page.saturating_add(1)),
            }
        }
    }
}

#[component]
pub fn AvatarGroup(label: String, children: Element) -> Element {
    rsx! {
        div { class: "avatar-group", role: "img", aria_label: label, {children} }
    }
}

#[component]
pub fn EmptyState(children: Element) -> Element {
    rsx! {
        div { class: "empty", role: "status", {children} }
    }
}

#[component]
pub fn Kbd(children: Element) -> Element {
    rsx! {
        kbd { {children} }
    }
}

#[component]
pub fn DateField(
    label: String,
    value: String,
    #[props(default)] disabled: bool,
    oninput: EventHandler<String>,
) -> Element {
    temporal_field("date", label, value, disabled, oninput)
}

#[component]
pub fn TimeField(
    label: String,
    value: String,
    #[props(default)] disabled: bool,
    oninput: EventHandler<String>,
) -> Element {
    temporal_field("time", label, value, disabled, oninput)
}

fn temporal_field(
    kind: &'static str,
    label: String,
    value: String,
    disabled: bool,
    oninput: EventHandler<String>,
) -> Element {
    rsx! {
        label { class: "field",
            "{label}"
            input {
                r#type: kind,
                value,
                disabled,
                oninput: move |event| oninput.call(event.value()),
            }
        }
    }
}

#[component]
pub fn SelectableCard(
    label: String,
    description: String,
    radio_group: Option<String>,
    checked: bool,
    #[props(default)] disabled: bool,
    onchange: EventHandler<bool>,
) -> Element {
    let kind = if radio_group.is_some() {
        "radio"
    } else {
        "checkbox"
    };
    rsx! {
        label { class: "choice selectable-card",
            input {
                r#type: kind,
                name: radio_group,
                checked,
                disabled,
                onchange: move |event| onchange.call(event.checked()),
            }
            span {
                strong { "{label}" }
                span { "{description}" }
            }
        }
    }
}

#[component]
pub fn Toast(
    message: String,
    #[props(default = "check")] icon: &'static str,
    ondismiss: EventHandler<()>,
    children: Element,
) -> Element {
    rsx! {
        div { class: "toast",
            crate::Icon { name: icon, tone: crate::Tone::Mint }
            span { role: "status", "{message}" }
            {children}
            crate::IconButton {
                icon: "plus",
                label: "Dismiss notification",
                onclick: move |_| ondismiss.call(()),
            }
        }
    }
}
