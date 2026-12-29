use dioxus::{desktop, prelude::*};
use nimbra_ui::{
    Avatar, AvatarGroup, Badge, Button, ButtonVariant, Card, Checkbox, Divider, EmptyState, Icon,
    Notice, Pagination, Progress, Radio, SegmentedControl, Select, Slider, Switch, TextArea,
    TextField, Toolbar,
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
                p { "Try the digest settings and review sample messages. Changes stay in this preview." }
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
                Review {}
            }
        }
    }
}

#[component]
fn Review() -> Element {
    let mut reviewed = use_signal(std::collections::BTreeSet::<usize>::new);
    let mut filter = use_signal(|| String::from("All"));
    let mut page_size = use_signal(|| 4usize);
    let mut page = use_signal(|| 1usize);
    let filter_value = filter();
    let matches: Vec<_> = crate::MAIL
        .iter()
        .enumerate()
        .filter(|(index, _)| match filter_value.as_str() {
            "Pending" => !reviewed.read().contains(index),
            "Reviewed" => reviewed.read().contains(index),
            _ => true,
        })
        .collect();
    let pages = matches.len().div_ceil(page_size());
    let current = page().min(pages).max(1);
    let visible = matches
        .iter()
        .skip((current - 1) * page_size())
        .take(page_size());
    let senders = visible
        .clone()
        .map(|(_, mail)| mail.sender)
        .collect::<Vec<_>>()
        .join(", ");
    rsx! {
        div { class: "examples-grid",
            Card {
                h2 { "Message review" }
                SegmentedControl {
                    name: "review-filter",
                    label: "Review status",
                    options: vec!["All".into(), "Pending".into(), "Reviewed".into()],
                    value: filter_value,
                    onchange: move |value| {
                        filter.set(value);
                        page.set(1);
                    },
                }
                if matches.is_empty() {
                    EmptyState {
                        if filter() == "Pending" {
                            "All messages reviewed."
                        } else {
                            "Mark a message in All to see it here."
                        }
                    }
                } else {
                    for &(index, mail) in visible.clone() {
                        Checkbox {
                            key: "{index}",
                            checked: reviewed.read().contains(&index),
                            label: mail.subject,
                            onchange: move |checked: bool| {
                                if checked {
                                    reviewed.write().insert(index);
                                } else {
                                    reviewed.write().remove(&index);
                                }
                                page.set(current);
                            },
                        }
                    }
                    Pagination {
                        label: "Review messages",
                        page: current,
                        pages,
                        onchange: move |value| page.set(value),
                    }
                }
            }
            Card {
                h2 { "Progress and paging" }
                Progress {
                    label: "Messages reviewed",
                    value: reviewed.read().len(),
                    max: crate::MAIL.len(),
                }
                Slider {
                    label: "Messages per page",
                    min: 1,
                    max: 6,
                    value: page_size(),
                    oninput: move |value| {
                        page_size.set(value);
                        page.set(1);
                    },
                }
                if !matches.is_empty() {
                    Divider {}
                    div { class: "example-row",
                        "Senders on this page"
                        AvatarGroup { label: senders,
                            for &(index, mail) in visible.clone() {
                                Avatar {
                                    key: "{index}",
                                    initials: mail.initials,
                                    color: mail.color,
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
