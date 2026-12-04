# Shepherd workspace UI decisions

This document records the agreed layout, controls, and interaction details for
the Shepherd desktop shell. Use it alongside the [master specification](./master-spec.md)
when implementing the [remaining tasks](../todo.md). Where an earlier sketch
differs on an element covered here, follow this document.

Keep these decisions when adding features. Ask the user before substantially
changing a covered element's placement, visual hierarchy, controls, or default
behaviour, unless the user already requested that change. Fixes and additions
that preserve these decisions can proceed. The measurements below describe the
current layout and give future changes a point of comparison.

## Window and workspace frame

- Group the Projects sidebar, conversation pane, and context multipane in one
  rounded wrapper. Use a slightly lighter surface than the surrounding window
  and a subtle border. The current wrapper radius is 10 px.
- Place a slim icon rail to the left, outside the wrapper. The rail and the
  Previous and Next control group share a 52 px width and 6 px padding. The
  rail currently has placeholder icons for Workspace and Conversations.
  Previous and Next navigate screen history, including project conversations, inspector tabs, and settings sections. Settings includes a Back to app button above a larger heading with space above it.
- **Search tasks** sits immediately after Previous and Next in the window
  header. It has a magnifier inside the field and shows the current shortcut
  as individually bordered, muted keycaps with small text, tight spacing and
  minimal horizontal padding and
  a very dim background when collapsed. The field expands
  with an ease transition on focus. The default is Command-Shift-F on macOS
  or Ctrl-Alt-F on Linux. Ranked matches from every project appear underneath
  the field with the task, project and a highlighted snippet. Up and Down
  move between results, Enter opens one, and Escape collapses the field and
  restores focus. Opening a result scrolls to and focuses
  its transcript row and highlights the matching text. Archived tasks can open
  directly from search while their sidebar visibility preference stays intact.
- **Command palette** in the icon rail opens an app-styled search dialog.
  Command-K on macOS or Ctrl-Shift-K on Linux opens it from the keyboard.
  Results show the command, its category, the current shortcut, and any
  reason it is unavailable. Up and Down move between results, Enter runs the
  selected command, and Escape restores focus. The project and task switchers
  use the same dialog. **Send next key to terminal** restores the terminal
  input that opened the palette and gives it the next key before normal
  shortcut routing resumes.
- On macOS, show the native window controls on the app's surface, with the
  title hidden. Put Previous and Next directly to their right on the same
  horizontal line, centred vertically in a 42 px header. The free header space
  is draggable. Quit uses the system window or app controls.
- Use one window grid for the header, workspace, and footer. The header and
  workspace share columns through CSS subgrid. The navigation, conversation,
  and inspector sections of the header share the window background. Short
  vertical dividers in the header align with the internal pane boundaries.
- Disable automatic spelling correction, spellcheck, and inline writing
  predictions in Shepherd's own text fields, including the composer.
