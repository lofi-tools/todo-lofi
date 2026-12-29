use dioxus::{desktop, prelude::*};
use nimbra_ui::{
    AccordionItem, ActionMenu, Avatar, AvatarGroup, Badge, Banner, Button, ButtonGroup,
    ButtonVariant, Card, Checkbox, DateField, DescriptionList, Dialog, DialogTrigger, Divider,
    EmptyState, Fieldset, Icon, KeyChord, MenuItem, Notice, NumberInput, Pagination, Popover,
    Progress, Radio, SegmentedControl, Select, SelectableCard, Slider, SortDirection, SortHeader,
    Status, SwatchPicker, Switch, TabItem, Table, Tabs, TagGroup, TagsInput, TextArea, TextField,
    TimeField, Toast, ToggleButton, Tone, Toolbar, Tooltip,
};

#[component]
pub fn Gallery() -> Element {
    rsx! {
        main { class: "gallery",
            Toolbar {
                div { class: "drag", onmousedown: |_| desktop::window().drag() }
            }
            div { class: "examples",
                h1 { "Nimbra components" }
                p { "Try the controls with sample messages. Changes stay in this preview." }
                Tabs {
                    id: "gallery",
                    label: "Component examples",
                    items: vec![
                        TabItem {
                            label: "Digest",
                            icon: "newspaper",
                            content: rsx! {
                                Digest {}
                            },
                        },
                        TabItem {
                            label: "Review",
                            icon: "check",
                            content: rsx! {
                                Review {}
                            },
                        },
                        TabItem {
                            label: "Table",
                            icon: "inbox",
                            content: rsx! {
                                MessageTable {}
                            },
                        },
                        TabItem {
                            label: "Labels",
                            icon: "tag",
                            content: rsx! {
                                LabelEditor {}
                            },
                        },
                        TabItem {
                            label: "Reminders",
                            icon: "clock",
                            content: rsx! {
                                Reminders {}
                            },
                        },
                        TabItem {
                            label: "Guide",
                            icon: "file-text",
                            content: rsx! {
                                Guide {}
                            },
                        },
                    ],
                }
            }
        }
    }
}

#[derive(Clone, PartialEq)]
struct Reminder {
    when: String,
    include_preview: bool,
}

#[component]
fn Reminders() -> Element {
    let mut custom = use_signal(|| false);
    let mut date = use_signal(String::new);
    let mut time = use_signal(|| "09:00".to_string());
    let mut include_preview = use_signal(|| true);
    let mut applied = use_signal(|| Reminder {
        when: "Tomorrow at 09:00".into(),
        include_preview: true,
    });
    let mut previous = use_signal(|| None::<Reminder>);
    let draft = Reminder {
        when: if custom() {
            format!("{} at {}", date(), time())
        } else {
            "Tomorrow at 09:00".into()
        },
        include_preview: include_preview(),
    };
    let incomplete = custom() && (date.read().is_empty() || time.read().is_empty());
    let current = applied();
    rsx! {
        div { class: "examples-grid",
            Card {
                h2 { "Reminder settings" }
                Fieldset { legend: "When",
                    div { class: "reminder-fields",
                        for (is_custom, label, description) in [(false, "Tomorrow", "09:00 local time"), (true, "Custom", "Pick a date and time")] {
                            SelectableCard {
                                label,
                                description,
                                radio_group: "reminder-time",
                                checked: custom() == is_custom,
                                onchange: move |_| custom.set(is_custom),
                            }
                        }
                    }
                }
                if custom() {
                    div { class: "reminder-fields",
                        DateField {
                            label: "Date",
                            value: date(),
                            oninput: move |value| date.set(value),
                        }
                        TimeField {
                            label: "Time",
                            value: time(),
                            oninput: move |value| time.set(value),
                        }
                    }
                }
                SelectableCard {
                    label: "Show message preview",
                    description: "Include the first line below the subject.",
                    checked: include_preview(),
                    onchange: move |checked| include_preview.set(checked),
                }
                Button {
                    variant: ButtonVariant::Primary,
                    disabled: incomplete || draft == current,
                    onclick: move |_| {
                        previous.set(Some(applied()));
                        applied.set(draft.clone());
                    },
                    "Update preview"
                }
            }
            div { class: "reminder-preview",
                Card {
                    h2 { "Reminder preview" }
                    div { class: "example-row",
                        Icon { name: "clock", tone: Tone::Purple }
                        "{current.when}"
                    }
                    Divider {}
                    if let Some(mail) = crate::MAIL.first() {
                        div { class: "example-row",
                            Avatar { initials: mail.initials, color: mail.color }
                            "{mail.sender}"
                        }
                        strong { "{mail.subject}" }
                        if current.include_preview {
                            p { "{mail.preview}" }
                        }
                    }
                }
                if let Some(saved) = previous() {
                    Toast {
                        message: "Preview updated",
                        ondismiss: move |_| previous.set(None),
                        Button {
                            variant: ButtonVariant::Ghost,
                            onclick: move |_| {
                                applied.set(saved.clone());
                                previous.set(None);
                            },
                            "Undo"
                        }
                    }
                }
                p { "This example won’t schedule a notification." }
            }
        }
    }
}

