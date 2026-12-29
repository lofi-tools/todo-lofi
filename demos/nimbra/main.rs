use base64::{Engine, engine::general_purpose::STANDARD};
use dioxus::{
    desktop::{self, Config, LogicalSize, WindowBuilder},
    prelude::*,
};

#[cfg(target_os = "macos")]
mod capture;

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
    for (family, weight, font) in [
        (
            "Geist",
            400,
            include_bytes!("assets/Geist-Regular.woff2").as_slice(),
        ),
        (
            "Geist",
            500,
            include_bytes!("assets/Geist-Medium.woff2").as_slice(),
        ),
        (
            "Geist",
            600,
            include_bytes!("assets/Geist-SemiBold.woff2").as_slice(),
        ),
        (
            "Mono",
            500,
            include_bytes!("assets/GeistMono-Medium.woff2").as_slice(),
        ),
    ] {
        css.push_str(&format!("@font-face{{font-family:{family};font-weight:{weight};src:url(data:font/woff2;base64,{})}}",STANDARD.encode(font)));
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
            (!unread() || *index < 3)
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
                    } else if (!event.ctrlKey && event.key === '/' && event.target.tagName !== 'INPUT') {
                        event.preventDefault();
                        document.querySelector('input')?.focus();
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
    rsx! {
        style { "{css}" }
        div { dangerous_inner_html: include_str!("assets/icons.svg") }
        main {
            if sidebar() {
                aside {
                    header {
                        button {
                            class: "toggle",
                            aria_label: "Hide sidebar",
                            onclick: move |_| {
                                search.set(String::new());
                                sidebar.set(false);
                            },
                            Icon { name: "panel-left" }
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
                        label {
                            Icon { name: "search" }
                            input {
                                aria_label: "Search mail",
                                placeholder: "Search mail",
                                oninput: move |event| search.set(event.value()),
                            }
                            kbd { "/" }
                        }
                        button {
                            class: "all",
                            r#type: "reset",
                            onclick: move |_| {
                                search.set(String::new());
                                unread.set(false);
                                selected.set(0);
                            },
                            Icon { name: "inbox" }
                            "All inboxes"
                            small { "3" }
                        }
                    }
                    nav { aria_label: "Mail navigation", tabindex: "0",
                        for (title, items) in GROUPS.iter().copied() {
                            details { open: true,
                                summary {
                                    "{title}"
                                    Icon { name: "chevron-down" }
                                }
                                for &(icon, text, count) in items {
                                    div { class: "entry",
                                        if icon.len() == 1 {
                                            Avatar {
                                                initials: icon,
                                                color: account_color(icon),
                                            }
                                        } else {
                                            Icon { name: icon }
                                        }
                                        "{text}"
                                        small { "{count}" }
                                    }
                                }
                            }
                        }
                        details { open: true,
                            summary {
                                "Labels"
                                Icon { name: "chevron-down" }
                            }
                            for (name, color) in LABELS.iter().copied() {
                                div { class: "entry mail-label", style: "--label-color: {color}",
                                    Icon { name: "tag" }
                                    "{name}"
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
                        Avatar { initials: "MK", color: "purple" }
                        div {
                            strong { "Settings" }
                            div { "mira@northwind.studio" }
                        }
                        Icon { name: "settings" }
                    }
                }
            }
            section {
                header {
                    if !sidebar() {
                        button {
                            aria_label: "Show sidebar",
                            onclick: move |_| sidebar.set(true),
                            Icon { name: "panel-left" }
                        }
                    }
                    button {
                        class: "tab",
                        aria_pressed: !unread(),
                        onclick: move |_| unread.set(false),
                        Icon { name: "inbox" }
                        "All"
                    }
                    button {
                        class: "tab",
                        aria_pressed: unread(),
                        onclick: move |_| {
                            unread.set(true);
                            if selected() >= 3 {
                                selected.set(0)
                            }
                        },
                        Icon { name: "mail-open" }
                        "Unread"
                        small { "3" }
                    }
                    div {
                        class: "drag",
                        onmousedown: |_| desktop::window().drag(),
                    }
                    Icon { name: "pencil" }
                    "Compose"
                }
                div { class: "list",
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
                        button {
                            class: "message",
                            aria_pressed: current == Some(index),
                            onclick: move |_| selected.set(index),
                            if index < 3 {
                                i {}
                            }
                            Avatar { initials: mail.initials, color: mail.color }
                            div { class: "description",
                                time { "{mail.date}" }
                                strong { "{mail.sender}" }
                                b { "{mail.subject}" }
                                span { "{mail.preview}" }
                            }
                        }
                    }
                    div { class: "empty", "No matching messages" }
                }
            }
            article {
                header {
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
                    button {
                        aria_label: "Previous message",
                        disabled: previous.is_none(),
                        onclick: move |_| {
                            if let Some(index) = previous {
                                selected.set(index)
                            }
                        },
                        Icon { name: "chevron-up" }
                    }
                    button {
                        aria_label: "Next message",
                        disabled: next.is_none(),
                        onclick: move |_| {
                            if let Some(index) = next {
                                selected.set(index)
                            }
                        },
                        Icon { name: "chevron-down" }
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

#[component]
fn Icon(name: &'static str) -> Element {
    rsx! {
        svg { "aria-hidden": "true",
            r#use { href: "#{name}" }
        }
    }
}
#[component]
fn Avatar(initials: &'static str, color: &'static str) -> Element {
    rsx! {
        span { class: "avatar {color}", "{initials}" }
    }
}
#[component]
fn Thread() -> Element {
    rsx! {
        div { class: "thread",
            h1 { "Q4 launch plan, final review" }
            div { class: "prior",
                Avatar { initials: "MK", color: "purple" }
                strong { "Mira Kovač" }
                "First pass of the deck. Timeline still says Nov 28, fixing now."
                time { "Tue" }
            }
            div { class: "sender",
                Avatar { initials: "JR", color: "mint" }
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
                    for (name, meta, icon) in [
                        ("Q4-Launch-Plan.pdf", "PDF · 4.2 MB", "file-text"),
                        ("Pricing-tiers.fig", "FIG · 1.1 MB", "file"),
                    ]
                    {
                        div { class: "file",
                            span {
                                Icon { name: icon }
                            }
                            div {
                                b { "{name}" }
                                "{meta}"
                            }
                            Icon { name: "eye" }
                            Icon { name: "download" }
                        }
                    }
                }
            }
        }
    }
}

fn account_color(icon: &str) -> &'static str {
    if icon == "M" { "purple" } else { "mint" }
}

type Entry = (&'static str, &'static str, &'static str);
const GROUPS: &[(&str, &[Entry])] = &[
    (
        "Accounts",
        &[
            ("M", "mira@northwind.studio", "3"),
            ("H", "hello@northwind.studio", ""),
        ],
    ),
    (
        "Split inbox",
        &[
            ("inbox", "Inbox", "3"),
            ("users", "Primary", ""),
            ("bell", "Updates", "2"),
            ("tag", "Promotions", ""),
            ("newspaper", "Social", ""),
        ],
    ),
    (
        "Mailbox",
        &[
            ("star", "Starred", ""),
            ("activity", "Important", ""),
            ("clock", "Snoozed", "3"),
            ("bell", "Reminders", "2"),
            ("pencil", "Drafts", "1"),
            ("send", "Sent", ""),
            ("check", "Done", ""),
            ("archive", "All Mail", ""),
            ("ban", "Spam", ""),
            ("trash", "Trash", ""),
        ],
    ),
];

const LABELS: &[(&str, &str)] = &[
    ("Blocked", "var(--purple)"),
    ("Clients", "#62b0ff"),
    ("Follow up", "#ff947b"),
    ("Later", "#f7bf5e"),
    ("Receipts", "#51d5a5"),
    ("Travel", "#eb82bc"),
];

struct Mail {
    initials: &'static str,
    color: &'static str,
    sender: &'static str,
    date: &'static str,
    subject: &'static str,
    preview: &'static str,
}
const MAIL: &[Mail] = &[
    Mail {
        initials: "JR",
        color: "mint",
        sender: "Jonah Reyes",
        date: "9:41",
        subject: "Q4 launch plan",
        preview: "Attached the deck with the updated timeline. Can you sign off?",
    },
    Mail {
        initials: "S",
        color: "gray",
        sender: "Stripe",
        date: "9:12",
        subject: "November payout",
        preview: "€24,180.00 arrives Nov 22 in the account ending 4421.",
    },
    Mail {
        initials: "AP",
        color: "orange",
        sender: "Ana Petrović",
        date: "8:47",
        subject: "Lisbon offsite",
        preview: "Flights booked. Everyone lands Thursday afternoon.",
    },
    Mail {
        initials: "L",
        color: "blue",
        sender: "Linear",
        date: "7:30",
        subject: "3 issues assigned",
        preview: "NIM-214 Command palette fuzzy matching, HAL-219 Snooze",
    },
    Mail {
        initials: "EB",
        color: "pink",
        sender: "Elena Brooks",
        date: "7:02",
        subject: "Moodboard",
        preview: "Pulled a few references for the aurora wallpaper and the color palette.",
    },
    Mail {
        initials: "DO",
        color: "gray",
        sender: "Daniel Osei",
        date: "Wed",
        subject: "Contract v3",
        preview: "Clause 4.2 updated per legal. Ready to countersign when you are.",
    },
    Mail {
        initials: "GC",
        color: "blue",
        sender: "Google Calendar",
        date: "Wed",
        subject: "Design crit moved",
        preview: "Now Thursday 2:00 PM, Studio B. Agenda attached.",
    },
    Mail {
        initials: "N",
        color: "orange",
        sender: "Notion",
        date: "Tue",
        subject: "Weekly digest",
        preview: "12 pages updated, 4 new comments in Roadmap 2027.",
    },
    Mail {
        initials: "LS",
        color: "mint",
        sender: "Lumen Studio",
        date: "Mon",
        subject: "Invoice #042",
        preview: "",
    },
];
