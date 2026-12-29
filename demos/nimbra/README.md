# Nimbra inbox demo

Run from the repository root on macOS. This crate uses a separate lockfile because
the Tauri demo pins an incompatible version of cocoa.

```sh
nimbra
```

The sample inbox opens on the Q4 launch plan. Press / to search, select Unread
to filter, use the arrows to step through messages, or choose All inboxes to reset.
Press Control-Q to quit, including while typing in the search field.
Only the launch thread has a full message body. The other messages show previews.
Mail actions and attachment controls are visual examples with no backend.

## Pixel comparison

```sh
nimbra --compare
```

The comparison waits for fonts and layout, checks that the three native buttons
align with the header controls within half a point, captures the desktop
WKWebView, and exits. The window opens at 1320 × 821 points. AppKit draws the rounded
corners, shadow and window buttons outside the WebKit capture. Inspect those
in the running app.

The raw capture retains the display resolution. For the original 1984 × 1234
fixture, the comparison resizes a copy of the default 1× or 2× capture.
The diff includes changes in text sizing and the absence of the native frame.
Pass a PNG path after `--compare` to use a different reference, such as a
previous raw capture at the same resolution.

Check `.cache/nimbra/actual.png` and `.cache/nimbra/diff.png`. The latter
shows absolute channel differences amplified fourfold. The terminal prints
mean absolute RGB error and the percentage of pixels where any channel differs
by more than 10. Smaller values indicate closer matches. Rendering or size
errors fail the command. Differences are reported without a pass threshold.
Edit the components or CSS and rerun the same command to compare again.

Geist webfonts come from the Nimbra reference checkout at 1e94e66,
under assets/fonts/view. The SVG symbols are adapted from lucide-solid 1.47.0.
Both licenses are included in `ui/assets`.

## Components

The [design system](DESIGN.md) lives in the local `nimbra-ui` workspace member.
Run `nimbra --components` for an interactive sample digest with local preview,
disabled states and reset. Scroll down to Message review to mark sample messages,
filter by status and change the page size. Progress covers all nine messages.
In Message table, select Sender or Subject to sort. Star a row and change
the sort order to see how its state follows the message. Select a subject
to open a preview. Close or Escape returns focus to the subject.
In Message labels, type a label and press Enter or select Add. Choose a color,
change the number of visible labels, and expand the rest in Label preview.
The gallery keeps changes in memory and never reads or sends real mail.

Use `ui/ui.rs`, `ui/controls.rs` `ui/data_display.rs` and `ui/labels.rs` for component APIs and `ui/theme.css` for tokens and component
styles. Window geometry, inbox state and the three-pane layout live in
`main.rs` and `screen.css`.

### Design references

The label editor combines duplicate checks from [Ark UI Tags Input](https://ark-ui.com/docs/components/tags-input),
grouped inputs from [Park UI Fieldset](https://park-ui.com/docs/components/fieldset)
and optional removal controls inspired by [Astryx Token](https://github.com/meta/astryx/blob/main/packages/core/src/Token/Token.tsx).

The message table uses separate header and body content inspired by
[Park UI Table](https://park-ui.com/docs/components/table). Stars follow
[Ark UI Toggle](https://ark-ui.com/docs/components/toggle) with a caller-owned
pressed state. The [Astryx dialog implementation](https://github.com/meta/astryx/blob/main/packages/core/src/Dialog/Dialog.tsx)
informed the focus behavior. WebKit handles modal isolation and Escape.

The review example draws on [Ark UI pagination](https://ark-ui.com/docs/components/pagination)
and [slider](https://ark-ui.com/docs/components/slider) for caller-owned values,
[Park UI progress](https://park-ui.com/docs/components/progress) for a visible count
alongside the bar, and the [Astryx segmented control](https://github.com/meta/astryx/blob/main/packages/core/src/SegmentedControl/SegmentedControl.tsx)
for single selection in a labeled radio group.

- [Ark UI Accordion](https://ark-ui.com/docs/components/accordion),
  [Toggle Group](https://ark-ui.com/docs/components/toggle-group),
  [Avatar](https://ark-ui.com/docs/components/avatar) and
  [Scroll Area](https://ark-ui.com/docs/components/scroll-area) demonstrate
  splitting a widget into parts and exposing its state. Nimbra uses native
  disclosure elements for independent groups and lets the inbox supply selection
  state. The navigation scrolls natively and owns its fade.
- [Park UI Avatar](https://park-ui.com/docs/components/avatar) and
  [Card](https://park-ui.com/docs/components/card) use shared recipes for
  styled parts. [Icon Button](https://park-ui.com/docs/components/icon-button)
  specializes the button API. Nimbra pairs Rust properties with scoped CSS
  and lets callers supply leading content and file actions.
- [Astryx](https://astryx.atmeta.com/components) groups actions, navigation
  and data display in a themed library. Its [IconButton](https://github.com/meta/astryx/blob/main/packages/core/src/IconButton/IconButton.tsx)
  specializes Button, [Toolbar](https://github.com/meta/astryx/blob/main/packages/core/src/Toolbar/Toolbar.tsx)
  arranges content and manages focus, and [Avatar](https://github.com/meta/astryx/blob/main/packages/core/src/Avatar/Avatar.tsx)
  handles size and fallback content. Nimbra uses a layout-only header with
  native button tab order because some demo actions are decorative.
- The repository's [Solid components](../../libs/web-design-system/src/components/styled)
  informed the required icon-button label and decorative avatar initials.
  The Dioxus library has no JavaScript framework dependencies.
