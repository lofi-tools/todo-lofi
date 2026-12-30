use dioxus::prelude::*;
use nimbra_ui::Theme;

fn main() {
    dioxus::launch(app);
}

fn app() -> Element {
    rsx! {
        Theme {
            h1 { "Inbox" }
        }
    }
}
