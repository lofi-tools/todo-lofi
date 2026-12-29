use dioxus::{
    desktop::{self, Config, LogicalSize, WindowBuilder},
    prelude::*,
};
use nimbra_ui::{
    Avatar, Collapsible, FileTile, FilterButton, Icon, IconButton, ItemList, ListItem, NavItem,
    ResetButton, ScrollNav, SearchField, Theme, Tone, Toolbar,
};

#[cfg(target_os = "macos")]
mod capture;
mod gallery;

const WINDOW_SIZE: LogicalSize<u32> = LogicalSize::new(1320, 821);

fn main() {
    let window = WindowBuilder::new()
        .with_title("Nimbra")
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size(LogicalSize::new(1040., 640.));
    #[cfg(target_os = "macos")]
    let window = {
        use desktop::tao::platform::macos::WindowBuilderExtMacOS;
        window
            .with_title_hidden(true)
            .with_titlebar_transparent(true)
            .with_fullsize_content_view(true)
    };
    LaunchBuilder::desktop()
        .with_cfg(Config::new().with_window(window))
        .launch(App);
}

#[cfg(target_os = "macos")]
fn window_controls() -> Option<String> {
    use desktop::wry::WebViewExtMacOS;
    use objc2_app_kit::{NSToolbar, NSWindowButton, NSWindowToolbarStyle};

    let desktop = desktop::window();
    let window = desktop.webview.ns_window();
    let marker = objc2_foundation::MainThreadMarker::new()?;
    // A unified toolbar lets AppKit position the buttons even when WebKit
    // covers the full content view and Tao's drawRect inset never runs.
    window.setToolbarStyle(NSWindowToolbarStyle::Unified);
    window.setToolbar(Some(&NSToolbar::new(marker)));
    let zoom = window.standardWindowButton(NSWindowButton::ZoomButton)?;
    let view = desktop.webview.webview();
    let rect = zoom.convertRect_toView(zoom.bounds(), Some(&view));
    let height = 2. * rect.origin.y + rect.size.height;
    let inset = rect.origin.x + rect.size.width + 14.;
    Some(format!(
        "main {{ --window-controls: {inset}px; --header-height: {height}px; }}"
    ))
}

fn stylesheet() -> String {
    let mut css = include_str!("screen.css").to_owned();
    #[cfg(target_os = "macos")]
    if let Some(layout) = window_controls() {
        css.push_str(&layout);
    } else {
        eprintln!("Could not measure the native window controls");
        css.push_str("main { --window-controls: 86px; }");
    }
    css
}

