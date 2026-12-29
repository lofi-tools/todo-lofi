# Nimbra inbox demo

Run from the repository root on macOS. This crate uses a separate lockfile because
the Tauri demo pins an incompatible version of cocoa.

```sh
nimbra
```

The sample inbox opens on the Q4 launch plan. Press / to search, select Unread
to filter, use the arrows to step through messages, or choose All inboxes to reset.
Only the launch thread has a full message body. The other messages show previews.
Mail actions and attachment controls are visual examples with no backend.

## Pixel comparison

```sh
nimbra --compare
```

The comparison waits for fonts and layout, captures the desktop WKWebView,
and exits. The 992 × 617 point window needs a 2× display for the supplied
1984 × 1234 fixture. Pass a PNG path after `--compare` to override
`fixtures/inbox.png`. The app uses that image only for measurement.

Check `.cache/nimbra/actual.png` and `.cache/nimbra/diff.png`. The latter
shows absolute channel differences amplified fourfold. The terminal prints
mean absolute RGB error and the percentage of pixels where any channel differs
by more than 10. Smaller values indicate closer matches. Rendering or size
errors fail the command. Differences are reported without a pass threshold.
Edit the components or CSS and rerun the same command to compare again.

Geist webfonts come from the Nimbra reference checkout at 1e94e66,
under assets/fonts/view. The SVG symbols are adapted from lucide-solid 1.47.0.
Both licenses are included in assets.