#[component]
fn Guide() -> Element {
    rsx! {
        div { class: "examples-grid",
            Card {
                h2 { "Keyboard shortcuts" }
                for (action, keys) in [
                    ("Previous tab", vec!["←"]),
                    ("Next tab", vec!["→"]),
                    ("First tab", vec!["Home"]),
                    ("Last tab", vec!["End"]),
                    ("Add a label", vec!["Enter"]),
                    ("Close a preview", vec!["Esc"]),
                    ("Quit Nimbra", vec!["Ctrl", "Q"]),
                ]
                {
                    div { class: "shortcut-row",
                        "{action}"
                        KeyChord { keys }
                    }
                }
            }
            Card {
                h2 { "Using the gallery" }
                Banner {
                    icon: "mail-open",
                    title: "Local preview",
                    dismissible: true,
                    "No mail is sent. Your changes last until you close the gallery."
                }
                div {
                    AccordionItem {
                        group: "guide",
                        title: "How do I test a digest?",
                        expanded: true,
                        "In Digest, choose a mailbox and frequency. The preview updates as you type. Reset restores the sample settings."
                    }
                    AccordionItem { group: "guide", title: "What counts as reviewed?",
                        "Check a message in Review. Its status follows it across pages. The progress bar counts all nine messages."
                    }
                    AccordionItem { group: "guide", title: "How do I preview a message?",
                        "In Table, select a subject. Close the preview with Escape to return to the same message."
                    }
                    AccordionItem {
                        group: "guide",
                        title: "How do I change label colors?",
                        "In Labels, choose a swatch to change the color of all tags in the preview."
                    }
                }
            }
        }
    }
}

