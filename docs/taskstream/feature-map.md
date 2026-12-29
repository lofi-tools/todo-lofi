# Taskstream feature map

Use the IDs in issues, designs and tests. For example, “preserve [LIST-03](#list-03) when changing [TIME-02](#time-02)” means that a future start must still move a task to Upcoming. Keep an ID stable when a control moves. This inventory describes the checkout at `1b32408f`. It covers the GPUI desktop app first and records the separate Solid web implementation in [WEB](#web).

| If you are looking at… | Start here | Related behavior |
| --- | --- | --- |
| Window, panes, navigation history, Escape | [SHELL](#shell) | [Agent project selection](#agent-01) |
| Sidebar, project discovery, tag settings | [TAG](#tag) | [Task tags](#edit-03), [remote pairing](#sync-02) |
| Task list, ordering, insertion and completion | [LIST](#list) | [Dependencies](#rel), [dates](#time) |
| Selected task, edits and clipboard | [EDIT](#edit) | [Issue details](#sync-06), [coding](#code) |
| Parent, subtask, follow-up, blocker or After | [REL](#rel) | [Collapsed rows](#list-04) |
| Deadline, start, repeats | [TIME](#time) | [Workflow waits](#flow-02) |
| Settings, managed content, Travel | [APP](#app) | [Automations](#flow) |
| Recipe cards, runs, steps, cleanup | [FLOW](#flow) | [Coding phases](#code) |
| Agent chat, permissions, sessions | [AGENT](#agent) | [Coding tools](#code-05) |
| Interview, spec, worktrees, implementation, review and delivery | [CODE](#code) | [GitHub](#sync-04) |
| Integrations, import, outgoing edits, failure recovery | [SYNC](#sync) | [History and alerts](#ops) |
| Sync log, notifications, diagnostics | [OPS](#ops) | [Session lifetime](#shell-01) |
| Browser demo, command palette, differences | [WEB](#web) | [Replay checks](#checks) |

## Reconstruction guide

Build the list and details against the same task records first. Add derived tag and dependency views, then the scheduler. Workflows produce tasks through that same path. Integration adapters and the agent need stable task identities before they can attach external state.

| Record | Minimum state to preserve | Consumers |
| --- | --- | --- |
| Task | ID, title, optional description, created/updated timestamps, importance and urgency, deadline, start, zone, done and completion time, deletion marker | LIST, EDIT, TIME |
| Context | Direct task-tag edges, tag names and display names, child-parent edges, section order, directory list, remote bindings | TAG, AGENT, SYNC |
| Relationships | Optional parent and source IDs, directed links typed by kind | REL, LIST, CODE |
| Schedule | Template, interval, times, zone, occurrence ID and sequence, optional dependent template or recipe | TIME, FLOW |
| Ownership | App ID, kind, enabled state, binding role and capture flag, task edit and protection flags | APP, SYNC |
| Run | Recipe version, root, status, node results, role and node IDs on generated tasks, notes, coverage timestamps | FLOW, CODE |
| Checkout | Run and repository, base, feature branch, path, removal marker, pull request identity and state | CODE, AGENT |
| Provider link | Integration ID, external identity, local ID, timestamps or snapshots, per-repo cursor, operation outcomes | SYNC, OPS |

Read [migrations](../../libs/storage/src/migrations.rs) for physical storage. [TaskWithMeta](../../libs/storage/src/task.rs) assembles the view of a task with derived tags, availability, ownership and spec. The [extension store](../../libs/storage/src/task_extra.rs) holds the coding spec under namespace `coding`, key `spec`. Keep transient UI state such as pane widths, uncommitted drafts, highlighted picker rows and navigation stacks separate from task content.

## SHELL

<a id="shell-01"></a>
### SHELL-01 · Startup and lifetime

[main.rs](../../apps/taskstream-desktop/src/main.rs) owns startup and the window. [Store](../../apps/taskstream-desktop/src/store.rs) bridges GPUI events to the shared, asynchronously locked [TodoStore](../../libs/storage/src/lib.rs). Keep slow database, Git, network and agent work off the UI thread. Return changed records or events to the views. Check selection and project identity when a delayed result arrives.

1. Initialize GPUI, components, logging and background runtimes. `--version` or `-V` prints the package version and exits.
2. Open **`turso::memory:`**, seed the demo and ensure the coding recipes exist. Recreate missing integration records from saved Todoist credentials and usable GitHub credentials. Load tasks and materialize occurrences. See [TIME-04](#time-04).
3. Start on **All Tasks** with the details mode selected. Load tag and project choices, resolve app bindings and start integration work independently of list interaction.
4. Treat tasks, links, run rows and sync history as database state. The desktop entry point recreates this database on launch. Preferences, credential files, local Git changes and provider-side writes can outlive it. A restart is not an undo mechanism for uploads, issue edits or merges.

<a id="shell-02"></a>
### SHELL-02 · Two navigation histories

[NavBar](../../apps/taskstream-desktop/src/ui_parts/navbar.rs) tracks destinations. All Tasks and a tag path share the list workspace. Automations, Integrations and Settings replace it. Ignore a repeat click on the active destination. Remember the visited tag path when moving to a utility screen. Back through destinations returns to the preceding screen.

[TaskList](../../apps/taskstream-desktop/src/ui_parts/task_list.rs) separately tracks selected task IDs. The top **Previous task** and **Next task** arrows traverse visits, including jumps via relationships. They do not mean the row above and below. Disable an unavailable direction. Fetch a related task by ID if it is outside the visible filter. Route selection changes through the [edit guard](#edit-02). Refreshing a list should preserve a still-valid selection by ID.

<a id="shell-03"></a>
### SHELL-03 · Details, agent and split layout

The task list occupies the workspace until selection opens details over its right side. Keep the list underneath stable. A directory-backed project makes the agent available. Agent-only mode shares the width with the list. A coding phase can open details and agent side by side, with a second draggable divider. Switching back to details leaves the project session available. See `Layout::render_details_overlay`, `render_run_split` and `show_right_pane`.

Use 672 logical pixels initially for details, a 320 minimum and normally a 60% cap. The run split allows 70% with a 1,500 cap. Its agent starts at 460 with a 320 minimum and must leave room for details. Clamp on drag and window resize. The footer reserves 28 pixels. [Sync history](#ops-01) and [notifications](#ops-02) have independent open state.

<a id="shell-04"></a>
### SHELL-04 · Escape routing

Handle the foremost active interaction once. The window observer yields to the project picker, then checks sync history, agent handling, tag settings, Add trip and expanded integration settings. On a utility screen go back, falling back to All Tasks. In task context cancel subtask or follow-up entry, close the blocker, After, start or repeat controls, cancel inline list editing, then let details resolve edits or confirmation. Finally clear details and list selection together. A local picker or agent action must not also deselect the task.

## TAG

<a id="tag-01"></a>
### TAG-01 · Tag tree and project identity

In the left **Tags** tree, a destination is a path of tag names. Its final tag is the filter. Show roots and expand along the active path. A tag can have several parents, so the same ID can appear on multiple paths. Indent by depth and preserve the clicked path. A busy dot belongs to the project session. Clicking a busy project returns to its agent.

Use [tag.rs](../../libs/storage/src/tag.rs) for identity and implication edges. A child implies its parents transitively. Reject cycles. Resolve friendly labels separately from stable names. Project names can encode a canonical absolute path as `project:<path>`. Prefer configured directories where present. Filtering a parent includes descendants. A task may also inherit tags through its task parent. Keep direct assignments distinct from derived membership.

<a id="tag-02"></a>
### TAG-02 · Add tag or project

The sidebar add control opens the [project picker](../../apps/taskstream-desktop/src/ui_parts/project_picker.rs). **Tag** accepts a name, **Project** searches local repositories and **Todoist** loads remote projects when connected. Pick or confirm the highlighted choice, or dismiss without creating. Resolve or create a tag and refresh the tree. A local project also triggers remote detection and refreshes Integrations. Choose the resulting sidebar row to open it. Remote choices additionally enter [SYNC-02](#sync-02).

[projects.rs](../../apps/taskstream-desktop/src/projects.rs) scans `~/src` or `TASKSTREAM_SCAN_ROOT` at startup, to depth five, skipping dependency, build, system and cache directories. Sort candidates case-insensitively by directory name. Use the canonical path for identity so two folders named “client” can coexist. A missing scan root must not block launch.

<a id="tag-03"></a>
### TAG-03 · Placements and project settings

Right-click a tag for **Add sub-tag…** or **Tag settings…**. The first takes a name and adds a child under the chosen parent. The [settings popover](../../apps/taskstream-desktop/src/ui_parts/tag_settings.rs) edits parent placements as removable chips with search, keyboard suggestions and confirmation. Removing the last parent promotes the tag to the root. Preserve assignments to the tag on placement changes.

The same popover manages directories, GitHub repository bindings by detection or search, isolated build cache, section order and app bindings. Add or remove individual entries. Directory removal changes configuration, keeping files on disk. Reload the tree, section groups and selected project context after changes. See [tag_settings.rs](../../libs/storage/src/tag_settings.rs), [APP-03](#app-03) and [SYNC-05](#sync-05).

<a id="tag-04"></a>
### TAG-04 · Sections and subsections

Create, remove and move sections within a tag. Section membership uses child tags and ordered section metadata. The list first emits unsectioned rows, then section groups in configured order, retaining the existing priority order within each group. Unknown groups follow known groups. Split a section name on the first slash only. Put the top section's own rows before its subsections. For example, `Pack / Hiking / Winter` yields **Pack** and one subtitle **Hiking / Winter**. See `sectioned_order` and `split_subsection` in TaskList.

## LIST

<a id="list-01"></a>
### LIST-01 · Capture and continuous insertion

In the main entry, Enter ignores blank text and clears a valid title immediately before the asynchronous insert. Alternatively hover a gap in the current-work group and click its plus. Upcoming and Completed do not offer insertion strips. Only the plus hit area inserts. Show a focused inline field in that gap. Trim the title. Empty confirmation closes the field. Escape abandons the edit. A successful gap insertion anchors the next field after the new task, even if the list recomputes. Carry the current tag into tagged capture. Create locally first and dispatch eligible remote capture separately.

Ordinary insertion defaults importance and urgency to 1. Gap insertion looks up the current neighbors at commit time. In [task.rs](../../libs/storage/src/task.rs), `factors_between` targets the geometric mean of both live scores, double the lower neighbor at the top, half the upper at the bottom, or 1 for an empty list. Preserve the neighbors’ relative factor balance and clamp extremes. This position can drift as deadlines approach.

<a id="list-02"></a>
### LIST-02 · Priority and eligibility

Read non-tombstoned tasks with tag, blocker and ownership metadata. For open rows, start with descending `importance_factor × urgency_factor × pressure`. Let `d` be seconds from now to deadline. Pressure is 1 with no deadline, `86400 / d` for `d ≥ 1`, and `86400 + 1 − d` otherwise. Thus overdue tasks keep gaining weight. No user-authored order index is required.

<a id="list-03"></a>
### LIST-03 · Upcoming, Show later and Completed

Project the fetched rows into current work, **Upcoming** for future `blocked_until`, and **Completed** last. Fetch distant starts too, but initially hide those more than 172,800 seconds away. **Show later (N)** reveals them from the loaded set and **Show less** restores the cutoff. A deadline alone does not move a task to Upcoming. Sort completed rows newest completion first and exclude those completed more than 24 hours ago. Hiding a row leaves its record intact.

<a id="list-04"></a>
### LIST-04 · Row projection and completion

[TaskRow](../../apps/taskstream-desktop/src/ui_parts/task_row.rs) combines checkbox, title, tag/project context, dates, source and relationship indicators. A click selects. Double-click an editable title to rename inline. The checkbox toggles completion independently. Disable it for an open blocked task. Keep a completed task reopenable. Update the selected details and recompute dependent rows immediately, then reconcile with storage and linked providers. Reopening reverses the completion effect on dependency eligibility.

- Keep a newly completed row in place for ten seconds before its scheduled move to Completed. Reopening schedules an immediate refresh. Guard clicks during the 1.3-second shift. Re-fetch every minute to update priority, skipping a cycle during editing or a locked transition.
- Hide a child as a standalone row if its parent is visible. Show the next pending subtask inline and let the user expand the children. Completing the inline child advances the slot.
- Fold a task with one exclusive visible open blocker into the blocker presentation. Follow an unambiguous chain until it branches or the title budget runs out. Use the blocking count and expansion for additional dependants. Completed blockers cease to absorb their dependants.
- Use `compute_row_specs` before building the virtual list. Key rows by task identity, retain unchanged rows and scroll anchors, and remeasure changed content. Expanded rows, headers and the active insertion gap affect geometry.


## EDIT

The [TaskDetails](../../apps/taskstream-desktop/src/ui_parts/task_details.rs) entity owns the selected record, transient editors, picker state and proposed navigation. The list and details show the same task ID. A change from either surface must reach the other.

<a id="edit-01"></a>
### EDIT-01 · Title and description

Select a row, then activate the title or description to replace its display with a focused editor. Initialize from the stored text. Trim on commit. Reject a blank title by abandoning the rename, but allow a blank description to clear it. Platform-modifier + Enter saves the focused field (Cmd + Enter on macOS). Shift + Enter stays in the editor. Blur to another control in the active window saves. Switching applications should preserve the editor. Check [ownership](#app-02) before offering content edits.

<a id="edit-02"></a>
### EDIT-02 · Pending selection and unsaved changes

When switching to another ID with dirty fields, remember the requested target and keep showing the original task. **Save** commits before continuing, **Discard** abandons the edits and continues, and **Keep editing** cancels navigation. Escape during confirmation also returns to editing. Escape while dirty can ask the same question with the target set to stay. Skip the prompt for a clean editor. See `request_select`, `escape_details` and the pending events handled by Layout.

<a id="edit-03"></a>
### EDIT-03 · Task tags and typo resolution

Show direct tags first, then a deduplicated, sorted implied tail. Mark folder-backed labels. Open the chip editor with direct assignments as the draft. Removing a chip should never delete the global tag. Rank known labels with prefix matches ahead of subsequences. Up/Down explicitly moves the highlight. Enter or Tab accepts text or the selected suggestion. A near miss opens a choice. Enter reuses the suggested tag, Tab creates the spelling as typed, Escape dismisses the choice. Confirm with empty input to commit the draft. Reload implied tags and membership, including disappearance from a filtered view.

<a id="edit-04"></a>
### EDIT-04 · Copy task and description

The header copy control re-reads the task and produces pretty JSON only if the selected ID still matches. The description copy control copies only description text. Give brief copied feedback. Preserve absent values as null and arrays as arrays. `context.folders` contains the folder-backed subset of displayed **labels**. For example, a direct project tag under Work can produce

```json
{
  "title": "Check the launch plan",
  "description": null,
  "spec": null,
  "context": { "tags": ["Website", "Work"], "folders": ["Website"] }
}
```

This format is the selected task's context. It omits internal IDs, sync metadata and relationship graphs. See `task_json`.

## REL

Use the [relationship store](../../libs/storage/src/link.rs) and [task picker](../../apps/taskstream-desktop/src/ui_parts/task_picker.rs). Keep containment, provenance and each dependency kind separate. Clicking a related task routes through [SHELL-02](#shell-02).

<a id="rel-01"></a>
### REL-01 · Subtasks

In details, add a subtask by entering a title and confirming. Escape cancels. Store a full task with `parent_id` pointing to the selected task. The parent's subtask list, child's Parent link and [inline projection](#list-04) are views of this same relationship. Subtasks inherit context from parents. A linked GitHub parent may trigger background sub-issue creation. Coding subtasks have additional [coverage rules](#code-03).

<a id="rel-02"></a>
### REL-02 · Blocked by and Blocks

From **Blocked by**, search by task title, move the cursor and confirm the candidate with Enter or a click. Escape dismisses. Exclude self, existing links and candidates that would close a cycle. Validate again on write. Store `(dependent, blocked_by, prerequisite)`. Show the inverse under the prerequisite. Rank candidate titles case-insensitively and wrap cursor movement at either end. Remove a blocker by removing the edge.

Derive blocked state from any unfinished prerequisite or a future start. Finishing the last blocker unlocks the dependent only if its start permits it. Reopening a blocker restores the block. Refresh both directions and the list projection without cloning tasks.

<a id="rel-03"></a>
### REL-03 · After

The **After** picker uses its own cycle checks and removable links. Store `(task, after, predecessor)`. This records a soft preference. The current priority query does not use it to rank tasks, and it cannot make a task blocked.

<a id="rel-04"></a>
### REL-04 · Follow-up

Enter a follow-up title on the source task. Create a peer with `source_task_id`, copy the source's direct tags and create a hard blocker pointing to the source. It can therefore inherit the source's position in a dependency chain after completion. Preserve the distinction between navigating a linked task, unlinking it and deleting it. The source's **Unlink task** removes the blocker edge and refreshes dependants. See `create_follow_up` and `remove_linked`.

## TIME

<a id="time-01"></a>
### TIME-01 · Shared date and time picker

[DateTimePicker](../../apps/taskstream-desktop/src/components/date_time_picker.rs) and the [calendar](../../apps/taskstream-desktop/src/components/calendar.rs) serve details' deadline and start controls. Opening one dismisses competing pickers. Support calendar selection with time adjustment and **Set**, or local text `YYYY-MM-DD HH:MM` (date alone means midnight). Validate a future instant. Invalid input keeps the picker open with guidance. Store epoch seconds.

| Shortcut | Target |
| --- | --- |
| Today | Current time plus ten minutes |
| Tomorrow | Tomorrow at 09:00 local |
| This weekend | Saturday at 09:00 local |
| Next week | Next Monday at 09:00 local |

<a id="time-02"></a>
### TIME-02 · Deadline versus start

**Deadline** preselects the current due value, writes `deadline` and changes urgency through [LIST-02](#list-02). **Blocked until** writes `blocked_until`, which controls availability and [Upcoming](#list-03). For a start today or tomorrow, edit hour and minute in place. Require 0–23 and 0–59 and a future local time on the same day. Invalid edits revert. **Clear time block** removes only the start. Re-read the selected task after writes. A later deadline does not cancel an earlier start or clear an unfinished blocker.

<a id="time-03"></a>
### TIME-03 · Repeat editor

Open [Repeat](../../apps/taskstream-desktop/src/ui_parts/repeat_picker.rs) from details. Show the current rule. Daily, Weekly, Monthly and Yearly are fixed intervals of 1, 7, 30 and 365 days. **Every** accepts a positive day count. Accept the optional time in 24-hour `H:MM` or `HH:MM` format. Save it as minutes from midnight and preserve any existing template start time. The first save links the selected task as occurrence one. Further saves update its template. Remove deletes the template and occurrence associations, leaving task records.

<a id="time-04"></a>
### TIME-04 · Occurrence generation

At startup and on the list's day-change check (a minute timer), call [repeat.rs](../../libs/storage/src/repeat.rs). Ordinary generation currently requires a positive interval **and a due time**. An interval-only rule can be saved but is skipped by this generator.

Evaluate civil dates in the template zone, falling back to UTC. Expire unfinished past dates by tombstoning. Keep at most one open occurrence, choosing the nearest interval date with start or due within two days. Never duplicate a linked deadline, including completed or tombstoned instances. Match template blockers to live occurrences on the same local date. A recipe schedule creates a run per eligible civil date, with missed dates included for `catch_up`. These schedule capabilities are storage behavior beyond the simple repeat editor.

## APP

<a id="app-01"></a>
### APP-01 · Settings tree and preference scope

[Settings](../../apps/taskstream-desktop/src/ui_parts/settings.rs) has its own left tree and a scrollable controls column. Save changes to `settings.json` in `MY_TODO_CONFIG_DIR` or `~/.config/my-todo`. Fall back to defaults if the file is absent or unreadable. Surface save errors.

| Node | Controls and defaults |
| --- | --- |
| General | System, Dark (default) or Light. Show completed and Confirm before delete default on. |
| Sync | Auto sync defaults on, interval 15 minutes. |
| Apps | Default capture for new tag bindings starts off. Each app has a leaf, with notifications on run finish defaulting on. |
| App leaf | Provider or recipe settings, bindings and relevant tag map. Disambiguate repeated provider accounts. |
| About | Package version and config location. |

Distinguish saved preferences from actual runtime switches. The list has its own completion window and GitHub has a separate poll control. Do not infer a global scheduler, theme change or delete guard solely from a saved preference.

<a id="app-02"></a>
### APP-02 · Ownership and edit rights

[managed.rs](../../libs/storage/src/managed.rs) registers recipe, integration and built-in apps. A binding relates an app to a tag. Ownership identifies the app responsible for a specific tag, section or task.

| Task mode | Local behavior | Regeneration and removal |
| --- | --- | --- |
| Ordinary | Normal editing and completion | No app owns it |
| Captured | Editable, may propagate to provider | App must preserve it |
| Managed | Completion allowed. Content locked unless `managed_editable` is set. | Eligible unfinished items can be replaced |
| Locally modified managed | Mark `user_modified` on content edits | Preserve deliberate edits |

<a id="app-03"></a>
### APP-03 · Attach, capture, detach and disable

Open [app settings](../../apps/taskstream-desktop/src/ui_parts/apps.rs) through a recipe gear or Settings → Apps. Choose an eligible tag or create the recipe's own tag. Reject directory-backed choices in the generic attach flow, duplicates and tags exclusively controlled by another app. GitHub repository mapping is a separate path. Per-binding capture determines whether new tasks stay local or go to the app too. Tag settings also expose capture and detach.

Detach stops managing that tag. Stopping active runs and disabling an app have broader scope. The disable confirmation lists affected tags and offers cancel, keep items or delete unfinished items. In the destructive path tombstone only open, unmodified managed tasks. Preserve completed, edited and captured work and release ownership. Handle integration disable and re-enable on the provider card.

<a id="app-04"></a>
### APP-04 · Travel checklist

Enable Travel in Automations and bind a tag. Visiting it adds the [trip control](../../apps/taskstream-desktop/src/ui_parts/travel.rs) above the ordinary list. **+ New trip** in the header or empty state opens the same form. **Add trip** takes an optional name, length (1, 2, 3, 5, 8, 13, 30+ or custom) and any combination of Camping, Hiking, Swimming and Wedding. Require a length. Derive a blank name from selected activities and day count. Cancel without creating a run.

Create one managed run per trip. [trip.rs](../../libs/storage/src/trip.rs) supplies the item catalog and order. Generate **Pack** subsections for sleep & bathroom, travel, stay and applicable outdoors, swim and wedding items, plus **Before leaving**. For clothing parse the leading digits, default to five and clamp to 1–30 days. Cap socks and underwear at seven sets and tops at two to five. Beyond seven days add a laundry task. Each item is a task carrying the run and section context. Refresh the list on creation. Finishing the checklist completes that run.

## FLOW

<a id="flow-01"></a>
### FLOW-01 · Recipe catalog

[Automations](../../apps/taskstream-desktop/src/ui_parts/automations.rs) shows recipe cards, enabled or running state, managed tag counts, relevant gears and active runs. **Enable** on an ordinary idle recipe starts a run. On a managed recipe it opens tag setup. Phased coding runs start from a task. Configuration and disabling use [APP-03](#app-03).

<a id="flow-02"></a>
### FLOW-02 · Steps, waits, results and cancellation

[workflow.rs](../../libs/storage/src/workflow.rs) stores immutable versioned JSON recipes and separate runs. Materialize start nodes as tasks carrying `workflow_run_id` and `node_id`. Persist each step result on the run, evaluate outgoing conditions and create eligible successors lazily. Task list and run card must converge on the same step state.

- A normal step offers **Complete**. A decision exposes its named outcomes, such as Approve or Reject. Record the chosen result before advancing.
- A time wait creates a downstream task with a future start. Show the wait and block early completion. An event wait creates a waiter that a matching **Fire** action or event can resolve.
- Show phase and round for repeated work. **Cancel run** ends that instance and hides outstanding steps. Keep branch cleanup separate from cancellation. See [CODE-08](#code-08).


## AGENT

The [agent pane](../../apps/taskstream-desktop/src/ui_parts/agent_pane.rs) is an ACP client. Keep one live entry per touched project tag with its connection, session, transcript, permission request, busy flag, settings and queue. Route updates by project even when another project is on screen.

<a id="agent-01"></a>
### AGENT-01 · Project session

Choose a folder-backed tag and use the footer's Agent control. Explain the disabled control on ordinary tags. Resolve the first existing project directory and additional candidates. An existing run checkout replaces the corresponding repository in this context. Reapply the selected task's checkout on reselecting a project. With no valid directory show guidance and Retry.

Launch OpenCode, initialize ACP, load an eligible stored session with history in order or create one. Surface launching, authentication required, ready and failed states. Offer Sign in or the agent's terminal instructions, Retry and error details. **New session** is unavailable while busy. [SessionStore](../../libs/acp-client/src/session_store.rs) keeps resumable metadata and tool policies by project path in `acp-sessions.json`. A project switch must not mix two transcripts.

<a id="agent-02"></a>
### AGENT-02 · Composer and controls

**Attach task** inserts the selected task title and available description into an editable prompt. The user sends it. Typing a leading slash before whitespace opens matching commands. Up/Down moves the highlight. Enter inserts `/name ` for arguments. Otherwise Enter submits trimmed nonempty input to a live session. Shift + Enter allows multiline text.

Render model, mode and other select controls from session capabilities. Search and navigate the option overlay, confirm a value or dismiss without changing it. Keep the active value visible and distinguish session modes from select-valued configuration. Route changes back through the active session.

<a id="agent-03"></a>
### AGENT-03 · Streaming, queue and cancellation

Append an idle submission as a user message and mark the project busy. While busy, queue up to ten prompts in FIFO order. Only append each queued prompt when its turn starts. A completed or errored turn clears busy and starts the next queued turn. Report errors in transcript and notifications. **Clear queue** discards waiting prompts. **Stop** interrupts the current turn, drops queued work and reports the loss.

While focused in the busy pane, Escape first closes an overlay. Otherwise Escape arms a visible cancel hint for one second. A second Escape within that window or clicking the hint stops the turn. Ctrl+C interrupts unless a selection in the prompt should be copied. Ending a turn disarms the hint.

<a id="agent-04"></a>
### AGENT-04 · Transcript and permissions

Group streamed text into messages, render replies as Markdown and allow message copying. Distinguish thinking, plans, tool status, terminal output, file diffs, notices and errors. Collapse verbose blocks and show truncation. Terminal preview keeps 200 tail lines, expanded terminal up to 2,000, tool output up to 1,000 and error preview 20. Show additions and deletions distinctly. Keep background updates out of the visible project's scroll state.

A permission request presents the offered decisions and waits for an answer. One-time choices resolve that request. **Always allow** and **Always deny** remember a tool policy for the project. Match cancellation to the request identity. A late cancellation must not clear a newer request.

## CODE

Follow [task_details.rs](../../apps/taskstream-desktop/src/ui_parts/task_details.rs) for the controls, [workflow.rs](../../libs/storage/src/workflow.rs) for transitions, [store.rs](../../apps/taskstream-desktop/src/store.rs) for orchestration and [coding_git.rs](../../apps/taskstream-desktop/src/coding_git.rs) for repository effects.

<a id="code-01"></a>
### CODE-01 · Workflow stepper

On an unfinished top-level task in a directory-backed project, resolve the directory and latest run asynchronously. Without a run, preview the phases without writing anything. Starting creates a `coding-task` run rooted at that task. Phase tasks carry a node ID and step role. Exclude them from the feature's business subtasks. Highlight the open step of the current round, even if an earlier round completed the same node.

| Phase ID | Details action | Result |
| --- | --- | --- |
| `interview` | Start or Write manually | Compose an interview prompt or save a spec directly. A saved spec leads to approval. |
| `spec` | Approve spec or Reject | Approval prepares repositories and advances. Rejection records feedback and returns to interview. |
| `implement` | Start implementation, Stop, Mark implemented | Compose the implementation prompt. Marking implemented hands the work to review. |
| `review` | Approve review or Reject | Approval enables delivery. Rejection starts another interview round. |
| `merge` | Merge branch or Open pull request | Resolve the applicable delivery path and complete the feature when its gates are met. |

<a id="code-02"></a>
### CODE-02 · Interview, artifacts and rounds

Launching a phase opens the split pane and prepares editable text. Sending remains manual. Include the root task, description, relevant open subtasks and prior feedback. The interview gathers requirements and saves the umbrella spec in Taskstream. The implementation prompt includes approved material, branch, subtask specs and review feedback. At review, **Ask for a summary** composes a separate agent request without approving the work.

Show the saved artifact and round log grouped by cycle, newest first. **Reject with notes** records what must change. **Reopen the interview** confirms the rewind, stops the relevant work and starts another round while preserving existing commits. Stopping an agent turn alone leaves the run and its filesystem changes in place. Cancelling the run is separate.

<a id="code-03"></a>
### CODE-03 · Subtask specifications and delivery gate

Count open direct business subtasks only. A nonempty own spec counts as **own**. Explicit umbrella coverage or promotion to an independent run counts as **covered**. A description alone is **unspecced**. Done children leave both numerator and denominator. Report uncovered work without blocking spec approval.

From the child, write its spec manually, start a focused `coding-sub-interview` or **Give it its own run**. From the parent, inspect each child's status. Coverage and completion are independent. At delivery list remaining open subtasks and offer an explicit waiver. A covered but unfinished item can still require a decision.

<a id="code-04"></a>
### CODE-04 · Approval and worktree allocation

On the open spec gate find the first task in the ancestry with usable project folders. Resolve repositories in configured order. Report missing directories or repositories at the gate. Derive issue-backed branch names from issue number and title. For local work normalize the proposal, falling back to `feature/<run-id>-<title-slug>` for absent or conflicting names.

Create a checkout per repository under `<repo>/worktrees/<branch-slug>` from that repository's own base. Record repository, base, branch, checkout path and ownership. Keep the user's checkout in place during allocation. Reapproval continues the active branch. The first checkout drives agent context. Honor the project's isolated build cache setting. Expose branch and worktree actions in details.

<a id="code-05"></a>
### CODE-05 · Coding sessions and task tools

[Profiles](../../apps/taskstream-desktop/src/coding_agent.rs) start fresh phase sessions. The interview agent uses read-only project access. Implementation has coding tools. The app supplies configuration to the process and attaches the [loopback MCP service](../../apps/taskstream-desktop/src/coding_mcp.rs). Bind each session to its task and profile and retire replaced session tokens. Both profiles expose the same task tools. Interview file restrictions still allow saving a spec through the service.

| Tool names | Contract |
| --- | --- |
| `get_coding_context`, `get_spec` | Resolve task, run, notes and subtask coverage or read the requested artifact. |
| `set_spec` | Save the spec, validate referenced children, accept per-child specs and coverage, advance an open interview to its gate. |
| `create_sub_task`, `request_sub_task_interview` | Create business work under the resolved parent or request its focused interview. |
| `append_note`, `propose_branch`, `propose_summary` | Record run feedback and proposals for later use. |
| `complete_phase` | Advances the interview only. Human approvals remain explicit controls. |

<a id="code-06"></a>
### CODE-06 · Local delivery

If no run checkout has a GitHub remote, show **Merge branch**. Check the recorded branch, base and working state. Merge pending repositories into their bases with a merge commit. Surface a dirty checkout or conflict with its reason and keep the step open on failure. Older runs without worktree records use the project checkout. After successful delivery reconcile worktrees, merge step and feature completion.

<a id="code-07"></a>
### CODE-07 · Pull request delivery

A GitHub remote on any run checkout switches the final step to **Open pull request**. A remote on another host alone does not. Keep per-repository state so retrying does not duplicate already opened requests.

1. Refuse uncommitted changes until the user cleans up or chooses **Commit and continue** to stage and commit the pending work. Report the affected directories.
2. Bring claimed branches up to date with their available bases. Never rebase an unclaimed branch. Abort a failed rebase, retain the original branch and show conflicts. Check other managed branches for overlapping paths.
3. Push eligible branches and open or adopt draft pull requests. Show each repository, state and GitHub link. **Mark ready** takes a request out of draft.
4. Poll outstanding requests. Closed without merge is distinct from merged. **Waive the rest** explicitly releases outstanding obligations. Once all required results are merged or waived, finish the step and root, record outcomes and remove run worktrees while retaining branches for cleanup.

<a id="code-08"></a>
### CODE-08 · Branch cleanup

In Automations → **Branches to clean up**, show eligible runs with retained branches. **Keep** dismisses the row without deleting the branch. **Delete branch** requests local Git cleanup. Report failures and preserve enough run identity to retry. Never conflate removing a checkout with deleting its branch.


## SYNC

[Integrations](../../apps/taskstream-desktop/src/ui_parts/integrations.rs) owns connection cards, busy/error states, provider controls and refresh events. [external.rs](../../libs/storage/src/external.rs) maintains identities and operation records. Scope an external object by integration and external ID. Display names can change and two accounts can reuse the same name.

<a id="sync-01"></a>
### SYNC-01 · Todoist connection

Expand Todoist and connect. [todoist_auth.rs](../../apps/taskstream-desktop/src/todoist_auth.rs) registers a public client, launches browser authorization with PKCE and receives the loopback callback on port 53682. Allow five minutes for the callback. Exchange the code and persist registration and credentials in `todoist.json`. Use the connection record for provider links. Show failure or cancellation without manufacturing a connected state. Offer manual sync when connected and enabled.

<a id="sync-02"></a>
### SYNC-02 · Todoist project pairing

There are two entrances. The sidebar Todoist picker starts from a remote project. Integrations or Settings → Apps → Todoist exposes **+ sync project** and existing pairs through the [pairing control](../../apps/taskstream-desktop/src/ui_parts/todoist_sync.rs). Search unpaired remotes, then search and choose the local tag. Allow cancelling either stage. **Unpair** removes the association.

From the sidebar, a same-name managed tag prompts **Sync into #…** or **Use a new tag**. Use `todoist/<name>` for a separate collision copy. An unmanaged collision uses the namespaced copy directly. Link and immediately fetch sections and tasks. A Travel tag can reuse a matching section instead of duplicating Pack.

<a id="sync-03"></a>
### SYNC-03 · Todoist reconciliation

[Todoist storage](../../libs/storage/src/todoist.rs) and desktop Store jointly implement this path. Follow the executable push methods even though the storage file's opening comment describes an older import-only stage.

1. For linked projects, resolve remote sections into child tags and ordered sections. Match tasks by link. Resolve parent IDs after local task IDs exist. Apply project, section and label tags additively. A remote label removal alone need not remove a local tag.
2. Map content to title, blank description to absent, due datetime to epoch or date-only to UTC midnight, and preserve the timezone. Priorities 4, 3, 2 and 1 map to urgency 2, 1.5, 1.25 and 0.5. Update mapped fields on a newer remote timestamp or missing comparison timestamp. A remote edit can unlock managed content. Reconcile missing linked tasks with tombstones after the project fetches.
3. Eligible creation uses `push_todoist_new_task`. Desktop title, description and done/reopen actions send partial patches. Check command statuses, not just HTTP success. The storage patch type also supports due and priority, but the desktop deadline setter currently writes locally. Avoid promising symmetric sync for every editable field.

<a id="sync-04"></a>
### SYNC-04 · GitHub account and polling

[github_auth.rs](../../apps/taskstream-desktop/src/github_auth.rs) supports device login and a personal access token. Show the code, Copy code, browser link and remaining time. Distinguish pending, expired, refused and successful authorization. The token field offers Save and Remove. Store connection data and cadence in `github.json`. Refresh expiring OAuth credentials where possible. Recover rejected credentials on 401, preserving an already rotated token. Do not treat every provider error as a sign-in failure.

The card offers manual sync and idle polling choices Manual, 1, 5 (default) or 15 minutes. Manual disables the periodic loop. With polling enabled and active work or outstanding pull requests, shorten the interval to 15 seconds. Initial connection load and opening a backed project can request a pass separately. Deduplicate starts within ten seconds, skip overlapping work and skip disconnected or disabled integrations. An unbound local project should not cause an issue fetch.

<a id="sync-05"></a>
### SYNC-05 · Repository bindings

In Tag settings, detect GitHub remotes from project directories or search the account's repositories and bind one explicitly. Deduplicate detected and explicit targets. Support several repositories. Removing the current target selects a remaining binding or clears it. Settings → Apps → GitHub displays the tag, local directories and repository map. Resolve project membership through child tags for capture. Repository identity is `owner/repo`, independent of the local folder name.

<a id="sync-06"></a>
### SYNC-06 · Issues, sub-issues and comments

[github.rs](../../libs/storage/src/github.rs) identifies issues by `owner/repo#number`. Import into the bound project, expose the source on the task row and display the repository, state, relative transition time, comments and **Open on GitHub** in details. Prefer the close date for a closed transition. Preserve unavailable status when the source can no longer be fetched.

Map same-repository sub-issues to parent-child task links. Unnest on removal of the remote relation. Do not adopt a cross-repository child through that relation. New eligible tasks in bound projects open issues. For a nested subtask ensure parent issues and attach at each level. Exclude workflow scaffolding and its descendants. A task outside a binding opens nothing.

<a id="sync-07"></a>
### SYNC-07 · GitHub merge and outgoing operations

| Field or event | Reconciliation rule |
| --- | --- |
| Title, body, state, labels | Track the last remote values and the time of each local field change. Compare against the snapshot per field. Adopt remote-only changes, keep local-only changes. When both changed, compare the remote update time with that field's local write. GitHub wins ties. Refresh snapshots after pushes to avoid echoes. |
| Labels | Prefer an existing repo-qualified label mapping over a text match. Nest imported label tags under their project when acyclic. Keep same-name labels from unrelated projects distinct. Mirror local label additions and removals. |
| Completion and reopen | Close the linked issue with an explanatory comment or reopen it. Leave unrelated issues alone. |
| Deletion or missing remote | A local tombstone prevents resurrection. Reconcile missing issues only from a complete listing. Absence from incremental results is insufficient evidence of deletion. |

Maintain independent per-repo cursors. Advance on success. A long pass can yield between issues to let foreground work acquire Store. Retain progress. Retry transient sync failures up to four attempts using provider delay or exponential backoff. Record failed capture and label operations, including missing credentials, for replay against current task state. Surface remaining failures in [OPS-01](#ops-01).

## OPS

<a id="ops-01"></a>
### OPS-01 · Sync history

The title-bar [History](../../apps/taskstream-desktop/src/ui_parts/sync_history.rs) button toggles a right overlay. Read at startup for the badge and on opening for the timeline. Fetch up to 100 operations per provider. Merge newest first. Show provider, age, action, result and bounded detail (240 characters). Include incoming summaries for passes that found changes alongside logged outgoing captures, labels, completions and reopens.

The badge counts outstanding failures, not all red rows ever recorded. A later successful push can clear the debt while the earlier failure remains visible. Abbreviate above 99. Only replace the total when both providers answer. Escape closes the pane. This database-backed history shares [SHELL-01](#shell-01)'s lifetime.

<a id="ops-02"></a>
### OPS-02 · Notifications and diagnostics

The footer indicator opens [Notifications](../../apps/taskstream-desktop/src/ui_parts/notifications.rs). Count problems, default to **Errors & warnings** and offer **All** for informational entries. Retain duplicate reports as distinct events, capped at 200. Warnings and errors also raise toasts. Hiding preserves the log. **Clear** empties it without changing sync obligations.

Inputs include explicit view reports and warning/error tracing from the app, storage, ACP client and GPUI runtime bridge. Keep verbose ACP protocol payloads out of normal logs. `--debug` or `-d` enables debug logging. `TASKSTREAM_WATCH_HANGS` opts into foreground stall diagnostics.

## WEB

<a id="web-01"></a>
### WEB-01 · Browser workspace and command palette

[App.tsx](../../apps/taskstream-web/src/App.tsx) composes a title bar, navigation, content, footer and overlays. [store.tsx](../../apps/taskstream-web/src/store.tsx) owns a Solid store initialized from [seed data](../../apps/taskstream-web/src/data/seed.ts). All tasks and tag destinations pair the list with a right rail. Apps, Integrations, Automations, Sync history and Settings have separate full-width views. Changing destination clears task history. A new task selection after going back truncates forward history.

Cmd/Ctrl + K toggles the [command palette](../../apps/taskstream-web/src/components/CommandPalette.tsx). Combine destination commands, tag jumps and the first 20 incomplete tasks. Filter by case-insensitive substring, show at most 12 and close on activation. A task result selects its ID. This is a web entry point.

<a id="web-02"></a>
### WEB-02 · Web list and details

[TaskList](../../apps/taskstream-web/src/components/TaskList.tsx) filters out completed tasks and those with an unfinished blocker from the open set. Apply the selected tag and group by supplied due tone in Overdue, Today, Upcoming, Later and No date order. Keep a separate completed collection. Add tasks with Enter, select a row by click, Enter or Space and toggle completion. Sidebar tag creation trims an optional leading hash and reuses an existing exact name.

[TaskDetails](../../apps/taskstream-web/src/components/TaskDetails.tsx) writes title and notes as edited. Choose or clear due and repeat values, set a priority, toggle tags, inspect blockers and add or tick embedded subtasks. These values live in browser state. The desktop priority formula, repeat materializer and full subtask records are separate implementations.

<a id="web-03"></a>
### WEB-03 · Web agent and utilities

[AgentPane](../../apps/taskstream-web/src/components/AgentPane.tsx) attaches task text, accepts a draft via Send or Cmd + Enter, appends a local user message and shows busy state. A further send increments a queue count. Stop clears busy and queue. This interaction does not launch the desktop ACP process.

| Web surface | Working interactions and scope |
| --- | --- |
| [Apps](../../apps/taskstream-web/src/views/AppsView.tsx) | Expand an app, choose a tag, attach, detach, change capture and enable or disable. |
| [Integrations](../../apps/taskstream-web/src/views/IntegrationsView.tsx) | Inspect provider cards, device-code and token controls, choose cadence or manual mode and change enabled state. These are demo controls. |
| [Automations](../../apps/taskstream-web/src/views/AutomationsView.tsx) | Change sample automation and run states and inspect cleanup choices. No branch operation runs. |
| [Sync history](../../apps/taskstream-web/src/views/SyncHistoryView.tsx) | Filter entries and hide rows locally. Hiding a row does not retry it. |
| [Notifications](../../apps/taskstream-web/src/components/NotificationsPanel.tsx) | Open from the footer, inspect unread state, mark all read or clear. |
| [Settings](../../apps/taskstream-web/src/views/SettingsView.tsx) | Change appearance, task and sync preferences. Theme uses browser storage key `wds-theme`. |

## Checks

Use these as acceptance walkthroughs for a replacement. Start with disposable data and fake provider and agent adapters. The desktop integration paths can perform real writes.

| Scenario | Actions | Observable result |
| --- | --- | --- |
| Placement and ranking | Insert X between score 16 and score 4, neither with a deadline. Assign a child tag under two parents. | X initially scores 8. Both parent filters find the same ID. Removing one placement keeps the other. |
| Selection guard | Edit A, request B, choose Keep editing. Request B again and Save. Go back. | First request leaves A's draft intact. Second opens B. Previous task returns to saved A. |
| Hard versus soft | Make B blocked by A and C after A. Try to make A blocked by B. Complete and reopen A. | Refuse the cycle. B changes availability both ways. C remains independently doable. |
| Scheduling | Set X's start 72 hours out and Y's deadline 72 hours out. Reveal later tasks. Run a timed repeat pass twice for the same date. | X needs Show later, Y does not. No duplicate occurrence. |
| Ownership | Create a trip, complete one item, edit an unlocked second item, then disable with unfinished removal. | Preserve the completed and modified tasks. Remove eligible untouched open items. |
| Project isolation | Start a turn in P, queue a second prompt, visit Q and return to busy P. Stop before the queue drains. | Q never receives P's text. P restores its active pane. Stop reports discarded queued work. |
| Coding round | Save a spec, approve, implement and reject review with notes. Reapprove. | The interview receives feedback. The original branch and commits survive. Approval does not allocate a duplicate checkout. |
| Multi-repo delivery | Simulate two draft requests. Merge one and close the other unmerged. Explicitly waive the remainder. | Do not finish on the first merge. Finish after waiver and expose retained branches for cleanup. |
| Sync conflict | Change local title and remote body. Omit a different issue from a partial response. Fail a label push, then replay successfully. | Preserve independent edits, keep the omitted issue and clear the outstanding failure count while retaining history. |
| Browser parity boundary | In the browser open the palette, select a task, edit notes and attach it to the agent. | The draft reflects local edits. No desktop session or provider write is required. |