- Place the optional inspector on the right. Place **Conversation**, **Terminals** and
  **Preview** in the middle section's header. Place **Review** and **Files** in
  the right header.
  Open the conversation in the middle by default. **Terminals** and
  **Preview** each replace the conversation in the middle pane when selected.
  The **Conversation** icon returns to the current conversation and its draft.
  Start with the inspector closed. **Review** or **Files** opens it on that
  tab. **Toggle inspector** closes it or reopens the last selected right tab.
  The middle pane expands into the space when the inspector closes.
  Right-align the inspector icons in the window header so opening, closing
  or resizing the inspector leaves the icons in place.
  Give each icon an accessible name and tooltip. Use Left and Right to switch
  between available tabs. Disable **Review** when the current task has no
  changes to review. If Review is selected and its changes disappear, show
  Files. Show terminal and review attention as dots with accessible
  descriptions. Each tab group has one tab stop. The active terminal panel
  follows its header control in the Tab sequence.
  Settings replaces the Projects sidebar, conversation, and inspector; the
  inspector tabs and resize control are hidden until Settings closes. The wider
  settings navigation contains the heading and a search field; the settings
  content starts at the top and searches include setting names and shortcuts.
  In Terminals, keep the selected task's read-only Codex command output
  alongside the interactive terminal panes. Follow the latest command by
  default and let the user select an earlier command without shifting focus
  when new output arrives.
  Show a folder in project-shared terminal rows and headers. Task terminals
  display their title. The Freebuff row uses the composer's Freebuff brand mark
  (`FreebuffMark`). Keep the scope and view state out of the row
  text: name it in the row's tooltip instead. A static **Terminals** heading
  shares its row with a segmented **Both / Project / Task** filter and the
  icon-only **New terminal** button at the right. Stack the instance tabs
  vertically on the left, beside the terminal panes and splits. Up and Down
  move between tabs. Activating a tab focuses its terminal when it accepts input.
  The filter narrows the tabs and the panes; starting a terminal the filter
  hides returns it to **Both**.
  **New terminal** creates the selected scope; **Both**
  creates a task terminal and is disabled until a worktree exists. A task
  terminal can be shared with the project through **Share** in its header menu
  while retaining its working directory. The header menu also offers **Copy
  working directory** for task and project terminals. Open the same menu with
  the ellipsis button or by right-clicking the terminal tab or header.
  Terminal tabs omit the process lifecycle badge. Put agent tabs first and
  use the running agent’s icon in place of visible tab text. A subtle gray dot
  marks the idle prompt. Pulse a yellow glow while a command runs and show a
  red dot after a nonzero exit. Use shell-reported command boundaries and exit
  codes. A shell without command reporting has a neutral dot.
  When a task or project shell exits, remove its tab and pane. Delete its record
  and update the saved layout in one transaction. At startup, prune shells left
  over from the previous app run and preserve the selected inspector tab.
  Terminal list updates carry the matching saved layout in one snapshot. If an
  edit races a newer snapshot, reload it and automatically reapply safe actions
  without replacing concurrent pane changes.
  The segmented control is the reusable `SegmentedControl` component: a weak track
  with a strong selected option, no separate borders between options.
  Each task or project terminal has a drag handle. Dropping it on an edge of
  another terminal moves it to that side, with a preview of the resulting space;
  Escape cancels the drag. Alt and the arrow keys move a focused handle toward a
  neighbouring terminal. Preset arrangements remain available from the command
  palette. A close icon at the right of each terminal header terminates its
  process and removes its pane.
  Split from the pane rather than the toolbar: a full-height **+** on the right
  edge splits right and a full-width **+** on the bottom edge splits down. Reveal
  them while the pane is hovered or focused, keep them out of the Tab order, and
  keep the palette commands as the keyboard path.
  Show ACP terminals for the selected task as interactive **agent: <title>**
  panes. Use the same terminal input and a close control that stops the process
  and removes the pane. Agent panes also disappear when their processes exit.
  Terminal input focus accents the outer pane border, including its header.
  The terminal surface fills the card below its header with a small inset
  around the grid. When display scale changes, redraw the canvas at the new
  pixel density even if the terminal has no new output. Realign the bitmap
  whenever an idle pane moves or becomes visible. Keep the bitmap size and
  origin aligned to physical pixels while preserving the grid and text size.
  Show the project's running standalone Freebuff session as one **Freebuff** row
  in the Terminals list. The inspector tab shows an attention dot when the
  session exits in the background. The Freebuff conversation surface keeps the
  icon-only **Restart** control in its header, with a menu-card tooltip.
  Down from the Terminals tab focuses the first live pane's **Close terminal**
  button. Arrow keys on live pane header buttons move between adjacent live
  panes. Up from a pane with no live pane above it returns to the Terminals
  tab. Arrow keys in the terminal input go to the shell.
  Command-Shift-X on macOS or Ctrl-Shift-X on Linux opens copy mode with the
  current viewport selected. Escape returns to the shell. Tab or Shift-Tab
  from copy mode moves to another control. The off-screen Terminal output
  region continues to update while the copy selection stays fixed.
  On macOS, the current input source supplies printable Option characters,
  including Option+3 for `#` on the British layout. Option with a navigation
  key still sends a terminal chord.
  Resize the inspector at its left edge by dragging or with the arrow keys
  while the separator is focused. Save the chosen width with the task.
- In Files, use the shared segmented control to switch between **Files** and
  **Changes**. Put the task's merge control on the same row, and in Changes
  place an icon-only refresh button at the right end. Show only changed files in the same tree and icon style, with
  added and removed line counts per file and totals at the top. Keep the task
  Git card overlaid at the bottom with an upward shadow, its branch, worktree,
  and commit composer; show a PR only when one is attached. Show the last known
  branch and changed files for this checkout while fetching a fresh snapshot.
  If the refresh fails, keep the cached display and offer a retry. Enable Git
  actions only after a successful refresh. Its header shows the task branch
  with a branch icon, the base branch, and a compact Push control with the
  number of outgoing commits. The remote menu offers Fetch, fast-forward
  Pull, Push, and confirmed Force push with an explicit lease on the last
  observed remote tip. First push sets the upstream when one is missing. The merge control offers squash-merge or merge
  each commit. Its green fill is stronger when merging is available and muted
  when unavailable.
  Right-align the merge method menu with its button group. The commit message
  field fills the bottom of the Git card, separated by a single top divider.
  It has a fixed height and scrolls when the message overflows. Its bottom-row
  split button offers Commit and Amend and uses the selected Send accent,
  muted when the action is unavailable. Amending the tip still requires
  confirmation. Review offers
  a separate approval that keeps the task open; approve a clean committed tree,
  and require renewed approval if its commit changes. The merge also requires
  the existing Git safety checks.
  Show the selected task’s worktree in Files; when no task worktree is available,
  show the project root. Do not offer a root picker, and never use another
  project’s task when switching projects. Keep the task on its assigned branch
  and worktree; do not offer branch checkout or creation in the Git pane.
  Put the filename filter and settings
  gear on one row, with the gear at the right. Keep the gear transparent and
  borderless, with a subtle background only on hover.
  Show a small folder icon on
  each directory row without an expand caret. Expand folders in place on
  demand, keeping one open path and its ancestors while closing sibling
  branches with a short eased height transition. Show dotfiles by default; a
  gear opens a compact card beside the button with a global, persistent
  **Show dotfiles** toggle. Open text
  in a read-only, line-numbered viewer inside the inspector. **Find files**
  uses the app's themed input and filters filenames as the user types.
  Filtering starts as the user types.
  Use muted default text and Warm Charmed file type icons. Colour changed paths
  and their ancestor folders using the Aura Dark or One Light Git status colours
  for the active appearance. Let the tree use the available inspector height,
  with scrolling for longer lists. Show Git change badges beside visible paths and list deleted paths below the
  tree. Show Git-ignored files and folders in the active Zed theme's dim ignored
  colour, including monochrome icons; continue hiding `.shepherdignore` entries.
  Preload nearby folder levels with bounded concurrency so opening a folder does
  not briefly show an empty list. Refresh Git status and cached folders after a
  debounced workspace change. If the workspace watcher cannot start, report the
  error once and retry while the view remains subscribed; stop retrying when it
  closes.
  Put **Open in external editor** and **Reveal in file manager** above the file
  preview. **Open in Files** from a Git or Review diff selects and focuses the
  Files tab and opens the matching worktree file.
  Git and Review file rows expose their change status in words. Diff text is
  a named, keyboard-focusable region.