#[component]
fn Digest() -> Element {
    let mut title = use_signal(|| String::from("Project updates"));
    let mut note = use_signal(String::new);
    let mut folder = use_signal(|| String::from("Inbox"));
    let mut enabled = use_signal(|| true);
    let mut unread = use_signal(|| false);
    let mut frequency = use_signal(|| String::from("Daily"));
    let mut preview = use_signal(|| true);
    let blank = title.read().trim().is_empty();
    rsx! {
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
                ButtonGroup { label: "Digest actions",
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
                Fieldset { legend: "Frequency", disabled: !enabled(),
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
    let indices: Vec<_> = visible.clone().map(|(index, _)| *index).collect();
    let senders = visible
        .clone()
        .map(|(_, mail)| mail.sender)
        .collect::<Vec<_>>()
        .join(", ");
    rsx! {
        div { class: "examples-grid",
            Card {
                div { class: "review-heading",
                    h2 { "Message review" }
                    if !indices.is_empty() {
                        ActionMenu { id: "review-actions", label: "Page actions",
                            for (label, icon, mark) in [("Mark reviewed", "check", true), ("Mark pending", "clock", false)] {
                                MenuItem {
                                    label,
                                    icon,
                                    onclick: {
                                        let indices = indices.clone();
                                        move |_| {
                                            let mut reviewed = reviewed.write();
                                            for index in &indices {
                                                if mark {
                                                    reviewed.insert(*index);
                                                } else {
                                                    reviewed.remove(index);
                                                }
                                            }
                                            page.set(current);
                                        }
                                    },
                                }
                            }
                        }
                    }
                }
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
                div { class: "review-heading",
                    h2 { "Progress and paging" }
                    Tooltip {
                        label: "Reset to four messages per page",
                        icon: "refresh-cw",
                        onclick: move |_| {
                            page_size.set(4);
                            page.set(1);
                        },
                    }
                }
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
                        Popover {
                            id: "review-senders",
                            label: "Senders on this page",
                            icon: "users",
                            for &(index, mail) in visible.clone() {
                                div { class: "example-row", key: "{index}",
                                    Avatar {
                                        initials: mail.initials,
                                        color: mail.color,
                                        compact: true,
                                    }
                                    "{mail.sender}"
                                }
                            }
                        }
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

#[derive(Clone, Copy, PartialEq)]
enum Column {
    Sender,
    Subject,
}

#[component]
fn MessageTable() -> Element {
    let mut starred = use_signal(std::collections::BTreeSet::<usize>::new);
    let mut sort = use_signal(|| (Column::Sender, SortDirection::Ascending));
    let (column, direction) = sort();
    let mut rows: Vec<_> = crate::MAIL.iter().enumerate().collect();
    rows.sort_by_cached_key(|(_, mail)| match column {
        Column::Sender => mail.sender.to_lowercase(),
        Column::Subject => mail.subject.to_lowercase(),
    });
    if direction == SortDirection::Descending {
        rows.reverse();
    }
    rsx! {
        div { class: "message-table",
            Card {
                h2 { "Message table" }
                Table {
                    label: "Sample messages",
                    headers: rsx! {
                        th { scope: "col", "Star" }
                        SortHeader {
                            label: "Sender",
                            direction: (column == Column::Sender).then_some(direction),
                            onchange: move |value| sort.set((Column::Sender, value)),
                        }
                        SortHeader {
                            label: "Subject",
                            direction: (column == Column::Subject).then_some(direction),
                            onchange: move |value| sort.set((Column::Subject, value)),
                        }
                        th { scope: "col", "Status" }
                    },
                    for (index, mail) in rows {
                        tr { key: "{index}",
                            td {
                                ToggleButton {
                                    label: "Star {mail.subject}",
                                    icon: "star",
                                    pressed: starred.read().contains(&index),
                                    onchange: move |pressed: bool| {
                                        if pressed {
                                            starred.write().insert(index);
                                        } else {
                                            starred.write().remove(&index);
                                        }
                                    },
                                }
                            }
                            td {
                                div { class: "example-row",
                                    Avatar {
                                        initials: mail.initials,
                                        color: mail.color,
                                        compact: true,
                                    }
                                    "{mail.sender}"
                                }
                            }
                            td {
                                DialogTrigger { id: "sample-message-{index}", "{mail.subject}" }
                            }
                            td {
                                if index < crate::UNREAD {
                                    Status { label: "Unread", tone: Tone::Purple }
                                } else {
                                    Status { label: "Read", tone: Tone::Gray }
                                }
                            }
                        }
                    }
                }
            }
            for (index, mail) in crate::MAIL.iter().enumerate() {
                Dialog {
                    id: "sample-message-{index}",
                    title: mail.subject,
                    key: "{index}",
                    DescriptionList {
                        items: vec![
                            ("From".into(), mail.sender.into()),
                            ("Received".into(), mail.date.into()),
                            (
                                "Starred".into(),
                                if starred.read().contains(&index) { "Yes" } else { "No" }.into(),
                            ),
                        ],
                    }
                    p {
                        if mail.preview.is_empty() {
                            "No preview available."
                        } else {
                            "{mail.preview}"
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn LabelEditor() -> Element {
    let mut tags = use_signal(|| {
        vec![
            "Clients".to_owned(),
            "Travel".to_owned(),
            "Follow up".to_owned(),
        ]
    });
    let mut tone = use_signal(|| Tone::Blue);
    let mut limit = use_signal(|| 2usize);
    rsx! {
        div { class: "examples-grid",
            Card {
                h2 { "Message labels" }
                TagsInput {
                    id: "message-labels",
                    label: "Labels",
                    tags: tags(),
                    tone: tone(),
                    onchange: move |value| tags.set(value),
                }
                SwatchPicker {
                    label: "Tag color",
                    name: "label-tone",
                    value: tone(),
                    onchange: move |value| tone.set(value),
                }
            }
            Card {
                h2 { "Label preview" }
                NumberInput {
                    label: "Visible labels (1–6)",
                    value: limit(),
                    min: 1,
                    max: 6,
                    onchange: move |value| limit.set(value),
                }
                Divider {}
                div { class: "example-row",
                    Avatar { initials: "JR", color: Tone::Mint }
                    strong { "Q4 launch plan" }
                }
                if tags.read().is_empty() {
                    EmptyState { "Add a label to see it on this message." }
                } else {
                    TagGroup { tags: tags(), tone: tone(), limit: limit() }
                }
            }
        }
    }
}
