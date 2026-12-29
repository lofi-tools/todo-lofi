mod controls;
mod data_display;
mod labels;
mod navigation;
pub use controls::*;
pub use data_display::*;
pub use labels::*;
pub use navigation::*;

use base64::{Engine, engine::general_purpose::STANDARD};
use dioxus::prelude::*;

fn stylesheet() -> String {
    let mut css = include_str!("theme.css").to_owned();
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
pub fn Theme(children: Element) -> Element {
    rsx! {
        Assets {}
        div { class: "nimbra", {children} }
    }
}

#[component]
fn Assets() -> Element {
    let css = use_hook(stylesheet);
    rsx! {
        style { "{css}" }
        div { dangerous_inner_html: include_str!("assets/icons.svg") }
    }
}

#[component]
pub fn Toolbar(children: Element) -> Element {
    rsx! {
        header { class: "toolbar", {children} }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Gray,
    Mint,
    Purple,
    Orange,
    Blue,
    Pink,
    Gold,
    Coral,
}

impl Tone {
    fn class(self) -> &'static str {
        match self {
            Self::Gray => "gray",
            Self::Mint => "mint",
            Self::Purple => "purple",
            Self::Orange => "orange",
            Self::Blue => "blue",
            Self::Pink => "pink",
            Self::Gold => "gold",
            Self::Coral => "coral",
        }
    }
}

#[component]
pub fn Icon(name: &'static str, tone: Option<Tone>) -> Element {
    let tint = tone.map(Tone::class).unwrap_or_default();
    rsx! {
        svg { class: "icon {tint}", "aria-hidden": "true",
            r#use { href: "#{name}" }
        }
    }
}

#[component]
pub fn Avatar(initials: String, color: Tone, #[props(default)] compact: bool) -> Element {
    let tint = color.class();
    rsx! {
        span {
            class: "avatar {tint}",
            class: if compact { "compact" },
            aria_hidden: "true",
            "{initials}"
        }
    }
}

#[component]
pub fn IconButton(
    icon: &'static str,
    label: String,
    #[props(default)] disabled: bool,
    onclick: EventHandler<MouseEvent>,
) -> Element {
    rsx! {
        button {
            class: "icon-button",
            r#type: "button",
            aria_label: label,
            disabled,
            onclick,
            Icon { name: icon }
        }
    }
}

#[component]
pub fn FilterButton(
    icon: &'static str,
    label: String,
    count: Option<usize>,
    pressed: bool,
    onclick: EventHandler<MouseEvent>,
) -> Element {
    rsx! {
        button {
            class: "filter",
            r#type: "button",
            aria_pressed: pressed,
            onclick,
            Icon { name: icon }
            "{label}"
            if let Some(count) = count {
                small { "{count}" }
            }
        }
    }
}

#[component]
pub fn SearchField(
    label: String,
    shortcut: Option<String>,
    oninput: EventHandler<FormEvent>,
) -> Element {
    rsx! {
        label { class: "search-field",
            Icon { name: "search" }
            input { aria_label: "{label}", placeholder: "{label}", oninput }
            if let Some(key) = shortcut {
                Kbd { "{key}" }
            }
        }
    }
}

#[component]
pub fn ResetButton(
    label: String,
    icon: &'static str,
    count: usize,
    onclick: EventHandler<MouseEvent>,
) -> Element {
    rsx! {
        button { class: "reset", r#type: "reset", onclick,
            Icon { name: icon }
            "{label}"
            small { "{count}" }
        }
    }
}

#[component]
pub fn Collapsible(title: String, children: Element) -> Element {
    rsx! {
        details { class: "collapsible", open: true,
            summary {
                "{title}"
                Icon { name: "chevron-down" }
            }
            {children}
        }
    }
}

#[component]
pub fn NavItem(label: String, count: Option<usize>, leading: Element) -> Element {
    rsx! {
        div { class: "entry",
            {leading}
            "{label}"
            if let Some(count) = count {
                small { "{count}" }
            }
        }
    }
}

#[component]
pub fn ScrollNav(label: String, children: Element) -> Element {
    rsx! {
        nav { class: "scroll-nav", aria_label: label, tabindex: "0", {children} }
    }
}

#[component]
pub fn ItemList(empty: String, children: Element) -> Element {
    rsx! {
        div { class: "item-list",
            {children}
            EmptyState { "{empty}" }
        }
    }
}

#[component]
pub fn ListItem(
    title: String,
    subtitle: String,
    description: String,
    timestamp: String,
    leading: Element,
    selected: bool,
    #[props(default)] marked: bool,
    onclick: EventHandler<MouseEvent>,
) -> Element {
    rsx! {
        button {
            class: "list-item",
            r#type: "button",
            aria_pressed: selected,
            onclick,
            if marked {
                i {}
            }
            {leading}
            div { class: "description",
                time { "{timestamp}" }
                strong { "{title}" }
                b { "{subtitle}" }
                span { "{description}" }
            }
        }
    }
}

#[component]
pub fn FileTile(
    name: String,
    metadata: String,
    icon: &'static str,
    #[props(default)] compact: bool,
    tone: Tone,
    children: Element,
) -> Element {
    let tint = tone.class();
    rsx! {
        div { class: "file", class: if compact { "compact" },
            span { class: "{tint}",
                Icon { name: icon }
            }
            div {
                b { "{name}" }
                "{metadata}"
            }
            {children}
        }
    }
}