- Each project has its own settings pane with the project name and checkout
  path in the header. **Open config file** appears there when the repository
  supplies settings. Display **General**, **Worktrees & environment**,
  **Preview & services**, **Project actions**, and **Approvals** in that order.
  Align field labels and controls in two shared columns, separate sections
  with dividers, and use cards for repeatable commands, servers, and actions.
  The setup script field starts at two lines and grows with its content,
  leaving one blank line for typing. It has no manual resize control.
  Show which sections the repository manages, including partial overrides.
  Show the effective archived-task toggle with a reset action when overridden.
  Keep draft status, save controls, and the save shortcut with their section.
- Project settings include worktree setup and named project actions. Import a
  detected `.codex/environments/environment.toml` into Shepherd's project
  defaults and retain a hash of the source at import. If the source changes,
  offer to replace the imported copy; do not silently overwrite project edits.
  Run the saved setup script once in each new task worktree before starting
  the agent. If setup fails, keep the editable prompt in the same chat and
  show the error. The user can resend after correcting the script. Project
  actions run in task terminals. Platform-specific commands use the current
  platform.
- Settings save toggles and pickers when changed, and valid single-line fields
  on Enter or when focus leaves the field. A toast names the setting after
  saving. Scripts, command lists, and model preferences stay as drafts until
  the section's Save button or `⌘↵` (`Ctrl+Enter` outside macOS) is used.
  Leaving with edits opens **Unsaved edits** with **Save**, **Discard**, and
  **Keep editing**. Save writes the pending sections and leaves only after
  they succeed. Project settings supplied by the repository are read-only in
  Shepherd and offer **Open config file** for `.config/shepherd/settings.json`.
- A project can configure `worktree.setup` in Project settings or
  `.config/shepherd/settings.json`. Create the checkout and run its configured
  commands on Send, with a composer notice only if something fails.
  The editor groups the script toggle, ordered checkout commands, readiness
  check, launch wrapper, and setup terminal. Show checkout commands in
  execution order, one editable command line per row. Use the same input for
  the readiness check, launch wrapper, and setup terminal shell. An empty
  launch wrapper uses no wrapper, and an empty shell command uses the
  default shell. Parse shell quoting into literal arguments. Use an explicit shell invocation for pipelines or
  expansion. Preserve existing command names and required flags. The section
  saves as one unit.
  `afterCheckout` lists named argument arrays. Required steps must succeed
  before the agent starts. Optional failures appear in the terminal and setup
  continues. Successful checkout steps are recorded and skipped on retry.
  The optional `readinessCheck` runs before loading the environment.
  Run configured setup in a task terminal added to the Terminals list without
  changing the inspector tab. It is titled **Development environment setup**.
  The optional `setupTerminal` customizes its shell command and recovery
  instructions. A failure leaves the same
  terminal open so the user can fix the issue and retry. Preserve an unsent
  prompt and offer **Open setup terminal**.
  `launchWrapper` loads the exported environment once for the active worktree.
  New agent launches and task terminals use that environment in separate
  terminals. `SHEPHERD_AGENT` identifies the agent for project scripts. The
  project can set `useImportedSetup` to false to use its own checkout commands.
  In this case, the saved setup script is read-only and project actions remain
  editable unless the repository also manages the environment setting.
- Show foreground agent launches in the Terminals list from process startup.
  Show the agent's output in a read-only log pane. Keep protocol streams
  separate and keep ended launch scrollback available during the current app
  session. The development environment setup terminal stays interactive. Show
  historical captured output for imported setup commands in **Setup runs**.
- When the project has no preview URLs, list loopback HTTP URL suggestions for
  TCP listeners owned by its running terminal sessions. The user can select
  and save one or more suggestions. Offer **Project settings** to edit the URLs
  directly. The project can define `preview.url` and an additional `preview.urls`
  list. Values in the repository's `.config/shepherd/settings.json` take
  precedence over the corresponding saved values.
  Show a tab for each URL when there is more than one. Fill the middle pane with
  the selected preview and overlay the existing composer card at the bottom.
  Keep the chat header, transcript and branch and worktree labels out of Preview.
  Show the address, **Reload**, **Open in browser**,
  **Open annotation wrapper**, and **Project settings** above the sandboxed page.
  Project settings may define named preview commands and port variables. Opening
  Preview starts them once per task worktree, assigns available ports and passes
  all assigned variables to each command. A URL may use `${PORT}`. Keep these
  processes running when Preview closes; show startup failures and terminal output.
  Project and task rows show running-process counts that open a list with individual
  and scope-wide stop controls for these commands and ordinary terminals.
  The preview uses a separate origin from the shell so the project can load its
  own modules and assets. **Open annotation wrapper** opens a token-scoped
  loopback page in the external browser; it embeds the same preview URL and is
  not a proxy, so element selection remains in the in-app Preview tab. The
  wrapper is bound to the task selected when it opens. It submits the same
  bounded annotation batch as the in-app composer, and the shared validator
  rejects another origin, another task, or a replayed annotation ID.
  Annotation POSTs also require the wrapper's same-origin, `HttpOnly` claim
  cookie, so a copied wrapper URL cannot submit from another browser profile.
  Treat the wrapper URL as a local capability, not a shareable link.
  **Annotate** pauses interaction with the page so a click selects an element.
  Write a note and queue it in Preview. **Add to prompt** validates the queued
  annotations, then appends them as one ordered review block in the active
  composer, returns to the conversation and clears the queue. The block repeats each annotation's note as
  its instruction and includes the page, selector or screenshot, excerpt,
  bounds, computed styles and any source metadata. It tells the agent to locate
  and edit the front end and verify the result rather than only describe a plan.
  If the task is live, Send queues the block behind the current turn and the
  core delivers it as a separate user message once the turn settles; it is
  never injected into the active turn.
  If element selection is unavailable, show that status and offer a screenshot
  picker. **Screenshot note** also opens the picker directly. Choose an image
  captured in the browser and mark a point, then use the same note queue.
