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
Both licenses are included in assets.
