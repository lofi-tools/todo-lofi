use crate::{Icon, Tone};
use dioxus::prelude::*;

#[component]
pub fn Fieldset(legend: String, #[props(default)] disabled: bool, children: Element) -> Element {
    rsx! {
        fieldset { class: "field-group", disabled,
            legend { "{legend}" }
            {children}
        }
    }
}

#[component]
pub fn SwatchPicker(
    name: String,
    label: String,
    value: Tone,
    onchange: EventHandler<Tone>,
) -> Element {
    rsx! {
        Fieldset { legend: label,
            div { class: "swatches",
                for tone in [
                    Tone::Purple,
                    Tone::Blue,
                    Tone::Mint,
                    Tone::Gold,
                    Tone::Orange,
                    Tone::Coral,
                    Tone::Pink,
                    Tone::Gray,
                ]
                {
                    label { class: "swatch {tone.class()}",
                        input {
                            r#type: "radio",
                            name: "{name}",
                            value: tone.class(),
                            aria_label: tone.class(),
                            checked: tone == value,
                            onchange: move |_| onchange.call(tone),
                        }
                        if tone == value {
                            Icon { name: "check" }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn Tag(label: String, tone: Tone, onremove: Option<EventHandler<MouseEvent>>) -> Element {
    rsx! {
        span { class: "tag-chip",
            Icon { name: "tag", tone }
            span { "{label}" }
            if let Some(remove) = onremove {
                button {
                    r#type: "button",
                    aria_label: "Remove {label}",
                    onclick: move |event| remove.call(event),
                    Icon { name: "plus" }
                }
            }
        }
    }
}

#[component]
pub fn TagsInput(
    id: String,
    label: String,
    tags: Vec<String>,
    tone: Tone,
    onchange: EventHandler<Vec<String>>,
) -> Element {
    let mut draft = use_signal(String::new);
    let mut duplicate = use_signal(|| false);
    let mut reset_failed = use_signal(|| false);
    let current = tags.clone();
    let remove = use_callback(move |index: usize| {
        let next = current
            .iter()
            .enumerate()
            .filter(|(position, _)| *position != index)
            .map(|(_, label)| label.clone())
            .collect();
        onchange.call(next);
        duplicate.set(false);
    });
    let current = tags.clone();
    let input_id = id.clone();
    let add = use_callback(move |()| {
        let text = draft().trim().to_owned();
        if text.is_empty() {
            return;
        }
        if current
            .iter()
            .any(|tag| tag.to_lowercase() == text.to_lowercase())
        {
            duplicate.set(true);
            return;
        }
        let mut next = current.clone();
        next.push(text);
        onchange.call(next);
        // Echoing each keystroke back to WebKit can overwrite newer input on desktop.
        let id = input_id.clone();
        let submitted = draft();
        spawn(async move {
            let reset = document::eval(
                r#"
                const [id, submitted] = await dioxus.recv();
                const input = document.getElementById(id);
                if (input.value === submitted) {
                    input.value = "";
                    input.dispatchEvent(new Event("input", { bubbles: true }));
                }
                input.focus();
                return null;
                "#,
            );
            if let Err(error) = reset.send((id, submitted)) {
                eprintln!("Could not send tag reset: {error}");
                reset_failed.set(true);
            } else if let Err(error) = reset.join::<()>().await {
                eprintln!("Could not clear tag input: {error}");
                reset_failed.set(true);
            }
        });
        duplicate.set(false);
    });
    rsx! {
        div { class: "tags-input",
            div { class: "tag-entry",
                label { class: "field",
                    "{label}"
                    input {
                        id: "{id}",
                        placeholder: "Add a label",
                        aria_invalid: duplicate(),
                        oninput: move |event| {
                            draft.set(event.value());
                            reset_failed.set(false);
                            duplicate.set(false);
                        },
                        onkeydown: move |event| {
                            if !event.is_composing() && event.key() == Key::Enter {
                                event.prevent_default();
                                add.call(());
                            }
                        },
                    }
                }
                crate::Button {
                    disabled: draft.read().trim().is_empty(),
                    onclick: move |_| add.call(()),
                    "Add"
                }
            }
            if reset_failed() {
                span { class: "field-error", role: "alert",
                    "Label added. Clear the field before typing another."
                }
            }
            if duplicate() {
                span { class: "field-error", role: "alert", "This label already exists." }
            }
            if !tags.is_empty() {
                div { class: "tag-group",
                    for (index, tag) in tags.iter().enumerate() {
                        Tag {
                            key: "{tag}",
                            label: tag.clone(),
                            tone,
                            onremove: move |_| remove.call(index),
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn TagGroup(tags: Vec<String>, tone: Tone, limit: usize) -> Element {
    let mut expanded = use_signal(|| false);
    let visible = if expanded() { tags.len() } else { limit };
    let hidden = tags.len().saturating_sub(limit);
    rsx! {
        div { class: "tag-group",
            for tag in tags.iter().take(visible) {
                Tag { key: "{tag}", label: tag.clone(), tone }
            }
            if hidden > 0 {
                button {
                    r#type: "button",
                    aria_expanded: expanded(),
                    onclick: move |_| expanded.toggle(),
                    if expanded() {
                        "Show less"
                    } else {
                        "+{hidden} more"
                    }
                }
            }
        }
    }
}

#[component]
pub fn NumberInput(
    label: String,
    value: usize,
    min: usize,
    max: usize,
    onchange: EventHandler<usize>,
) -> Element {
    let max = max.max(min);
    let value = value.clamp(min, max);
    let mut draft = use_signal(|| None::<String>);
    let text = draft().unwrap_or_else(|| value.to_string());
    rsx! {
        label { class: "field",
            "{label}"
            input {
                r#type: "number",
                min: "{min}",
                max: "{max}",
                step: "1",
                value: text,
                oninput: move |event| {
                    let text = event.value();
                    if let Ok(number) = text.parse::<usize>() && (min..=max).contains(&number) {
                        onchange.call(number);
                    }
                    draft.set(Some(text));
                },
                onblur: move |_| {
                    if let Some(number) = draft().and_then(|text| text.parse::<usize>().ok()) {
                        let bounded = number.clamp(min, max);
                        if bounded != value {
                            onchange.call(bounded);
                        }
                    }
                    draft.set(None);
                },
            }
        }
    }
}