- Place the status bar below the wrapper on the window background. Its
  transparent, borderless surface keeps it visually separate from the panes.
  Show the running and review counts across projects. The review count toggles
  the sidebar filter and the macOS Dock badge mirrors the count.
  For a task worktree, show its current branch and changed file count as Git
  reports them. Show **Detached HEAD** when detached. The native title names
  the active project and adds a working-count suffix while any task is live.
- Show runtime errors in a temporary floating toast above the workspace. Provide
  **Error history** in the status bar to inspect earlier messages and their
  operation, timestamp, identifier, and diagnostic details. A damaged history
  record is identified in the list while readable records remain available;
  new records remain separate from an interrupted final record. Distinct
  operations and error chains remain separate even when their messages match,
  and nested aggregate causes retain their messages and codes.
  Keep the webview's deferred ResizeObserver notification in **Error history**
  without a toast. The webview retries delivery on a later frame.
- After restart, show a dismissible notice for previous process records whose
  identity matches or cannot be verified. Show the PID and inspection status,
  allow a recheck, and explain that a match may belong to another instance.
  If an agent leader has exited but its recorded group may still have members,
  identify that uncertainty in the notice rather than claiming a match.
- List archived worktrees that could not be collected at startup with their
  task, path, and reason in a dismissible notice.

## Projects sidebar and settings

- Use the left-aligned **Projects** heading in sentence case. Keep its compact,
  muted typography at 11.5 px, based on Herdr's **Spaces** heading. Place a
  borderless folder-plus icon in the same muted colour at the right end.
  It gains a background on hover. Its tooltip is **Add project** and it opens
  the project picker. The icon uses Herdr App's
  `defaults/mods/workspace-chrome/folder-plus.svg` from checkout `5b37363`.
- When the project list is empty, show a plus icon with **New project**, then
  **or import all from**, followed by one button per source. Left-align the
  prompt and buttons. **ChatGPT app** comes first and imports the local Codex
  workspace folders shown in the desktop app. Dim and disable sources that
  are unavailable or unimplemented. The current placeholders are OpenCode,
  Pi, Claude Code, and Freebuff. Keep the empty state free of explanatory copy
  above these controls.
