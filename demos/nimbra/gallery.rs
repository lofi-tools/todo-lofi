use dioxus::{desktop, prelude::*};
use nimbra_ui::{
    Badge, Button, ButtonVariant, Card, Checkbox, Divider, Icon, Notice, Radio, Select, Switch,
    TextArea, TextField, Toolbar,
};

#[component]
pub fn Gallery() -> Element {
    let mut title = use_signal(|| String::from("Project updates"));
    let mut note = use_signal(String::new);
    let mut folder = use_signal(|| String::from("Inbox"));
    let mut enabled = use_signal(|| true);
    let mut unread = use_signal(|| false);
    let mut frequency = use_signal(|| String::from("Daily"));
    let mut preview = use_signal(|| true);
    let blank = title.read().trim().is_empty();
    rsx! {
        main { class: "gallery",
            Toolbar {
                div { class: "drag", onmousedown: |_| desktop::window().drag() }
            }
            div { class: "examples",
                h1 { "Nimbra components" }
                p { "Try the controls with a sample mail digest. Changes stay in this preview." }
                div { class: "examples-grid",
                    Card {
                        h2 { "Text and selection" }
                        TextField {
                            label: "Digest name",
                            value: title(),
                            placeholder: "Enter a name",
                            oninput: move |value| title.set(value),
                        }
                        Select {
                            label: "Mailbox",
                            value: folder(),
                            onchange: move |value| folder.set(value),
                            for name in ["Inbox", "Primary", "Updates"] {
                                option { value: name, "{name}" }
                            }
                        }
                        TextArea {
                            label: "Note",
                            placeholder: "Add an introduction",
                            value: note(),
                            oninput: move |value| note.set(value),
                        }
                        div { class: "example-row",
                            Button {
                                variant: ButtonVariant::Primary,
                                disabled: blank,
                                onclick: move |_| preview.toggle(),
                                Icon { name: "eye" }
                                if preview() {
                                    "Hide preview"
                                } else {
                                    "Show preview"
                                }
                            }
                            Button {
                                onclick: move |_| {
                                    title.set("Project updates".into());
                                    folder.set("Inbox".into());
                                    note.set(String::new());
                                    unread.set(false);
                                    enabled.set(true);
                                    frequency.set("Daily".into());
                                    preview.set(true);
                                },
                                "Reset"
                            }
                        }
                    }
                    Card {
                        h2 { "Choices and feedback" }
                        Switch {
                            label: "Enable digest",
                            checked: enabled(),
                            onchange: move |value| enabled.set(value),
                        }
                        Checkbox {
                            label: "Unread messages only",
                            checked: unread(),
                            disabled: !enabled(),
                            onchange: move |value| unread.set(value),
                        }
                        fieldset { disabled: !enabled(),
                            legend { "Frequency" }
                            div { class: "example-row",
                                for interval in ["Daily", "Weekly"] {
                                    Radio {
                                        name: "frequency",
                                        label: interval,
                                        value: interval,
                                        checked: frequency() == interval,
                                        disabled: !enabled(),
                                        onchange: move |value| frequency.set(value),
                                    }
                                }
                            }
                        }
                        Divider {}
                        if blank {
                            Notice { "Enter a digest name to see a preview." }
                        } else if preview() {
                            div { class: "example-row",
                                strong { "{title}" }
                                Badge {
                                    if enabled() {
                                        "{frequency}"
                                    } else {
                                        "Paused"
                                    }
                                }
                            }
                            Notice {
                                "{folder} · "
                                if unread() {
                                    "Unread messages"
                                } else {
                                    "All messages"
                                }
                                if !note.read().is_empty() {
                                    p { "{note}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