#[component]
fn App() -> Element {
    let css = use_hook(|| std::rc::Rc::new(stylesheet()));
    let mut selected = use_signal(|| 0usize);
    let mut unread = use_signal(|| false);
    let mut search = use_signal(String::new);
    let mut sidebar = use_signal(|| true);
    #[cfg(target_os = "macos")]
    use_effect(|| {
        let mut arguments = std::env::args_os().skip(1);
        if arguments.next().as_deref() == Some(std::ffi::OsStr::new("--compare")) {
            let path = arguments
                .next()
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| {
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/inbox.png")
                });
            spawn(capture::compare(path));
        }
    });
    let query = search().to_lowercase();
    let matches: Vec<_> = MAIL
        .iter()
        .enumerate()
        .filter(|(index, mail)| {
            (!unread() || *index < UNREAD)
                && [mail.sender, mail.subject, mail.preview]
                    .iter()
                    .any(|text| text.to_lowercase().contains(&query))
        })
        .map(|(index, _)| index)
        .collect();
    let current = matches
        .iter()
        .copied()
        .find(|index| *index == selected())
        .or_else(|| matches.first().copied());
    let previous = matches
        .iter()
        .copied()
        .rev()
        .find(|index| Some(*index) < current);
    let next = matches.iter().copied().find(|index| Some(*index) > current);
    use_future(|| async {
        let shortcuts = document::eval(
            r#"
            await new Promise(resolve => {
                function handleShortcut(event) {
                    if (event.isComposing || event.altKey || event.metaKey || event.shiftKey) return;
                    if (event.ctrlKey && event.key.toLowerCase() === 'q') {
                        event.preventDefault();
                        document.removeEventListener('keydown', handleShortcut);
                        resolve();
                    } else if (!event.ctrlKey && event.key === '/' && event.target.tagName !== 'INPUT' && event.target.tagName !== 'TEXTAREA') {
                        event.preventDefault();
                        document.querySelector('.search-field input')?.focus();
                    }
                }
                document.addEventListener('keydown', handleShortcut);
            });
            return null;
        "#,
        );
        match shortcuts.join::<()>().await {
            Ok(()) => desktop::window().close(),
            Err(error) => eprintln!("Nimbra keyboard shortcuts failed: {error}"),
        }
    });
    let gallery = use_hook(|| {
        std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--components"))
    });
    if gallery {
        return rsx! {
            style { "{css}" }
            Theme { gallery::Gallery {} }
        };
    }
    rsx! {
        style { "{css}" }
        Theme {
            main {
                if sidebar() {
                    aside {
                        Toolbar {
                            IconButton {
                                label: "Hide sidebar",
                                icon: "panel-left",
                                onclick: move |_| {
                                    search.set(String::new());
                                    sidebar.set(false);
                                },
                            }
                            div {
                                class: "drag",
                                onmousedown: |_| desktop::window().drag(),
                            }
                            Icon { name: "chevron-left" }
                            Icon { name: "chevron-right" }
                            Icon { name: "refresh-cw" }
                        }
                        form {
                            style: "display: contents",
                            onsubmit: |event| event.prevent_default(),
                            SearchField {
                                label: "Search mail",
                                shortcut: "/",
                                oninput: move |event: FormEvent| search.set(event.value()),
                            }
                            ResetButton {
                                label: "All inboxes",
                                icon: "inbox",
                                count: UNREAD,
                                onclick: move |_| {
                                    search.set(String::new());
                                    unread.set(false);
                                    selected.set(0);
                                },
                            }
                        }
                        ScrollNav { label: "Mail navigation",
                            Collapsible { title: "Accounts",
                                NavItem {
                                    label: "mira@northwind.studio",
                                    count: UNREAD,
                                    leading: rsx! {
                                        Avatar { initials: "M", color: Tone::Purple, compact: true }
                                    },
                                }
                                NavItem {
                                    label: "hello@northwind.studio",
                                    leading: rsx! {
                                        Avatar { initials: "H", color: Tone::Mint, compact: true }
                                    },
                                }
                            }
                            for (title, items) in GROUPS.iter().copied() {
                                Collapsible { key: "{title}", title,
                                    for &(icon, label, count) in items {
                                        NavItem {
                                            key: "{label}",
                                            label,
                                            count,
                                            leading: rsx! {
                                                Icon { name: icon }
                                            },
                                        }
                                    }
                                }
                            }
                            Collapsible { title: "Labels",
                                for (label, tone) in LABELS.iter().copied() {
                                    NavItem {
                                        key: "{label}",
                                        label,
                                        leading: rsx! {
                                            Icon { name: "tag", tone }
                                        },
                                    }
                                }
                            }
                        }
                        div { class: "spaces",
                            Icon { name: "house" }
                            Icon { name: "briefcase" }
                            Icon { name: "rocket" }
                            Icon { name: "plus" }
                        }
                        footer {
                            Avatar { initials: "MK", color: Tone::Purple }
                            div {
                                strong { "Settings" }
                                div { "mira@northwind.studio" }
                            }
                            Icon { name: "settings" }
                        }
                    }
                }
                section {
                    Toolbar {
                        if !sidebar() {
                            IconButton {
                                label: "Show sidebar",
                                icon: "panel-left",
                                onclick: move |_| sidebar.set(true),
                            }
                        }
                        FilterButton {
                            icon: "inbox",
                            label: "All",
                            pressed: !unread(),
                            onclick: move |_| unread.set(false),
                        }
                        FilterButton {
                            icon: "mail-open",
                            label: "Unread",
                            count: UNREAD,
                            pressed: unread(),
                            onclick: move |_| {
                                unread.set(true);
                                if selected() >= UNREAD {
                                    selected.set(0)
                                }
                            },
                        }
                        div {
                            class: "drag",
                            onmousedown: |_| desktop::window().drag(),
                        }
                        Icon { name: "pencil" }
                        "Compose"
                    }
                    ItemList { empty: "No matching messages",
                        for (index, mail) in matches.iter().filter_map(|&index| MAIL.get(index).map(|mail| (index, mail))) {
                            if matches.first() == Some(&index)
                                || (index >= 5 && matches.iter().find(|&&item| item >= 5) == Some(&index))
                            {
                                h3 {
                                    if index < 5 {
                                        "Today"
                                    } else {
                                        "Earlier"
                                    }
                                }
                            }
                            ListItem {
                                selected: current == Some(index),
                                onclick: move |_| selected.set(index),
                                marked: index < UNREAD,
                                leading: rsx! {
                                    Avatar { initials: mail.initials, color: mail.color }
                                },
                                title: mail.sender,
                                subtitle: mail.subject,
                                description: mail.preview,
                                timestamp: mail.date,
                            }
                        }
                    }
                }
                article {
                    Toolbar {
                        Icon { name: "panel-right" }
                        hr {}
                        Icon { name: "check" }
                        "Done"
                        Icon { name: "clock" }
                        "Snooze"
                        Icon { name: "reply" }
                        "Reply"
                        Icon { name: "reply-all" }
                        Icon { name: "forward" }
                        div {
                            class: "drag",
                            onmousedown: |_| desktop::window().drag(),
                        }
                        Icon { name: "star" }
                        Icon { name: "tag" }
                        Icon { name: "folder-input" }
                        Icon { name: "trash" }
                        Icon { name: "ellipsis" }
                        hr {}
                        IconButton {
                            label: "Previous message",
                            icon: "chevron-up",
                            disabled: previous.is_none(),
                            onclick: move |_| {
                                if let Some(index) = previous {
                                    selected.set(index)
                                }
                            },
                        }
                        IconButton {
                            label: "Next message",
                            icon: "chevron-down",
                            disabled: next.is_none(),
                            onclick: move |_| {
                                if let Some(index) = next {
                                    selected.set(index)
                                }
                            },
                        }
                    }
                    if let Some(mail) = current.and_then(|index| MAIL.get(index)) {
                        if current == Some(0) {
                            Thread {}
                        } else {
                            div { class: "thread",
                                h1 { "{mail.subject}" }
                                div { class: "prior",
                                    Avatar {
                                        initials: mail.initials,
                                        color: mail.color,
                                    }
                                    strong { "{mail.sender}" }
                                    time { "{mail.date}" }
                                }
                                p { "{mail.preview}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Thread() -> Element {
    rsx! {
        div { class: "thread",
            h1 { "Q4 launch plan, final review" }
            div { class: "prior",
                Avatar { initials: "MK", color: Tone::Purple }
                strong { "Mira Kovač" }
                "First pass of the deck. Timeline still says Nov 28, fixing now."
                time { "Tue" }
            }
            div { class: "sender",
                Avatar { initials: "JR", color: Tone::Mint }
                strong { "Jonah Reyes" }
                "jonah@northwind.studio"
                Icon { name: "reply" }
                Icon { name: "reply-all" }
                Icon { name: "forward" }
                time { "9:41" }
            }
            div { class: "body",
                div { class: "to", "to Mira Kovač, launch@northwind.studio" }
                p { "Hi Mira," }
                p {
                    "Final deck is attached with the updated timeline. We pushed the public launch to December 9 so the new onboarding flow gets one more round of testing. Budget stays exactly where it was."
                }
                p {
                    "Two things before Friday: the pricing tiers on slide 14, and a date for the press embargo."
                }
                p {
                    "Thanks,"
                    br {}
                    "Jonah"
                }
                div { class: "attachments",
                    for (name, metadata, icon, tone, compact) in [
                        ("Q4-Launch-Plan.pdf", "PDF · 4.2 MB", "file-text", Tone::Coral, false),
                        ("Pricing-tiers.fig", "FIG · 1.1 MB", "file", Tone::Purple, true),
                    ]
                    {
                        FileTile {
                            key: "{name}",
                            name,
                            metadata,
                            icon,
                            tone,
                            compact,
                            Icon { name: "eye" }
                            Icon { name: "download" }
                        }
                    }
                }
            }
        }
    }
}

const UNREAD: usize = 3;
type Entry = (&'static str, &'static str, Option<usize>);
const GROUPS: &[(&str, &[Entry])] = &[
    (
        "Split inbox",
        &[
            ("inbox", "Inbox", Some(UNREAD)),
            ("users", "Primary", None),
            ("bell", "Updates", Some(2)),
            ("tag", "Promotions", None),
            ("newspaper", "Social", None),
        ],
    ),
    (
        "Mailbox",
        &[
            ("star", "Starred", None),
            ("activity", "Important", None),
            ("clock", "Snoozed", Some(3)),
            ("bell", "Reminders", Some(2)),
            ("pencil", "Drafts", Some(1)),
            ("send", "Sent", None),
            ("check", "Done", None),
            ("archive", "All Mail", None),
            ("ban", "Spam", None),
            ("trash", "Trash", None),
        ],
    ),
];

const LABELS: &[(&str, Tone)] = &[
    ("Blocked", Tone::Purple),
    ("Clients", Tone::Blue),
    ("Follow up", Tone::Coral),
    ("Later", Tone::Gold),
    ("Receipts", Tone::Mint),
    ("Travel", Tone::Pink),
];

struct Mail {
    initials: &'static str,
    color: Tone,
    sender: &'static str,
    date: &'static str,
    subject: &'static str,
    preview: &'static str,
}
const MAIL: &[Mail] = &[
    Mail {
        initials: "JR",
        color: Tone::Mint,
        sender: "Jonah Reyes",
        date: "9:41",
        subject: "Q4 launch plan",
        preview: "Attached the deck with the updated timeline. Can you sign off?",
    },
    Mail {
        initials: "S",
        color: Tone::Gray,
        sender: "Stripe",
        date: "9:12",
        subject: "November payout",
        preview: "€24,180.00 arrives Nov 22 in the account ending 4421.",
    },
    Mail {
        initials: "AP",
        color: Tone::Orange,
        sender: "Ana Petrović",
        date: "8:47",
        subject: "Lisbon offsite",
        preview: "Flights booked. Everyone lands Thursday afternoon.",
    },
    Mail {
        initials: "L",
        color: Tone::Blue,
        sender: "Linear",
        date: "7:30",
        subject: "3 issues assigned",
        preview: "NIM-214 Command palette fuzzy matching, HAL-219 Snooze",
    },
    Mail {
        initials: "EB",
        color: Tone::Pink,
        sender: "Elena Brooks",
        date: "7:02",
        subject: "Moodboard",
        preview: "Pulled a few references for the aurora wallpaper and the color palette.",
    },
    Mail {
        initials: "DO",
        color: Tone::Gray,
        sender: "Daniel Osei",
        date: "Wed",
        subject: "Contract v3",
        preview: "Clause 4.2 updated per legal. Ready to countersign when you are.",
    },
    Mail {
        initials: "GC",
        color: Tone::Blue,
        sender: "Google Calendar",
        date: "Wed",
        subject: "Design crit moved",
        preview: "Now Thursday 2:00 PM, Studio B. Agenda attached.",
    },
    Mail {
        initials: "N",
        color: Tone::Orange,
        sender: "Notion",
        date: "Tue",
        subject: "Weekly digest",
        preview: "12 pages updated, 4 new comments in Roadmap 2027.",
    },
    Mail {
        initials: "LS",
        color: Tone::Mint,
        sender: "Lumen Studio",
        date: "Mon",
        subject: "Invoice #042",
        preview: "",
    },
];