- Anchor an icon-only **Settings** gear at the bottom of the left icon rail.
  Show a **Settings** hover card and highlight the active button. Opening
  Settings replaces the Projects sidebar, conversation, and inspector. The settings subnavigation
  groups controls under **Workspace**, **Projects**, **Agents**, **Appearance**, and
  **Keyboard shortcuts**.
  **Settings → Agents** shows detected harness CLIs and their paths in each agent's detail pane, including Codex in supported app bundles, and offers a refresh. Detection does not configure an integration.
  **Settings → Projects** provides project-wide add and import controls and
  lists every project in a subnavigation. Selecting a project opens its own
  settings, with the same controls for each project, without changing the active
  workspace project. Project-wide add and import controls stay on the overview.
  Setting labels and their inputs share a row across settings sections.
  Settings section headings match the Settings heading. **Settings → Agents**
  shows agents in the **Active agents** priority list, with a card following
  the pointer and animated movement. The moving card matches the original's
  size, content, and selected state. Alt-Up and Alt-Down reorder a focused card.
  Detected but unavailable harnesses appear in a separate section. Selecting a
  harness or its settings gear opens its settings and detected paths in a pane to
  the right. Selecting the same harness again or using the pane's close button
  closes it. For agents with model selection, the pane saves a default model for
  new conversations. Choose from the active project's catalog when available or
  enter a model ID in the searchable model picker. When the selected model
  advertises reasoning effort, the picker shows a slider below the model list.
  Explicit
  composer selections take precedence. The pane saves an optional, ordered
  list of fallback agents and models, with an effort for Codex entries.
  Kilo Code is shown as unimplemented, with muted
  text and grayscale icons, without an Add button. Offer supported, detected
  harnesses that are not already in the pool for addition. Detect the Antigravity app, its separate `agy` CLI, and Kilo CLI,
  including common Nix profile locations. Identify Codex from the ChatGPT app
  separately from a standalone installation.
  Display the last known detection results immediately in the list and detail
  pane. Recheck executable paths and versions in the background using one shared
  scan, with a manual refresh. A failed recheck keeps the row and its priority
  and adds a warning. The cache is stored outside settings.json.
  Probe discovered versions with a bounded check. Show an update recommendation
  for versions below the recorded baseline, and report unknown versions without
  blocking an agent. In the absence of documented integration minimums, the
  baseline is the current release recorded when Shepherd was updated; it is not
  a claim that older versions cannot work.
  Baselines recorded 2026-11-15: [Codex 0.169.0](https://github.com/openai/codex/releases/tag/rust-v0.169.0),
  [OpenCode 1.19.5](https://github.com/anomalyco/opencode/releases/tag/v1.19.5),
  [Pi 1.5.2](https://github.com/earendil-works/pi/releases/tag/v1.5.2),
  [Claude Code 2.1.325](https://github.com/anthropics/claude-code/releases/tag/v2.1.325),
  [Freebuff 0.2.36](https://www.npmjs.com/package/freebuff?activeTab=versions),
  [Antigravity app 2.32.1 and CLI 1.5.9](https://antigravity.google/docs/ide/extensions/acp), and
  [Kilo Code 7.8.27](https://github.com/Kilo-Org/kilocode/releases/tag/v7.8.27).
  A new conversation selects the first available agent in that order; the user
  can change the draft agent. If none is available, the draft remains editable
  and explains how to configure a harness. Priority is saved in `settings.json`.
- On first launch, the main pane offers detected harnesses for the agent pool.
  Mark unimplemented harnesses and let users opt into adding them. Continuing
  saves the choices and `onboarding.completed: true`; setting that key in
  `settings.json` skips onboarding for preconfigured installations.
- **Settings → Workspace** has an unchecked **Notify when tasks need input**
  option. Enabling it allows system notifications for new waits outside the
  focused task workspace. Review changes only affect the in-app indicators
  and Dock count.
- **Settings → Workspace** edits the app-wide attachment limit and terminal
  scrollback. The limit applies to all projects, and terminals read the
  scrollback setting at launch.
  **Reload settings** reads the settings file and lets users review pending
  changes if a value changed on disk.
- **Settings → Appearance** offers System, Light, and Dark, with System as the
  default. Compact density keeps the default spacing. Comfortable adds space
  between task rows and transcript entries and around inspector content.
  The terminal follows the active theme without a restart.
- **Settings → Keyboard shortcuts** shows the current binding for each
  command. **Edit** focuses a recorder, **Save shortcut** applies the chord
  immediately, and **Reset** restores the default. Escape cancels recording
  and returns focus to the Edit button. A conflict leaves the recorded chord
  visible. **Reload configuration** reads external keybinding edits.

### Add project picker

- Exclude `~/.claude`, `~/.codex`, and `~/ComfyUI-Installs` from the home scan
  before forming groups.
- Discover Git working trees with either a `.git` directory or a `.git` file
  containing a Git `gitdir:` marker, and stop the scan at each discovered
  repository.
- Report an unavailable scan root as an error, while skipping individual
  subdirectories that cannot be read.
- A background startup scan must not replace a later requested scan or hide a
  later scan failure.
- Use actual directory branches to group repositories. Enumerate siblings
  directly when they share a parent and there is no useful grouping. Collapse
  single-child chains and skip a sole top-level group so the next meaningful
  level is visible immediately. For example, if `src` is the only group after
  exclusions, show its children as the first rows.
- Expand the first group level by default. Open and close groups in place in
  the same list. Filtering matches repository names and paths across the tree
  and shows the matches as a flat list.

### Project rows and context cards

- Show a small line folder icon, project name, and an icon-only Compose action.
  Drag a project row to reorder projects, showing an insertion line and smoothly
  moving the other rows as the insertion point changes. Alt+Up and Alt+Down provide keyboard reordering. Persist
  the order in the database across restarts.
  Add a small branch badge to the folder for Git working trees. Use compact
  icons with light strokes. The text and icons share a colour. Use muted text
  for unselected projects and slightly brighter text for the selected project.
  Unselected rows rest on the sidebar's background with a transparent fill.
  A selected project has a subtle raised fill. When the active chat has its
  own visible row, give the chat row a stronger fill and heavier type. On devices with
  hover, reveal Compose when the pointer is over the row or a row button has
  keyboard focus. Compose opens a draft in that project.
- Show task rows beneath the selected project only when more than one task is
  visible after applying the archive filter, ordered newest to oldest by
  creation date. Clicking the project row opens its newest visible chat
  directly in the conversation pane. Clicking the selected project keeps
  its chat rows mounted. Reserve the expanded area for task rows. Compose stays
  on the project row and the archive switch stays in the context card.
  Snapshot updates keep existing project and chat rows mounted by ID.
  Streamed output updates the transcript without republishing unchanged
  sidebar rows.
- Keep the state word out of a task row: the leading state dot, waiting icon and
  **Needs review** badge carry it. Put an accent dot at the end of the row when
  the task received conversation output since it was last open, and clear it
  when the task opens. Clicking the active chat keeps its transcript and
  composer in place.
- While the status-bar review filter is active, show waiting-for-review tasks
  under each matching project, including a sole review task. Checkboxes and
  modifier-clicks select rows across projects. **Archive selected** shows the
  number of selected tasks in a confirmation dialog.
  If a selected task leaves review while the dialog is open, close the dialog
  and ask for a fresh confirmation of the remaining selection. A failed
  archive keeps the eligible tasks selected for retry.
- On hover or Shift+F10, open the compact context card to the right of the row.
  The pointer can move from the row onto the card. On right-click, anchor the
  card just below the pointer, or above it if there is no room below. Use a
  grayer surface and a neutral fill on focused options. Right-click and macOS
  Control-click leave the open conversation selected. While the menu is open,
  give its conversation row a muted highlight unless it is already selected.
- **Copy details**, with a copy icon on the left, is the first row in the
  context card for projects and their nested chat rows. Nested chat rows open
  the card with right-click or Shift+F10. Copy the row type, project and
  checkout paths, chat ID and title when present, checkout type, and current
  branch or detached state. For a project row, use the open chat in that
  project, or its remembered or sole visible chat when the project is inactive.
- **Archive chat** is available after **Copy details** in a chat row's
  context card and from **Task actions** in the conversation header. A chat
  with an active turn cannot be archived. Archiving hides the chat from the
  default project list and preserves its transcript and branch. If the chat
  was open, select the newest remaining chat or show the project's composer.
  Hide the chat immediately and show progress while the archive request is
  pending. Restore it if confirmation is needed or archiving fails. Finish
  terminal cleanup in the background after the archive state is saved.
  **Show archived** reveals the chat again. It stays closed until explicitly
  opened. **Reopen conversation** restores its prior state.
  Ask for confirmation when changes need committing or commits are unmerged.
  Save pending changes on the conversation branch and try a normal push
  when a remote is configured. Keep a local branch with the conversation ID
  when the commit is otherwise unpublished. Return a clean worktree to the
  pool after its task terminals stop. Show **Unmerged** on archived chats
  whose changes still need review against the base branch.
- Follow **Copy details** in the project card with the read-only local path,
  Git remote when available, **Show archived**, and **Project settings**. Use matching row heights, text
  sizes, and padding, with icons and text vertically centred. Show a folder
  beside the path and abbreviate the home directory as `~/`.
- Show GitHub, GitLab, and Hugging Face remotes with monochrome line icons.
  Omit the recognised forge host and trailing `.git` from the displayed remote
  label. Keep it on one line and let the card widen to fit within the window.
- **Show archived** uses a switch the user can toggle in the card for that
  project. **Project settings** has a small gear and opens that project's
  settings in the middle pane.

## Empty conversation

- With an empty Projects list, show **Add a project to start** in the main
  pane. An unavailable folder keeps an existing transcript readable and
  disables the composer. If the remembered task was deleted, open a draft.
- In a project with no visible tasks, show the bold 30 px prompt **What should
  {agent} build in {project}?** centred both horizontally and vertically in
  the area above the composer. Keep the composer ready for input when the
  project opens. The first nonblank input creates a draft and sending the
  prompt starts the chat.
- The agent and project names are inline pickers. Keep the surrounding
  headline typography, underline each name, and add a small down caret. The
  triggers have transparent backgrounds and no borders. Use Shepherd's themed
  popover styling for the expanded menus. The project picker switches the
  selected project. Codex is the default agent. **Freebuff (terminal)** opens
  a standalone terminal that fills the area above the composer. The composer
  stays in place with only its agent picker interactive; its text area and Send
  are disabled with a placeholder that names the reason. Choosing another agent
  leaves the terminal running in the background and shows that agent's chat.
  **Back to chat** in the terminal's own bar does the same. An exited session
  shows its exit code and a header **Restart** icon, and a **Freebuff** row in the Terminals
  tab brings the running session back to the front. The conversation terminal
  uses the same rounded border as the terminal panes, with an accent border
  while its input is focused and a muted border otherwise. Only the focused
  terminal can show that accent. Other unavailable agents
  are disabled until their integrations are ready.
- The planned [integrated Freebuff agent](./freebuff-adapter.md) is a separate
  picker choice that uses the normal task conversation; retain the standalone
  terminal choice and its Back to chat behavior. Keep the integrated session's
  actual terminal in the terminal panel and allow direct input there. Open the
  panel automatically when the task starts, and allow switching inspector tabs.
- OpenCode and Claude Code are available when their executables are configured
  in `settings.json`.
  The selection applies to the new draft. A draft's agent can change directly.
  Switching an existing conversation asks for confirmation, waits for an active
  turn, and starts a fresh agent session while retaining the transcript and worktree.
  Offer a handoff summary from the previous agent with a switch selected by
  default; put the resulting summary in the composer for review before the next
  prompt is sent. Use the shared modal header and padded body for confirmation.

## Conversation lifecycle

- Saved tasks offer **Delete task** in the conversation header. Confirm deletion
  in a dialog; keep the worktree by default, and offer removal only when it is
  clean. The task branch is retained. Active turns cannot be deleted.
- Show a mustard chat-bubble-with-question-mark icon on a waiting task row, and
  on the project row when that row stands in for a project's single
  conversation. Keep an attention dot on the selected task's composer. Review
  rows have a ring and **Needs review** badge. Keep the composer enabled for
  follow-up prompts while a task is in review. After a turn, request review
  only when the task has file changes against its base branch, including
  uncommitted changes. Recheck an existing review when its chat is opened.
- Keep the task state out of the conversation header; the sidebar row, review
  badge and status bar carry it, so the header stays usable for chatting. The
  header has no bottom border.
- Opening a task either renders its conversation or shows the failure with
  **Retry** in the conversation pane; never leave the pane on a loading state.
  Selecting a chat or opening a project's chat from the sidebar or switcher
  brings that conversation to the middle pane.
- Show the current checkout's branch below the composer, and the worktree path
  relative to the project root. A detached checkout shows `(no branch)` in
  the Git pane and `(no branch)` with the short commit hash below the composer. Both are
  muted labels that carry the full absolute value in their tooltip, and each
  carries a small icon before its text: a git branch and Zed's worktree mark.
  Label the task checkout as Worktree or Main checkout, and leave space below
  the row. The branch truncates; the worktree path omits the project prefix.
- Give the conversation a three-column grid with transparent control groups
  at the left and right edges and the untitled transcript in the middle.
  Put adapter status and **Cancel turn** on the left, and the context gauge
  and task actions on the right. Wrap controls onto separate rows within
  their side column as space narrows. Put **Show
  diagnostics** and **Delete task…** behind a trailing ⋯ menu that closes on a
  second click, an outside click or Escape. Diagnostics open as a card at the
  top of the conversation pane instead of a permanent disclosure, and the ⋯
  row toggles that card.
- Show context usage as a circular gauge just before the ⋯ menu, only once the
  conversation reports usage. The gauge is a button: it opens a context window
  card with a full-width fill bar, **Auto-compacts at N tokens** (90% of the
  window unless the adapter reports its own threshold) and **Compact now**.
  Clicking the gauge again closes the card. The transcript shows no usage rows.
- **Compact now** asks the core to compact the session through the adapter's own
  protocol. When the adapter cannot compact, the card says so and the action
  stays disabled.
- Show the negotiated adapter tier in the conversation header after a session
  opens. When a fallback is used, show its reason and keep the command,
  protocol, capabilities and stderr in **Diagnostics**.
- Show **Cancel turn** in the conversation header during an active turn when
  the adapter supports cancellation. The shortcut is Command+. on macOS and
  Ctrl+. on Linux. Show **Cancelling…**
  until the adapter settles the turn, and pause approval actions during that
  interval. When the server withdraws an approval, retain its arguments and
  show **withdrawn** in place of the actions.
- For eligible ACP requests, offer **Allow once**, **Allow for session** and
  **Always allow for project** on the inline card. Identify reused grants on
  the resolved card. In Settings → Projects, show the selected project's
  saved approvals and live session approvals in separate lists. Label each
  session grant with its task, remove it when its session ends, and show a
  reset action for each grant.
- Show an agent's open-ended question in an inline card with a text answer and
  **Send answer**. Keep the submitted answer visible in the transcript, and
  disable the card while an answer is awaiting confirmation.
- For interrupted or failed tasks with a worktree, show **Resume** when the
  saved session can resume, **Reconnect** for legacy records with a session
  handle, or **Start new session** when a fresh session is needed. Enable the
  composer when the core reports the task is ready.

## Conversation transcript

- When the transcript overflows, show a navigation rail with one marker for
  each user message. Align it near the pane's left edge and center it
  vertically in the left column of the conversation grid.
  Hovering or focusing a marker previews the message; activating it scrolls to
  that message without changing the conversation. Highlight markers for messages
  in the viewport; when no user message is visible, highlight the preceding
  message whose answer is being read. Expand the hovered or focused marker and its immediate
  neighbours towards the conversation, with the preview beside its marker.
- If an ACP turn ends without an agent response, show an incomplete-response
  notice in the transcript.
- Add a strong, gradual inset shadow from the top of the conversation pane
  across all three columns. Keep its visible depth close to the height of the
  section header above it, with a soft tail as messages scroll underneath.
- Render an agent's replies as formatted Markdown at the full transcript width,
  without a card per message: headings, bold and italic, inline code, fenced
  code blocks, lists, quotes, tables, rules and links. Keep search hits highlighted in
  the text.
- Thinking segments stream open with the live output. Collapse a segment to a
  one-line **Thinking · N words** summary once it has scrolled above the visible
  transcript, and let the user expand or collapse it again. Show the full text
  only while expanded and reveal the caret on hover or keyboard focus.
- Show each prompt sent from the composer in a card on a neutral surface
  slightly more contrasting than the raised surface, in regular weight text,
  aligned to the trailing edge and no wider than 80% of the pane. Text
  typed into the agent's terminal keeps the plain transcript row.
- Show the outgoing prompt immediately with a temporary **Thinking…** line
  below it. Keep the line through setup, agent startup, and the wait for
  the first visible response or tool activity. Remove it when activity begins
  or the turn ends.
- Reads, searches and listings share one row with a file-and-magnifier icon. It
  carries the tool's title and, while an approval is open, its allow choices in
  place of a separate approval card. Once answered, it reports the decision, the
  paths it touched and a line count, with the captured output behind **Show
  contents**.
- Terminal commands use a terminal-coloured card, a coloured terminal icon and
  monospace text. Show a green check for success or a red cross for failure;
  retain the textual status for commands that have not completed. Other tool calls show their title and status with the captured output behind
  the same **Show contents** toggle. Keep the output open while the call runs so
  live output stays visible, collapse it once it settles, and start a
  conversation reopened from another task collapsed.
- Keep the transcript at its latest row while the reader stays at the bottom,
  and leave their position alone once they scroll up. Opening a conversation,
  switching back to it, or returning to it from Settings or Freebuff starts at
  the latest row.

## Conversation composer

- The text area and its controls share one card at the bottom of the chat.
  Center the composer on the transcript's 72-character column and let both
  shrink to fit a narrower pane. Keep the branch and checkout labels beneath
  the composer within the same width.
  Use the raised surface, slightly rounded corners, and a broad inset shadow
  across the whole card. The rounded card casts a soft outer shadow upwards
  over the content above it. The blue focus border encloses both rows. The current
  radius is 12 px and the card has 8 px of padding on every side. Use a muted
  15 px placeholder and open space between the transcript and the card. The
  transparent text area shares the plus button's 4 px horizontal inset and
  uses the same inset at the top. The lower row uses the card's padding directly.
- Place the controls in this order. Start with **+** for attachments and
  commands, then the shell safety picker, then the agent picker. Put the
  model and effort picker immediately before Send at the trailing edge. Keep
  the model picker and Send together when the toolbar wraps in a narrow window.
- The agent picker shows the agent's own inline SVG mark from the brand's
  published asset, coloured where the brand has a colour, in both the trigger
  and the menu rows. An unavailable agent keeps its mark but shows it greyed
  out and dimmed.
- Use compact, app-styled menus that open above the toolbar when there is room.
  The trigger carets point down regardless of opening direction. Keep
  unavailable attachment, command, agent, model, and effort options visible
  and disabled until their integrations are ready.
- **Attach files** opens a local file chooser. Show removable filename chips
  inside the composer while files are queued. On Send, Shepherd copies files
  into the selected task's attachment cache. The size limit is 50 MB per file
  by default, with an app-wide override in `settings.json`. The prompt can
  be sent with files alone. It includes the paths in the transcript and
  passes supported images to the agent as image input.
- Typing `@` at a word boundary opens a file picker above the composer and
  keeps focus in the text area. Type part of a workspace path to narrow the
  results. Use the arrow keys and Enter to insert a reference, or Escape to
  dismiss the picker. Drafts search the project directory until they have a
  worktree. A sent mention resolves against the task's worktree.
- The safety picker shows a small shield containing `>_`, the current value
  **Ask me**, and a down caret immediately after the text. Reserve a 128 px
  slot so changes to the value leave sibling
  positions stable. Inside that slot, fit the button and its hover and click
  areas to the shield, label, and caret. Show each option's name and description
  on one line. **Ask me** is the default. **Auto**, described as **Decide for me**,
  selects Antigravity's native `auto` mode when the agent advertises it; other
  agents leave it unavailable. That ACP mode replaces any other selected mode.
  Show the picker in an empty chat or
  draft. For an existing session, show it when the adapter reports approval
  support. A legacy session can report its capabilities after reconnecting.
- Show the selected model name on the model and effort trigger. Start Codex
  with its configured default. Display the saved conversation choice, the
  model reported by the session, or the default resolved from Codex's
  configuration. List the visible models
  advertised by Codex and the reasoning efforts available for the chosen
  model. The composer menu aligns its right edge with the picker button. The
  model filter fills the menu’s inner width without an extra inset. Focus on
  the picker button or filter accents the composer card border.
  Choosing a model also selects its advertised default effort. Adjust effort
  with the slider at the bottom of the card. It shows the model and current
  effort, with stops ordered from lowest to highest. A
  choice in the composer is saved with that conversation and sent with the
  next turn. Add a muted transcript line with the model name and effort when
  the choice changes. Use **Codex default** if
  the model name is unavailable. OpenCode and Claude Code use their own
  model configuration and do not show this picker.
- Save valid edits to each agent's default model, reasoning effort, and
  fallback order automatically. Confirm the save with a toast naming the
  agent. Keep incomplete fallback entries as drafts until they have a model.
- Typing `/` at a word boundary opens a command card directly above the
  composer. Keep focus in the prompt and fuzzy-filter commands as the user types.
  The card grows with its results up to a scrollable maximum. Group the
  built-in `/compact` and `/model` actions under **Commands** and advertised
  agent modes under **Modes**, and discovered agent skills under **Skills**.
  Use prominent section headings and one row per option, with an icon, name,
  and a single-line, ellipsized description,
  omitting each heading when no entries match. Selecting a skill inserts its
  agent-specific invocation in the prompt where supported. For agents without
  one, show the selected skill without inserting text and prefix the outgoing
  message with `use skill <name>. ` or `Use skills <name1>, <name2>. `.
  Show each selected skill name and icon in the accent color with a remove
  button revealed on hover or keyboard focus.
  `/compact` compacts an eligible conversation; `/model` opens the model picker
  with its fuzzy filter focused. Unavailable commands remain visible but disabled.
  Arrow keys
  and Enter select a command; Escape dismisses the card. Selecting a mode removes
  the command token and applies the mode to the draft or next turn. Display the
  explicitly selected mode in the accent color with a sliders icon above the
  prompt, alongside selected skills. A remove button clears the mode choice
  and restores the session default; do not show an implicit default as selected.
  OpenCode drafts also use the project's catalog.
  Shepherd handles approval requests through its shell approval controls.
- Send sits inside the card, at the end of the lower row. Use the compact
  right-pointing arrowhead icon and a bright accent when enabled. The current
  button size is 32 × 30 px. The disabled state uses a muted tint of the same
  accent. **Settings → Appearance** offers Blue, Violet, Teal, Amber, and
  Neutral. Blue is the default. The choice persists across regular `shep`
  launches and lasts for the window session in `shep --test`.

Use the [desktop launch modes](../../README.md#run) to review the UI with
disposable data. `shep` keeps a separate test database between launches and
`shep --test` starts a fresh database each launch.
