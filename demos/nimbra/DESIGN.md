---
version: alpha
name: Nimbra
description: Compact dark inbox for desktop
colors:
  canvas: "#0E0E14"
  paper: "#F5F3EF"
  text: "#B5B3BF"
  quiet: "#92909E"
  accent: "#897AFF"
  selected: "#1E1C31"
typography:
  interface:
    fontFamily: Geist
    fontSize: 13px
    fontWeight: 400
  reading:
    fontFamily: Geist
    fontSize: 15px
    lineHeight: 26px
    fontWeight: 400
rounded:
  control: 8px
  card: 12px
spacing:
  row: 10px
  gutter: 18px
components:
  list-item:
    backgroundColor: "{colors.selected}"
    textColor: "{colors.paper}"
    rounded: "{rounded.card}"
---
# Overview

Mount one `Theme` around the view. It loads the local Geist fonts and Lucide
sprite. [Theme CSS](ui/theme.css) owns the visual values. The host supplies
the data, callbacks, window insets and pane geometry.

## Colors

Use paper for headings and message copy, text for navigation, and quiet
for previews and metadata. Purple marks keyboard focus and unread items.
Pair each colored tag with a visible name.

## Typography

Use Geist Medium for controls and Semibold for sender names. Reserve Geist
Mono for timestamps, counts and uppercase group labels. Keep the larger
reading style selectable.

## Layout

Keep the search field and reset action above `ScrollNav`. Keep the account
footer below it. The bottom padding equals the fade height so the last
label can scroll fully into view. Place one `Toolbar` in each pane and
share the header height measured from AppKit.

## Elevation & Depth

Use a tinted sidebar, thin dividers and filled selections. The native
window supplies the outer corners and shadow.

## Shapes

Keep single-line fields and action buttons near the 32px control height. Use circular avatars, rounded controls and larger corner radii for
selectable rows and file tiles. Choose compact avatars for account rows.

## Components

| Component | Contract |
| --- | --- |
| Button | Choose Primary, Secondary (default), Ghost or Danger. Supply visible children and a click handler. |
| TextField, TextArea | Supply a label and current value. Update the value from the input callback. |
| Select | Pass native option children. The change callback returns the selected string. |
| Checkbox, Switch | Bind checked state to a boolean. Use a switch for an immediate setting. |
| Radio | Share a name inside a labeled fieldset and select by value. |
| Card, Divider | Group related content and separate sections. |
| Badge, Notice | Use a badge for short metadata and a status notice for live feedback. |
| SegmentedControl | Supply a unique group name, accessible label and distinct option strings. Bind the value to one of the options. |
| Pagination | Use one-based page numbers. Zero pages hides the navigation. Reset the page when filtering. |
| Slider | Supply whole-number bounds and update the controlled value on input. |
| Progress | Pass the completed count and total. Both stay visible alongside the bar. |
| AvatarGroup | Supply a group label naming the people shown by the decorative avatars. |
| EmptyState | Describe why the list is empty and how to get results when applicable. |
| Kbd | Show the key for an existing shortcut. The host handles the key event. |
| Table, SortHeader | Supply header cells and keyed rows. Pass a direction only to the active sort header. Keep the sort order in the caller. |
| ToggleButton | Supply an icon and a stable accessible name. The pressed state represents a reversible choice. |
| Status | Pair a short visible label with a colored dot. |
| DialogTrigger, Dialog | Pair one trigger and one dialog with the same unique ID. Render dialogs outside tables so WebKit exposes the dialog contents to assistive technology. |
| DescriptionList | Supply term and value pairs for record details. |
| Fieldset | Give related inputs a legend and disable the group together when necessary. |
| Tag, TagGroup | Supply unique labels and a tone. A single tag can offer removal. A group can expand beyond its visible limit. |
| TagsInput | Provide a unique input ID, visible label and controlled list. Add or Enter trims whitespace and rejects duplicates ignoring case. |
| SwatchPicker | Provide a unique radio group name. The selected tone has a check mark and each swatch has a spoken name. |
| NumberInput | Choose inclusive nonnegative integer bounds. Valid changes update immediately. Out-of-range whole numbers are clamped on blur. |
| Tabs | Supply a unique ID, accessible label and an ordered list of TabItem values. Each item takes an icon, label and panel. Inactive panels stay mounted to preserve edits. |
| ButtonGroup | Give related actions a shared accessible label. Each button keeps its own tab stop. |
| AccordionItem | Use a shared group name for mutually exclusive disclosures. Omit the group for independent items. Set expanded for the initial open item. |
| KeyChord | Supply the keys pressed together, in order. The host implements the shortcut. |
| DateField, TimeField | Pass a local date (`YYYY-MM-DD`) or time (`HH:MM`). The native editor uses the system locale. An empty value indicates an incomplete field. |
| SelectableCard | Provide a label, description and checked state. Set the same `radio_group` on mutually exclusive options inside a Fieldset. Omit it for independent checkboxes. |
| Toast | Place near the affected content. Supply a status message, action and dismiss handler. The caller controls its lifetime so an undo action can stay available. |
| ActionMenu, MenuItem | Give the menu a unique ID and visible label. Supply MenuItem actions. Use arrow keys, Home and End to move between actions. Escape dismisses the menu. |
| Popover | Supply a unique ID, icon, label and supplementary content. Close with the close button, Escape or an outside click. |
| Tooltip | Give an icon action a short label. It serves as the accessible name and appears on hover or keyboard focus. |
| Banner | Pair an icon and title with explanatory text. Enable dismissal for optional information. |
| Theme, Toolbar | Scope assets and styles, then align header children. |
| Icon, Avatar | Render decorative SVG symbols and initials beside text. Choose a Tone and avatar size explicitly when needed. |
| IconButton | Supply a label, icon and click handler. Disable unavailable actions. |
| FilterButton | Pass pressed state from the active filter. Counts are optional. |
| SearchField, ResetButton | Share a form. The browser clears the input and the host resets derived state. |
| ScrollNav, Collapsible, NavItem | Compose a labeled scroll region from independent disclosure groups. Supply an icon or avatar in the leading slot. |
| ItemList, ListItem | Supply empty copy, headings and selectable rows. Marking a row is independent of selection. |
| FileTile | Supply metadata, icon, tone and trailing actions. Compact width is independent of tile order. |

```rust
rsx! {
    Theme {
        ScrollNav { label: "Projects",
            Collapsible { title: "Labels",
                NavItem {
                    label: "Travel",
                    leading: rsx! { Icon { name: "tag", tone: Tone::Pink } },
                }
            }
        }
    }
}
```

## Do's and Don'ts

Keep active state in the caller and let the component expose it to assistive
technology. Use plain icons for visual examples without handlers. Avoid
position-dependent color rules and avoid embedding the desktop background.
