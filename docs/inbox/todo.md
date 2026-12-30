# Inbox implementation backlog

**First build goal** — while working in an editor, capture a thought in seconds, get back to work, then find and edit it after restarting the app. No account, project setup, agent, or running Shepherd instance should be necessary to save a thought.

**Longer term** — turn a rough todo into an agreed, testable specification through short interviews. Shepherd picks up released work, chooses an appropriate harness, runs implementation and independent review, and returns the result for a human decision. The new desktop app uses Rust, Dioxus and the shared Nimbra theme. It can reorganize the [Taskstream features](../taskstream/feature-map.md) around this workflow.

## Build order

| Milestone | Tasks | Ready to move on when… |
| --- | ---: | --- |
| [M1 · Local todo list](#m1) | 24 | Capture from an editor, restore focus, triage, edit, complete and recover after restart without the network. |
| [M2 · Organization](#m2) | 14 | A task can be scoped to a project, prioritized and blocked with a visible reason. |
| [M3 · Interviews](#m3) | 15 | Background questions produce a versioned spec the user can approve or revise. |
| [M4 · Shepherd pickup](#m4) | 12 | A released task is claimed exactly once under contention and after restart. |
| [M5 · Execution and review](#m5) | 16 | A reviewed candidate can be sent back for authorized fixes and a second independent review. |
| [M6 · Feature carryover](#m6) | 14 | Each selected extension passes its own data and recovery checks. |

See the [Taskstream coverage table](#taskstream-coverage), [integration notes](#repository-integration-notes) and [refinement card](#refinement-card).

## Agreed product decisions

| Decision | Required behavior |
| --- | --- |
| Product | Inbox is a separate desktop app alongside Taskstream and Shepherd. The name is provisional. No replacement or migration is implied. |
| Capture | macOS first. Option + Space opens a small capture box. Enter saves and returns focus to the editor. Saving never waits for the agent. |
| Scope | Personal and coding todos live together. Only coding tasks are eligible for Shepherd. Unclassified items cannot be picked up. |
| Classification | A one-line capture defaults to **Unsorted**. A project suggestion is optional. No agent sees the task until the user classifies it. |
| Interviews | Prepare questions for unclear coding tasks in the background. Personal tasks stay local by default. Interview a personal task only on explicit request and never release it to Shepherd. The user answers from a queue at a convenient time. Continue until the task has enough detail, without interrupting capture. |
| Release | The agent proposes the specification. Only explicit human approval releases that revision for pickup. This applies even when no questions were needed. |
| Pickup | When capacity opens, Shepherd chooses the highest-priority eligible unblocked task, respecting per-project limits. |
| Review | A separate reviewer checks the output. Show the user findings before every fix round. Wait for a decision before starting further work. |
| Final decision | Inbox shows status and a summary. Open Shepherd for the diff, findings, feedback and final human decision. |

### Proposed state and ownership model

Keep the todo's completion state independent from specification and execution. A personal task can go from captured to completed without a spec. A coding task can have a new draft while Shepherd is working on an older approved revision.

| Owner | Transition | Guard or recovery |
| --- | --- | --- |
| Inbox | Captured → assessing → questions pending | Only assess eligible tasks. Never take focus for a question. |
| Inbox | Assessing or answered → spec proposed | Ask another material question if required. Allow pause and manual edits. |
| User in Inbox | Spec proposed → released | Show exact revision and target. Editing unreleased content grants no authority. |
| Shepherd | Released → claimed → working | Select from eligible coding tasks within available capacity. Return one durable receipt per release. |
| Shepherd | Working → independent review | Freeze the candidate and collect evidence. An interrupted or inconclusive check stays visible. |
| User in Shepherd | Findings → authorize fixes, revise spec, pause or stop | No automatic fix turn. Authorized fixes produce a new candidate and a fresh review. |
| User in Shepherd | Review packet → accept or request changes | Return the decision to Inbox. Never infer acceptance from a green agent verdict. |

Example pickup test. Project A is at its limit. A has a priority-100 task. Project B has a blocked priority-90 task and an eligible priority-70 task. A personal priority-95 todo and an unapproved priority-80 coding task also exist. With one free slot, Shepherd picks B's priority-70 task. When capacity changes, recompute eligibility before the next claim.

## Next task to refine

Next is **BASE-02**. Move the UI library into the root workspace using the [BASE-01 dependency proof](#base-01). Decide which components belong to the shared library and which should remain demo-specific. The first user-facing test is [M1](#m1)'s capture and restart walkthrough.

## How to work through this list

- Start at [M1](#m1). Each checkbox has a stable ID. A request like `refine ASK-04` should open one small interview. Keep the ID when moving an item. Use suffixes such as `ASK-04a` when splitting it.
- Each item describes an outcome and a way to recognize it. Before building it, ask only the questions that affect that outcome. Record answers, examples, exclusions, dependencies and checks underneath the item. Promote large decisions to linked notes.
- A checkbox means implemented and verified. Specified, queued, reviewed and shipped are different events. Leave everything unchecked during planning. Details marked **proposed** can change without reopening the product goal.
- Milestones are ordered for delivery. Work on later decisions only when they affect the next slice. In particular, keep the Shepherd protocol out of the first list milestone.

## One task through the system

A developer presses Option + Space, types “Keep my place after a sync”, presses Enter and returns to the editor. It stays in Unsorted until the developer marks it as coding work and selects a project. The background interviewer asks which list and what “place” means. The answer is “Keep the selected task at the same position in the project list, unless the filter removes it.” The spec now includes a scroll-anchor test and one unresolved case. The agent asks what happens when the selected task disappears. The developer chooses “select the next visible row, otherwise clear selection.”

The developer explicitly approves the resulting spec for pickup. Shepherd receives a specific revision for one project. The implementer handles the normal case. A separate reviewer finds that removing the last row leaves stale details. Shepherd shows the issue to the developer. Only after the developer authorizes the fix does the implementer change the code, followed by another independent review. The human sees what changed, test evidence and the remaining uncertainty. A request for changes returns to the same task and preserves earlier feedback.

## Proposed screen map

| Surface | Primary action | Show only when useful |
| --- | --- | --- |
| Quick capture | Save text and restore focus | Project override, notes, save error |
| Unsorted | Triage uncategorized work | Suggested project and next step |
| Project / All tasks | Find, prioritize and complete work | Tags, schedule, dependencies, execution status |
| Task details | Edit the selected task | Spec revisions, questions, related items, run history |
| Questions | Answer the next unresolved question | Why it matters, suggested answers, defer or correct |
| Ready | Check exactly what can be picked up | Target project, priority, blocking reason, release controls |
| In progress | See who is working and what needs attention | Handoff receipt, harness, retry or cancel, link to Shepherd |
| Review | Decide what to inspect next | Summary, verdict, outstanding issues and link to precise diff |

Start with a compact list and a details area that can close. These surfaces can share navigation and views. Reuse the Nimbra type scale, spacing, muted surfaces, SVG icons, focus rings and native window treatment. Keep statuses legible without color.

<a id="m1"></a>
## M1 · Build the everyday todo list

**Acceptance test for M1** — from a focused editor on macOS, press Option + Space, type a personal errand and hit Enter. The editor regains focus. Repeat with a coding idea. Restart Inbox. Both titles must appear in Unsorted with no outgoing requests. Classify each, edit the idea, complete the errand, then reopen it. The list still works if no harness is installed. No AI implementation is needed in M1.

**First thin slice** — BASE-01 through BASE-04, LIST-01 through LIST-05, then LIST-10. Save three tasks, complete one, restart and see the expected two open tasks and one completed task. Everything else can follow that proof.

### Foundation

- [x] **BASE-01** Resolve Cargo workspace placement for the new app at `apps/inbox`. Prove a minimal Dioxus desktop target and the existing Nimbra demo resolve together. Record the [dependency solution](#base-01) and check that Shepherd still resolves.
- [ ] **BASE-02** Extract Nimbra's reusable theme and components to a dedicated workspace crate. Both the demo and new app must use the same Rust types, CSS tokens, icons and fonts. Keep inbox data and gallery examples in the demo.
- [ ] **BASE-03** Bring up the Dioxus window, native controls, draggable header, keyboard focus and compact light-on-dark surfaces. Check at narrow and regular sizes alongside Nimbra.
- [ ] **BASE-04** Choose durable local storage and add a versioned schema. Prove create, read, update and reopen in a temporary profile. Keep demo content and real user records separate.
- [ ] **BASE-05** Add a development launcher and an isolated test profile. Launching the test profile cannot mutate the normal list.
- [ ] **BASE-06** Establish a visual baseline. Open the Nimbra gallery and original inbox after extraction. Verify scalable assets, window corners, native controls and scrolling.

### Capture and list

- [ ] **LIST-01** Open to an empty list with an obvious focused entry. Saving the first task requires only a title and Enter.
- [ ] **LIST-02** Save a trimmed nonempty title once. Keep rapid entries in order, ignore blank submissions and preserve text on write failure.
- [ ] **LIST-03** Give each todo a stable ID and timestamps. Two identical titles can be edited independently. Retrying one failed save cannot create two records.
- [ ] **LIST-04** Render open tasks with a checkbox, title and selected state. Use stable row identities and keep selection through a refresh or reorder.
- [ ] **LIST-05** Toggle completion and reopen from Completed. Keep completion time consistent, support immediate undo and restore the correct list after restart.
- [ ] **LIST-06** Select a task and edit title and notes. Define save, cancel and dirty-navigation behavior. Switching apps must not lose text.
- [ ] **LIST-07** Navigate the list, open details, return to capture and dismiss a transient control from the keyboard. Escape affects only the topmost interaction.
- [ ] **LIST-08** Search title and notes across the local list. Provide clear-filter and no-match states, and preserve the original selection where possible.
- [ ] **LIST-09** Archive and restore a task. Decide when permanent removal is exposed. Verify that clearing a view cannot erase its tasks.
- [ ] **LIST-10** Exercise cold launch, fast entry, completion, reopening and restart with the network disconnected and Shepherd closed. Include a forced write failure and recovery.
- [ ] **LIST-11** Choose initial ordering and a way to raise an urgent item. A visible change of priority must have a predictable effect on ordering.
- [ ] **LIST-12** Make scrolling stable with long titles and thousands of records. After a background update retain the visible anchor or choose an explicit fallback.

### Low-interruption capture

- [ ] **CAP-01** Design the small macOS capture box and its in-app equivalent. Walk through capture with the editor frontmost and with the list frontmost.
- [ ] **CAP-02** Register Option + Space as the default global shortcut, explain conflicts and offer rebinding, and restore the previous app after Enter saves or Escape cancels. On failure retain focus and the draft. Repeated invocation reuses the active draft.
- [ ] **CAP-03** Save one-line captures to Unsorted. Allow an optional project suggestion without automatically accepting it. Let the user classify as personal or coding. Verify zero agent calls before classification.
- [ ] **CAP-04** Handle multiline pastes, links and code fragments. Preserve the original material and separate a short title from notes without silently losing lines.
- [ ] **CAP-05** Decide what context may accompany a capture. Show what is attached before sharing it with an agent. Never require automatic clipboard or editor access.
- [ ] **CAP-06** Run a real workday trial. Record missed saves, focus changes, accidental duplicates and unnecessary steps. Refine the capture path before adding agent features.

**Questions for M1 refinement** — Which context may suggest a project locally? Should capture launch Inbox when it is closed? What should happen when a newly completed row disappears? How should the shortcut conflict UI work?

<a id="m2"></a>
## M2 · Organize work across projects

Depends on a durable list. Build the minimum project model before interviews. The rest can move behind M3 if capture is already useful.

- [ ] **ORG-01** Create, rename, select and archive projects. Keep tasks attached by ID when a project name changes. Preserve unassigned tasks.
- [ ] **ORG-02** Link a project to a repository and reconcile it with a Shepherd project. Resolve two clones with the same folder name explicitly. A missing folder blocks dispatch only.
- [ ] **ORG-03** Extend CAP-03 with filters for Unsorted, personal and coding work. Reclassifying away from coding must invalidate pending pickup and flag already claimed work.
- [ ] **ORG-04** Add direct tag chips, suggestions and typo resolution. Show inherited labels separately so removing a chip has a predictable effect.
- [ ] **ORG-05** Add nested tag placement and filter by ancestor. Reject cycles and test a child visible under two parents.
- [ ] **ORG-06** Add project sections and reorder them. Retain the active task and scroll position across regrouping.
- [ ] **ORG-07** Create subtasks as addressable tasks with independent completion. Show the next open child inline and make the parent reachable from the child.
- [ ] **ORG-08** Add hard blockers and soft After links. Prevent dependency cycles. Finishing and reopening a blocker must update pickup eligibility.
- [ ] **ORG-09** Capture a follow-up that copies context and waits for its source. Unlink without deleting either task.
- [ ] **ORG-10** Add separate start and deadline controls. A future start prevents pickup. A deadline alone changes urgency. Verify local midnight and clock changes.
- [ ] **ORG-11** Support repeats with an explicit missed-occurrence policy. Test duplicate prevention, timezone boundaries, untimed repeats and removing a series.
- [ ] **ORG-12** Compare manual ordering with Taskstream's priority and gap insertion. Decide how user order, blockers and dates combine. Show why a task is first.
- [ ] **ORG-13** Add task history, search shortcuts and saved filters for the views used most often. Restore navigation without discarding editor drafts.
- [ ] **ORG-14** Copy or export a task with its context, excluding credentials and private attachments. Round-trip a representative project through backup and restore.

**Questions for M2** — Is a project a folder, a repository, or a group of repositories? Are tags shared across projects? Which scheduling and recurrence behaviors from Taskstream should change?

<a id="m3"></a>
## M3 · Turn rough todos into specifications

Start with scripted interviews and fake harnesses. A todo remains editable and searchable throughout. No interview response may itself authorize repository writes.

- [ ] **ASK-01** Define the minimum useful spec with examples of a bug, a small feature and an exploratory task. Cover desired behavior, relevant context, constraints, exclusions and observable acceptance checks.
- [ ] **ASK-02** Define readiness rules. Separate missing decisions that could change the result from implementation choices the agent can resolve. A well-specified task can skip questions.
- [ ] **ASK-03** Assess unclear coding tasks in the background after classification. Keep Unsorted out entirely. Require an explicit interview request for each personal task, with no Shepherd handoff. Never interrupt the foreground app. Provide pause and opt-out. The capture action must finish before any agent call.
- [ ] **ASK-04** Build a question queue. Each item names one task, one unresolved decision and why it matters. Let the user switch projects or defer a question without losing progress.
- [ ] **ASK-05** Render suggested answers alongside free text, “I don't know” and “let the implementer decide”. Preserve the user's actual wording separately from generated text.
- [ ] **ASK-06** Show the current spec next to the active question. After an answer, revise only affected sections, show the delta and ask the next material question.
- [ ] **ASK-07** Persist questions, answers, skips, decisions and pending drafts. Restart during an interview and resume on the same question without resubmitting a turn.
- [ ] **ASK-08** Detect contradictory answers, outdated assumptions and repeated questions. Allow editing an earlier answer and invalidate only dependent conclusions.
- [ ] **ASK-09** Add scoped project context. Decide whether the interviewer can read files, search code or inspect issues, and show actual sources used. Treat retrieved content as evidence.
- [ ] **ASK-10** Select an interview harness and model. Report unavailable credentials, unsupported read-only mode, cancellation and usage limits. Offer manual specification when offline.
- [ ] **ASK-11** Bound automated questioning. On stalled progress, show outstanding unknowns and let the user resume, split, defer or finish manually.
- [ ] **ASK-12** Support umbrella specs and individual subtask specs. Show coverage and let the user split a large task into independently releasable work with explicit dependencies.
- [ ] **ASK-13** Store immutable spec revisions with acceptance criteria, assumptions and source answers. Keep manual edits. A late agent response must not overwrite a newer draft.
- [ ] **ASK-14** Present the exact candidate revision for release, including target repository and unresolved risks. Require explicit human approval even for a complete one-line spec. Bind approval to the exact coding task, target and revision.
- [ ] **ASK-15** Replay sample interviews. Test a complete task, ambiguous task, changing requirements, rejected assumption, provider outage and interrupted answer.

**Questions for M3** — Which agent should ask questions? Should it look at the project before asking? Should several tasks be interviewed in parallel? What does “specified enough” mean for a one-line fix? Can an agent decide a detail without asking, and how should it record that choice?

<a id="m4"></a>
## M4 · Hand approved work to Shepherd

Depends on project identity, a versioned spec and explicit approval. Begin with a local fake consumer. The actual Shepherd process owns execution and its own database.

- [ ] **SEND-01** Implement the ownership boundary. The todo app owns capture, user intent and release records. Shepherd owns worktrees, execution, harness approvals and delivery. Record spec approval in Inbox and review decisions in Shepherd.
- [ ] **SEND-02** Choose a local handoff mechanism with explicit app identity, version negotiation and offline behavior. Demonstrate a round trip without reading or writing Shepherd's private tables.
- [ ] **SEND-03** Define the release envelope. Include origin task ID, revision ID, unique release ID, target project, approved spec, checks, dependencies and allowed routing constraints. Exclude incidental private data.
- [ ] **SEND-04** Require coding classification, explicit approval for the current revision, an available project, elapsed start time, no blockers and no cancellation. Show the precise reason an otherwise ready task cannot run.
- [ ] **SEND-05** Persist the pending release before advertising it. Shepherd can be closed. Reopening either app must reconcile pending work and display when status was last confirmed.
- [ ] **SEND-06** Implement an atomic claim and receipt. Persist the mapping from release ID to Shepherd task ID. Simulate a crash after acceptance but before acknowledgement. Redelivery must find the same task.
- [ ] **SEND-07** Pick the highest-priority eligible unblocked task when capacity opens. Enforce per-project limits atomically and define ties, pause and manual override. Show which task is next and why another was skipped.
- [ ] **SEND-08** Add a claim-time check for changed specs and blockers. Withdraw a queued revision safely. After a run starts, make the user choose whether to continue, cancel or send a revision as follow-up.
- [ ] **SEND-09** Mirror execution events with stable IDs and sequence numbers. Ignore duplicates, recover gaps from a current snapshot and prevent stale events from closing a newer revision.
- [ ] **SEND-10** Link in both directions. Open the exact Shepherd task from the todo and recover originating intent and approved revision from the execution record.
- [ ] **SEND-11** Distinguish paused intake, withdrawn release, cancelled running turn, interrupted app and archived task. A lost connection alone cannot prove work stopped.
- [ ] **SEND-12** Exercise both startup orders, duplicate pickup, dropped receipts, stale clients and simultaneous edits. Confirm that completed work is never silently dispatched again.

**Questions for M4** — Should both apps need to be open for pickup? May work start immediately while the user is away? How should multi-repo tasks be split? What should happen when a blocker is reopened mid-run?

<a id="m5"></a>
## M5 · Implement, verify independently and present for human review

Keep the existing Shepherd workspace decisions in force. Any substantial change to its controls needs a separate design decision. Add the automation behind a per-project switch first.

- [ ] **RUN-01** Define capability requirements separately for interviewer, implementer and reviewer. Route through Shepherd's configured pool and respect project restrictions, quota, availability, model options and manual overrides.
- [ ] **RUN-02** Record the selected harness, model, reason and fallback for each role. When no eligible adapter exists, pause with a specific remedy instead of weakening the request.
- [ ] **RUN-03** Start the mapped task using Shepherd's existing draft, prompt and worktree machinery. Record the base commit and approved spec revision before any edits.
- [ ] **RUN-04** Send a structured implementation brief with approved scope, expected checks, repository guidance and stop conditions. Never pass private interview history by default.
- [ ] **RUN-05** Forward questions and permission requests with enough task and tool context to route answers. The todo app must not auto-answer a Shepherd approval.
- [ ] **RUN-06** Collect implementation evidence. Save the exact base and candidate, changed files, diff, test commands, outcomes, skipped checks and reported limitations. Handle uncommitted changes explicitly.
- [ ] **RUN-07** Start a separate reviewer session against a fixed candidate snapshot. Give it the agreed spec and evidence. Keep it independent of the implementer's conversation and unable to modify the candidate.
- [ ] **RUN-08** Require a verdict with per-criterion evidence and findings containing severity, location, reproduction and expected behavior. Distinguish changes requested, pass, inconclusive and blocked.
- [ ] **RUN-09** Show every round of findings in Shepherd and wait. Only route fixes the user authorizes to the implementer on the same task. Test that a second round requires a fresh decision. Preserve every review round. Re-run affected checks and review the new candidate independently.
- [ ] **RUN-10** Define retry, elapsed-time and cost limits. Escalate repeated findings, conflicting recommendations, unknown requirements or exhausted budgets to the user. Never count a failed review call as a pass.
- [ ] **RUN-11** Detect changed work while reviewing. Invalidate stale verdicts when the diff, base or approved spec changes. Handle no-change output separately from a successful code review.
- [ ] **RUN-12** Show a status and summary in Inbox. Open the corresponding task in Shepherd for a human review packet with the requested outcome, summary, criterion results, verification, known concerns, diff link and prior rounds. Include a path to review early, even when automatic review is blocked.
- [ ] **RUN-13** Accept human feedback in Shepherd and send authorized changes back into the implementation and review loop. If the user changes scope, return to the spec step and request release of the new revision.
- [ ] **RUN-14** Record the final human decision in Shepherd and mirror it to Inbox. Keep human acceptance, merge, archive and todo completion distinct. Pin decisions to the reviewed candidate. Clarify which action marks the todo complete and how reopening works.
- [ ] **RUN-15** Recover after shutdown or harness loss without duplicate runs. Preserve the interrupted stage, worktree and last known evidence. Explicitly offer replay if the adapter cannot resume.
- [ ] **RUN-16** Test with deterministic fake agents. Assert zero fix turns before authorization and no merge from a reviewer verdict. Include pass on first review, fix then pass, rejection by the user, a stale diff, missing evidence, unavailable reviewer, blocked approval, budget exhaustion and cancellation.

**Questions for M5** — Must the reviewer use a different model or provider, or only a separate session? Can the reviewer rerun tests in isolation? Who can authorize extra expense? Does acceptance mean merge, archive, or simply that the result is good?

<a id="m6"></a>
## M6 · Bring over the remaining useful Taskstream features

These items are candidates for later refinement. Move any prerequisite forward when a real workflow needs it. Keep the local list usable without external accounts.

- [ ] **EXT-01** Build a unified attention view for unanswered questions, blocked runs, reviews and local errors. Distinguish unread, deferred and resolved. Keep badges quiet while coding.
- [ ] **EXT-02** Add notification controls, quiet hours, privacy-safe previews and a bounded diagnostic log. No prompt, secret or private notes in default system notifications.
- [ ] **EXT-03** Add integration identity and explicit per-project linking. Show exactly which local fields can leave the machine and allow disabling future synchronization.
- [ ] **EXT-04** Add Todoist project import, pairing and unpairing. Preserve sections, labels, parents, priorities and due times. Imported items cannot arrive preapproved for Shepherd.
- [ ] **EXT-05** Add opt-in Todoist capture and edit sync. Handle conflicts, retries, remote deletion and completion without duplicating tasks or resurrecting deleted items.
- [ ] **EXT-06** Add GitHub issue intake, repo mappings, labels, comments and sub-issue links. Treat issue bodies as task context, never execution permission.
- [ ] **EXT-07** Add optional issue updates and completion rules. Define what to do on human rejection, merge, rollback and reopen. Keep provider actions separate from local completion.
- [ ] **EXT-08** Add sync history and retry controls. Verify an incomplete remote listing never deletes unseen tasks. Separate failed operations from informational events.
- [ ] **EXT-09** Decide which noncoding automations deserve a first-class view. Model waits, template versions, manual decisions and cancellation without creating a second coding scheduler.
- [ ] **EXT-10** Add managed task ownership and capture controls if imported or generated tasks need them. Protect completed and locally modified tasks when detaching.
- [ ] **EXT-11** Evaluate Travel checklists as a personal workflow. If retained, generate ordinary local tasks from trip length and activities and test that they never enter the coding queue.
- [ ] **EXT-12** Decide whether to migrate existing data. Offer a dry run with counts and conflicts. Keep Taskstream usable alongside Inbox and avoid enabling duplicate remote writes.
- [ ] **EXT-13** Add command search for tasks, projects and actions. Show shortcut conflicts and disabled reasons. Use the same actions as the visible controls.
- [ ] **EXT-14** Package the supported desktop targets. Verify clean install, upgrade, backup restore, shortcut access, native window controls and relaunch with no agents installed.

## Taskstream coverage

Use the [feature map](../taskstream/feature-map.md) for exact prior behavior. The references below allocate all 54 entries for consideration. They do not require copying the layout or every behavior.

| Taskstream IDs | Proposed destination | Decision for Inbox |
| --- | --- | --- |
| SHELL-01–04 | BASE, LIST, CAP | Durable local data, independent capture and keyboard navigation |
| TAG-01–04 | ORG-01–06 | Project identity, tags, directories, sections |
| LIST-01–04 | LIST, ORG-12 | Capture and completion first, revisit ranking and collapsed chains |
| EDIT-01–04 | LIST-06, ORG-04, ORG-14 | Editing, draft protection, tags and copy |
| REL-01–04 | ORG-07–09 | Subtasks, blockers, soft order and follow-ups |
| TIME-01–04 | ORG-10–11 | Separate eligibility from urgency, define recurrence explicitly |
| APP-01–04 | BASE, EXT-02, EXT-09–11 | Settings and ownership as needed, Travel deferred |
| FLOW-01–02 | EXT-09, SEND | Personal automation stays separate from Shepherd pickup |
| AGENT-01–04 | ASK, RUN | Inbox interviews and question queue, Shepherd execution sessions and approvals |
| CODE-01–05 | ASK, SEND, RUN | Preserve specs and rounds, replace Taskstream's coding stepper with an explicit handoff |
| CODE-06–08 | Shepherd | Leave worktrees, merge, PR policy and cleanup to Shepherd. Track missing capabilities there |
| SYNC-01–07 | EXT-03–08 | Explicit opt-in and separate provider links |
| OPS-01–02 | EXT-01–02, EXT-08 | Split actionable attention from historical records |
| WEB-01–03 | EXT-13, LIST, ASK | Borrow useful search and keyboard patterns. Browser parity is outside this desktop plan |

## Repository integration notes

<a id="base-01"></a>
### BASE-01 · Cargo workspace decision

[Inbox](../../apps/inbox/Cargo.toml) owns a desktop workspace with the [Nimbra demo](../../demos/nimbra/Cargo.toml) and, until BASE-02, [nimbra-ui](../../demos/nimbra/ui/Cargo.toml). Both binaries use the same Dioxus 0.7.10 and UI source. Moving the demo lockfile to `apps/inbox/Cargo.lock` added only the Inbox package. The [root workspace](../../Cargo.toml) keeps its existing lockfile and Shepherd dependencies.

An isolated Cargo resolution with Inbox as a root member failed. Dioxus Desktop 0.7.10 requires Cocoa ^0.26.1. The desktop-tauri demo pins 0.26.0. Raising that pin in the experiment exposed the same exact 0.26.0 requirement in gpui-pre-macos 0.3.4. The installed Wry 0.53.5 and 0.55.1 manifests also pin different WebKitGTK releases (2.0.1 and 2.0.2).

For BASE-02, the isolated copy successfully resolved `libs/nimbra-ui` as a root member with Dioxus's library feature only. Both desktop targets consumed it by path and Shepherd still resolved. Move the source once, remove its temporary desktop workspace membership and package workspace pointer, and change the single desktop workspace dependency path. Review the root lockfile changes then, including the WebAssembly dependency updates observed in the experiment.

Run these checks from the repository root. The root workspace test command alone does not compile the Dioxus binaries.

```sh
direnv exec . cargo build --locked --manifest-path apps/inbox/Cargo.toml --workspace --target-dir .cache/nimbra/target
direnv exec . cargo tree --locked -p shepherd --depth 0
direnv exec . cargo run --locked --manifest-path apps/inbox/Cargo.toml --target-dir .cache/nimbra/target
```

### Existing code to reuse

- [Nimbra's design notes](../../demos/nimbra/DESIGN.md) and [gallery](../../demos/nimbra/gallery.rs) provide the appearance and interaction baseline. Separate generic theme and controls from mail-specific state. Reuse an existing component before adding one.
- [Taskstream storage](../../libs/storage/src/lib.rs) has useful task and relation semantics. Evaluate reusable code independently of its GPUI app. The desktop entry point currently seeds an in-memory database, which cannot satisfy restart persistence.
- [Shepherd's goal](../../apps/shepherd/docs/spec/goal.md), [workspace UI](../../apps/shepherd/docs/spec/workspace-ui.md), [commands](../../libs/shep-core/src/commands.rs), [task states](../../libs/shep-core/src/tasks.rs) and [core](../../libs/shep-core/src/shep_core.rs) describe the existing execution side. Internal Rust commands are integration candidates, not an existing cross-app transport. Shepherd's `ready` means a session can take input. Inbox's released status means a spec can be claimed. Neither means the change passed automated review.
- Keep routine tests offline. Use deterministic harness recordings or fakes, disposable repositories and test profiles. Follow the repository's [live-agent rules](../../AGENTS.md) for separately authorized live checks.

## Refinement card

Copy this under one checkbox when it comes up. Delete irrelevant fields and link decisions that affect other items.

| Field | What to record |
| --- | --- |
| Task and trigger | Who is doing what, from which screen or shortcut? |
| Example | A real input and the visible outcome the user expects |
| Questions | The smallest set of unresolved decisions that can change the result |
| Decisions and scope | Agreed behavior, explicit exclusions and any permitted assumptions |
| State and authority | What persists, which app owns it, what may leave the machine and who can approve it |
| Failure and recovery | Cancellation, restart, duplicate actions and stale results |
| Acceptance | One happy path and one counterexample with observable outcomes |
| Dependencies and evidence | Prerequisite IDs, affected files, checks run and review result |
