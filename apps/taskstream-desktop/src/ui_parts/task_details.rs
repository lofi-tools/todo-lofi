use std::cell::RefCell;
use std::rc::Rc;
use std::sync::LazyLock;

use gpui::Focusable as _;
use gpui::{
    AnyElement, App, AppContext, Bounds, BoxShadow, ClickEvent, Context, Div, Entity, EventEmitter,
    InteractiveElement, IntoElement, KeyBinding, ParentElement, PathBuilder, Pixels, Render, Rgba,
    StatefulInteractiveElement, Styled, Subscription, Window, canvas, deferred, div, hsla, phi,
    point, prelude::FluentBuilder, px, quad, relative, rems, rgb, size, svg,
};
use gpui_component::Disableable;
use gpui_component::Sizable;
use gpui_component::StyledExt;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_component::scroll::ScrollableElement;
use gpui_component::{Icon, IconName};
use storage::TaskWithMeta;
use storage::prelude::{
    CODING_PHASES, RecipeEdge, RunNote, RunStepView, RunView, SubtaskCoverage, coding_recipes,
    coverage_summary, run_notes, subtask_coverage,
};
use storage::workflow::parse_recipe;

use crate::components::Checkbox;
use crate::components::{
    DateTimePicker, DateTimePickerEvent, MiniTaskItem, mini_task_list, tag_chip,
};
use crate::store::Store;
use crate::theme::{APP_BG, CARD_BG, HAIRLINE, PANEL_HOVER};

use super::agent_pane::build_task_context;
use super::repeat_picker::{RepeatPicker, RepeatPickerEvent, repeat_label};
use super::task_picker::{TaskPicker, TaskPickerEvent};

/// Where a phase sits in the run, derived from its step rows. A re-spec cycle
/// leaves earlier steps done while a fresh one is open, so an open step wins
/// over a done one of the same node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PhaseState {
    Pending,
    Active,
    Done,
}

fn phase_state(steps: &[RunStepView], node_id: &str) -> PhaseState {
    let mut seen = false;
    for step in steps.iter().filter(|step| step.node.id == node_id) {
        if !step.task.done {
            return PhaseState::Active;
        }
        seen = true;
    }
    if seen {
        PhaseState::Done
    } else {
        PhaseState::Pending
    }
}

/// The one step the run is waiting on, if any. Coding runs keep a single
/// open step per cycle.
fn current_step(steps: &[RunStepView]) -> Option<&RunStepView> {
    steps.iter().find(|step| !step.task.done)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StepLink {
    from: usize,
    to: usize,
    lane: usize,
}

fn step_graph_layout(rows: &[&str], edges: &[RecipeEdge]) -> (Vec<usize>, Vec<StepLink>) {
    let mut links = Vec::new();
    for (from, node_id) in rows.iter().enumerate() {
        for edge in edges.iter().filter(|edge| edge.from == *node_id) {
            let targets = rows.iter().enumerate().filter(|(_, id)| edge.to == **id);
            let target = targets
                .clone()
                .find(|(index, _)| *index > from)
                .or_else(|| targets.rev().find(|(index, _)| *index < from));
            if let Some((to, _)) = target {
                links.push((from, to));
            }
        }
    }
    links.sort_unstable_by_key(|&(from, to)| (from.min(to), from.max(to), from));
    links.dedup();

    let mut lane_ends = Vec::new();
    let mut node_lanes = Vec::with_capacity(rows.len());
    let mut routed_links: Vec<StepLink> = Vec::with_capacity(links.len());
    let mut links = links.into_iter().peekable();
    for row in 0..rows.len() {
        let free_lane = |lane_ends: &[usize]| {
            lane_ends
                .iter()
                .position(|end| *end <= row)
                .unwrap_or(lane_ends.len())
        };
        let lane = routed_links
            .iter()
            .filter(|link| link.from.max(link.to) == row)
            .map(|link| link.lane)
            .min()
            .unwrap_or_else(|| free_lane(&lane_ends));
        node_lanes.push(lane);
        let mut preferred_lane = Some(lane);
        while let Some((from, to)) = links.next_if(|(from, to)| (*from).min(*to) == row) {
            let lane = preferred_lane
                .take()
                .unwrap_or_else(|| free_lane(&lane_ends));
            let end = from.max(to);
            if let Some(lane_end) = lane_ends.get_mut(lane) {
                *lane_end = end;
            } else {
                lane_ends.push(end);
            }
            routed_links.push(StepLink { from, to, lane });
        }
    }
    (node_lanes, routed_links)
}

type StepAnchors = Rc<RefCell<Vec<Option<(Bounds<Pixels>, Rgba)>>>>;

struct StepGraph {
    node_lanes: Vec<usize>,
    links: Vec<StepLink>,
    anchors: StepAnchors,
    width: Pixels,
}

impl StepGraph {
    const LANE_WIDTH: f32 = 12.;

    fn new(rows: &[&str], edges: &[RecipeEdge]) -> Self {
        let (node_lanes, links) = step_graph_layout(rows, edges);
        let last_lane = node_lanes
            .iter()
            .copied()
            .chain(links.iter().map(|link| link.lane))
            .max();
        Self {
            node_lanes,
            links,
            anchors: Rc::new(RefCell::new(vec![None; rows.len()])),
            width: px(last_lane.map_or(0., |lane| (lane + 1) as f32 * Self::LANE_WIDTH)),
        }
    }

    fn anchor(&self, row: usize, color: Rgba) -> impl IntoElement + use<> {
        let anchors = self.anchors.clone();
        canvas(
            move |bounds, _, _| {
                if let Some(anchor) = anchors.borrow_mut().get_mut(row) {
                    *anchor = Some((bounds, color));
                }
            },
            |_, (), _, _| {},
        )
        .w(self.width)
        .flex_none()
        .self_stretch()
    }

    fn render(self, rows: Vec<AnyElement>) -> Div {
        // Paint the links together after layout supplies the centers of the rows.
        div()
            .relative()
            .v_flex()
            .gap_1()
            .ml_2()
            .children(rows)
            .child(
                canvas(|_, _, _| {}, move |_, (), window, _| self.paint(window))
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
    }

    fn paint(&self, window: &mut Window) {
        let anchors = self.anchors.borrow();
        let lane_center = |bounds: Bounds<Pixels>, lane: usize| {
            bounds.left() + px((lane as f32 + 0.5) * Self::LANE_WIDTH)
        };
        for link in &self.links {
            let Some((from, _)) = anchors.get(link.from).copied().flatten() else {
                continue;
            };
            let Some((to, _)) = anchors.get(link.to).copied().flatten() else {
                continue;
            };
            let (Some(&source_lane), Some(&target_lane)) =
                (self.node_lanes.get(link.from), self.node_lanes.get(link.to))
            else {
                continue;
            };
            let start = point(lane_center(from, source_lane), from.center().y);
            let end = point(lane_center(to, target_lane), to.center().y);
            let route = lane_center(from, link.lane);
            let bend = px(((end.y - start.y).as_f32() / 3.).clamp(-10., 10.));
            let mut path = PathBuilder::stroke(px(1.25));
            path.move_to(start);
            path.curve_to(point(route, start.y + bend), point(route, start.y));
            path.line_to(point(route, end.y - bend));
            path.curve_to(end, point(route, end.y));
            match path.build() {
                Ok(path) => window.paint_path(path, rgb(0x737373)),
                Err(error) => tracing::error!(%error, "Failed to draw a workflow connection"),
            }
        }
        for (anchor, &lane) in anchors.iter().zip(&self.node_lanes) {
            if let Some((bounds, color)) = *anchor {
                let radius = px(3.);
                let center = point(lane_center(bounds, lane), bounds.center().y);
                window.paint_quad(quad(
                    Bounds::centered_at(center, size(radius * 2., radius * 2.)),
                    radius,
                    color,
                    px(0.),
                    color,
                    gpui::BorderStyle::default(),
                ));
            }
        }
    }
}

/// Placeholder title for a coding phase that has not materialized yet, kept
/// in step with the seeded `coding-task` recipe's node titles so the roadmap
/// rows read like the real steps they preview.
fn phase_roadmap_title(phase: &str) -> &'static str {
    match phase {
        "interview" => "Interview & spec the feature",
        "spec" => "Approve the spec",
        "implement" => "Implement the feature",
        "review" => "Review & annotate",
        "merge" => "Merge the branch",
        _ => "Complete the next coding step",
    }
}

/// The label a step row shows. The seeded `coding-task` interview node spells
/// out "the feature", which crowds the row's two actions; recipes are
/// immutable per install, so the shorter form lives here rather than in the
/// seed. Every other step shows its own task title.
fn step_row_title(step: &RunStepView) -> String {
    match step.node.title.as_str() {
        "Interview & spec the feature" => "Interview & spec".to_string(),
        _ => step.task.title.clone(),
    }
}

/// The UI's cycle counter: the run starts at round 1 and every rejection
/// opens a new one. Derived from the log rather than from the step rows,
/// because a rejection tombstones the previous cycle's steps.
fn round_number(notes: &[RunNote]) -> usize {
    1 + notes.iter().filter(|note| note.kind == "reject").count()
}

/// The PR step refusing over uncommitted work is a state, not a failure: the
/// panel lists the changed paths and offers to commit them and continue
/// (§6.7). Returns those paths when the action refused for that reason, and
/// `None` for every other error, which stays an inline reason.
fn refused_worktrees(failure: Option<&anyhow::Error>) -> Option<Vec<(String, Vec<String>)>> {
    failure
        .and_then(|error| error.downcast_ref::<storage::DirtyWorktrees>())
        .map(|dirty| dirty.worktrees.clone())
}

/// A branch that could not be brought up to date with its base is the same kind
/// of state: the rebase was aborted, so nothing is half-applied, and the panel
/// names the paths that clashed rather than showing a bare error. There is no
/// button for it on purpose — the conflict is the user's (or their agent's) to
/// settle in the checkout the pane is already pointed at, and the app's job is
/// to say where and what.
fn blocked_rebases(failure: Option<&anyhow::Error>) -> Option<Vec<storage::RebaseConflict>> {
    failure
        .and_then(|error| error.downcast_ref::<storage::RebaseConflicts>())
        .map(|conflicts| conflicts.worktrees.clone())
}

/// Whether a run's merge step acts as the PR step: one of its worktrees pushes
/// to a github.com remote (decision 17 selects the local merge only where no
/// such remote exists, and decision 35 forbids both at once).
fn acts_as_pull_request_step(worktrees: &[storage::RunWorktree], run_id: u64) -> bool {
    worktrees
        .iter()
        .any(|worktree| worktree.run_id == run_id && !worktree.remote.is_empty())
}

/// Everything the stepper needs beyond the run view itself: the sub-tasks the
/// model hung off each phase step, and the run's worktrees and pull requests
/// (§6.5). Fetched in one pass after an action so the panel cannot show a step
/// list from one moment and a PR list from another.
async fn load_run_extras(
    store: &Store,
    run_id: Option<u64>,
    step_ids: Vec<u64>,
    cx: &impl gpui::AppContext,
) -> (
    std::collections::HashMap<u64, Vec<TaskWithMeta>>,
    Vec<storage::RunWorktree>,
    Vec<storage::RunPullRequest>,
) {
    let step_subtasks = if step_ids.is_empty() {
        std::collections::HashMap::new()
    } else {
        match store.subtasks_map(step_ids, cx).await {
            Ok(map) => map,
            Err(error) => {
                tracing::error!("Failed to fetch step sub-tasks: {error}");
                std::collections::HashMap::new()
            }
        }
    };
    let (run_worktrees, run_pull_requests) = match run_id {
        Some(run_id) => (
            store
                .coding_run_worktrees(run_id, cx)
                .await
                .unwrap_or_default(),
            store
                .coding_run_pull_requests(run_id, cx)
                .await
                .unwrap_or_default(),
        ),
        None => (Vec::new(), Vec::new()),
    };
    (step_subtasks, run_worktrees, run_pull_requests)
}

/// Assign each log entry its cycle (1-based) by counting rejections, then
/// return the log newest-first for display.
fn notes_by_round(notes: &[RunNote]) -> Vec<(usize, RunNote)> {
    let mut round = 1;
    let mut tagged = Vec::with_capacity(notes.len());
    for note in notes {
        tagged.push((round, note.clone()));
        if note.kind == "reject" {
            round += 1;
        }
    }
    tagged.reverse();
    tagged
}

/// The self-contained interview prompt the app drops into the agent pane for
/// the coding-run `interview` phases. It is fully expanded here (never the raw
/// `/interview` slash form): the pane's ACP agent is `opencode`, which does not
/// register an `interview` command and silently drops unknown `/`-prefixed
/// prompts, so the app sends the complete instruction as an ordinary prompt.
/// The final line is the request to interview (`Request to interview: …`).
const INTERVIEW_BASE_PROMPT: &str = "\
You are running an interview for a feature request. Your job is to gather context \
and ask clarifying questions before saving a detailed spec.

## Rules

- This phase cannot change files. Read, search and inspect as much as you \
   need, but never write, edit or patch a file.
- Save the finished spec with the `set_spec` tool. Do not write a spec file; \
   the app stores the spec for you.
- On a later round, call `get_spec` first to read the spec you are revising.

## Process

1. First, gather relevant context about the request — read files, search the \
   codebase, check existing docs — whatever helps you understand the current \
   state.
2. Then ask clarifying questions in several rounds. Ask about edge cases, \
   preferences, constraints, and design decisions — the things you cannot infer \
   on your own. Use the `ask_user` tool when it is available; otherwise write \
   the questions out in the conversation.
3. When you have enough context, call `set_spec` with the detailed spec: \
   requirements, constraints, decisions, open questions, and the planned \
   approach.

## Final reply

- After saving the spec, reply with a short summary of what it covers.

## Request

Request to interview: ";

/// The open subtasks of a run, in id order: the audience of the interview's
/// coverage contract and of the coverage line (decision #11).
fn open_subtasks(subtasks: &[TaskWithMeta]) -> Vec<&TaskWithMeta> {
    subtasks.iter().filter(|task| !task.done).collect()
}

/// The interview prompt's subtask section (§8.1): the app enumerates the open
/// subtasks and states the coverage contract, so the model cannot miss one.
/// Omitting it entirely when there are none keeps a plain feature's prompt
/// identical to today's.
fn subtask_coverage_brief(subtasks: &[TaskWithMeta]) -> Option<String> {
    let open = open_subtasks(subtasks);
    if open.is_empty() {
        return None;
    }
    let mut brief = format!(
        "\n\n## Subtasks that must be covered\n\nThis feature has {} open subtasks. For each one, either save its own spec (`set_spec` with `subtasks: [{{ task_id, spec }}]`) or mark it as covered by the feature spec (`covered: [task_id]`). Do not leave one undecided.\n",
        open.len()
    );
    for subtask in open {
        brief.push_str(&format!("\n- #{} {}", subtask.id, subtask.title));
    }
    Some(brief)
}

/// The prompt the app drops into the agent pane for a phase (§8.1 of the
/// coding workflow spec). The user edits and sends it; nothing is auto-sent.
fn phase_prompt(
    task: &TaskWithMeta,
    notes: &[RunNote],
    branch: Option<&str>,
    phase: &str,
    subtasks: &[TaskWithMeta],
) -> String {
    let context = build_task_context(task);
    match phase {
        "interview" => {
            // The id travels with the title: this is where the coding tools are
            // first called, and every one of them resolves a run from a task
            // id. A prompt that names the task by title alone leaves the model
            // to invent the id they ask for.
            let mut target = format!("Task #{}: {}", task.id, task.title.trim());
            if let Some(description) = task.description.as_deref()
                && !description.is_empty()
            {
                target.push_str(&format!("\n\n{description}"));
            }
            let round = round_number(notes);
            if round > 1 {
                let last_rejection = notes.iter().rfind(|note| note.kind == "reject");
                target.push_str(&format!("\n\nThis is round {round}."));
                if let Some(note) = last_rejection
                    && !note.body.trim().is_empty()
                {
                    target.push_str(&format!(
                        " The last review rejected the result: {}",
                        note.body
                    ));
                }
            }
            if let Some(brief) = subtask_coverage_brief(subtasks) {
                target.push_str(&brief);
            }
            format!("{INTERVIEW_BASE_PROMPT}{target}")
        }
        "implement" => {
            let mut prompt = String::from("Implement the approved spec.\n\n");
            prompt.push_str(&context);
            if let Some(spec) = task.spec.as_deref().filter(|spec| !spec.is_empty()) {
                prompt.push_str(&format!("\n\nSpec:\n{spec}"));
            }
            // Every open subtask spec is inlined too (decision #18): the
            // implementer works from the whole approved scope, not the umbrella
            // alone. A covered subtask contributes its title only — its detail
            // is in the umbrella.
            let covered: Vec<&TaskWithMeta> = subtasks
                .iter()
                .filter(|subtask| subtask_coverage(subtask) == SubtaskCoverage::Covered)
                .collect();
            for subtask in open_subtasks(subtasks) {
                let own = subtask
                    .spec
                    .as_deref()
                    .filter(|spec| !spec.trim().is_empty());
                if let Some(spec) = own {
                    prompt.push_str(&format!(
                        "\n\n### {} (subtask #{})\n{spec}",
                        subtask.title, subtask.id
                    ));
                }
            }
            if !covered.is_empty() {
                let bullets: Vec<String> = covered
                    .iter()
                    .map(|subtask| format!("- {} (subtask #{})", subtask.title, subtask.id))
                    .collect();
                prompt.push_str(&format!(
                    "\n\nCovered by the feature spec:\n{}",
                    bullets.join("\n")
                ));
            }
            let annotations: Vec<String> = notes
                .iter()
                .filter(|note| matches!(note.kind.as_str(), "annotation" | "reject"))
                .map(|note| format!("- {} ({}): {}", note.kind, note.phase, note.body))
                .collect();
            if !annotations.is_empty() {
                prompt.push_str(&format!("\n\nFeedback so far:\n{}", annotations.join("\n")));
            }
            let branch = branch.unwrap_or("the feature branch");
            prompt.push_str(&format!("\n\nWork on branch `{branch}`. Do not merge it."));
            prompt
        }
        "review" => {
            // One line naming the subtasks and their coverage, so the reviewer's
            // summary can say whether the branch did what the specs asked (§8.3).
            let mut state = String::new();
            let listing: Vec<String> = open_subtasks(subtasks)
                .into_iter()
                .map(|subtask| {
                    let coverage = match subtask_coverage(subtask) {
                        SubtaskCoverage::Own => "has its own spec",
                        SubtaskCoverage::Covered => "covered by the feature spec",
                        SubtaskCoverage::Unspecced => "no spec yet",
                        SubtaskCoverage::NotApplicable => "done",
                    };
                    format!("#{} {} ({coverage})", subtask.id, subtask.title)
                })
                .collect();
            if !listing.is_empty() {
                state = format!("\n\nOpen subtasks: {}", listing.join("; "));
            }
            format!(
                "{context}{state}\n\nSummarise what you changed on `{}` and call `complete_phase`, then wait for my review notes.",
                branch.unwrap_or("the feature branch")
            )
        }
        "sub-interview" => {
            let mut target = task.title.clone();
            if let Some(description) = task.description.as_deref()
                && !description.is_empty()
            {
                target.push_str(&format!("\n\n{description}"));
            }
            format!("{INTERVIEW_BASE_PROMPT}{target}")
        }
        other => format!("{context}\n\nContinue the {other} phase."),
    }
}

/// The run meta's coverage clause (decision #11/#25): `spec covers 2/3
/// subtasks`, over the open subtasks. `None` when the run has no subtasks, so
/// a plain feature's meta line is unchanged.
fn coverage_clause(subtasks: &[TaskWithMeta]) -> Option<(String, bool)> {
    let summary = coverage_summary(subtasks);
    if summary.total == 0 {
        return None;
    }
    Some((
        format!("spec covers {}/{} subtasks", summary.covered, summary.total),
        summary.covered < summary.total,
    ))
}

/// How long after an outside mousedown closed a picker card before the
/// toggle button treats a click as a fresh open rather than the same click
/// that closed it (via `on_mouse_down_out`).
const OUTSIDE_CLOSE_IGNORE_WINDOW: std::time::Duration = std::time::Duration::from_millis(300);

/// How long the "Copied" note stays beside the control that copied.
const COPIED_HINT_WINDOW: std::time::Duration = std::time::Duration::from_millis(1200);

/// The description's hover group: its copy control stays hidden until the
/// description is hovered, so the pane's main body of text is not permanently
/// decorated.
const DESCRIPTION_HOVER_GROUP: &str = "details-description";

/// Diameter of the details header's done checkbox. Kept in one place because
/// the title's first-line centering is computed from it.
const CHECKBOX_SIZE: f32 = 22.;

/// Downward nudge applied on top of the first-line centering, so the box's
/// optical center sits on the title's first line instead of a touch high.
const CHECKBOX_TOP_NUDGE: f32 = 3.;

#[derive(Clone)]
pub enum TaskDetailsEvent {
    Toggled {
        task_id: u64,
        done: bool,
    },
    TitleCommitted {
        task_id: u64,
        title: String,
    },
    PendingConfirmed {
        selected: Option<TaskWithMeta>,
    },
    PendingCancelled,
    SelectTask {
        task_id: u64,
    },
    /// Fresh DB state after a write, for syncing the task list row.
    TaskRefreshed(TaskWithMeta),
    /// A subtask was created; the task list reloads its current view.
    SubtaskCreated,
    /// A follow-up task was created; the task list reloads its current view.
    FollowUpCreated,
    /// A coding phase action changed run state; the task list and workflow
    /// panel reload (steps may have spawned or completed).
    CodingChanged,
    /// Put a composed phase prompt into the agent pane and switch to it. The
    /// user still edits and sends it. `task_id` travels with it so the app can
    /// hand the launched process a session bound to that task: the prompt names
    /// the task, and the coding tools resolve their run from it.
    CodingLaunch {
        phase: String,
        prompt: String,
        task_id: u64,
    },
    /// Stop the current phase's agent turn from the run's Workflow row
    /// (decision #27). The layout forwards it to the agent pane's stop-turn.
    CodingStopPhase,
    /// The close button dismissed the pane: deselect the current task.
    Deselected,
}

/// Something that should happen once the current field edits are resolved.
/// `Select`/`Deselect` navigate; `BeginField` opens another field editor;
/// `Stay` only prompts for the dirty field itself.
#[allow(clippy::large_enum_variant)]
#[derive(Clone)]
enum PendingTarget {
    Select(TaskWithMeta),
    Deselect,
    BeginField(EditedField),
    Stay,
}

/// A field with an open inline editor, in focus-stack order: the last entry
/// is the innermost edit and is unwound first by Esc or sequential discard.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EditedField {
    Title,
    Description,
    Tags,
}

impl EditedField {
    fn name(self) -> &'static str {
        match self {
            EditedField::Title => "title",
            EditedField::Description => "description",
            EditedField::Tags => "tags",
        }
    }
}

/// Which copy control last put something on the clipboard. The pane says
/// "Copied" beside that one and not beside the other, so a pair of copy
/// buttons cannot both claim the same click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Copied {
    /// The whole task as JSON, from the header's button.
    Task,
    /// The description on its own, from the description block.
    Description,
}

/// Key context for the inline tag editor, so Tab/Up/Down act on the
/// suggestion list instead of the bare input bindings. Shared with the tag
/// settings card's parent-tag editor, so both react to the same keys.
pub(crate) const TAG_EDITOR_CONTEXT: &str = "TagEditor";

/// Tab while typing a tag: flush the pending text as a chip.
#[derive(gpui::Action, Clone, PartialEq, Eq, serde::Deserialize)]
#[action(namespace = tag_editor, no_json)]
pub(crate) struct TagConfirmText;

/// Move the tag suggestion highlight.
#[derive(gpui::Action, Clone, PartialEq, Eq, serde::Deserialize)]
#[action(namespace = tag_editor, no_json)]
pub(crate) struct TagSuggestPrev;

/// Move the tag suggestion highlight.
#[derive(gpui::Action, Clone, PartialEq, Eq, serde::Deserialize)]
#[action(namespace = tag_editor, no_json)]
pub(crate) struct TagSuggestNext;

/// Register the tag editor's key bindings. Called once at startup, after
/// `gpui_component::init`, so these win over the bare input bindings.
pub fn init_tag_editor_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", TagConfirmText, Some(TAG_EDITOR_CONTEXT)),
        KeyBinding::new("up", TagSuggestPrev, Some(TAG_EDITOR_CONTEXT)),
        KeyBinding::new("down", TagSuggestNext, Some(TAG_EDITOR_CONTEXT)),
    ]);
}

/// Pending misspelling choice in the tag editor: the typed text plus the
/// close existing tag it may have meant.
#[derive(Clone)]
struct TagConfirm {
    typed: String,
    suggestion: String,
}

/// Subsequence fuzzy rank, lower is better. Mirrors the task picker's
/// matching so tag search feels the same.
fn rank_tag(query: &str, label: &str) -> Option<usize> {
    if query.is_empty() {
        return Some(0);
    }
    let query = query.to_lowercase();
    let label_lower = label.to_lowercase();
    if let Some(rest) = label_lower.strip_prefix(&query) {
        return Some(rest.len());
    }
    let mut search = label_lower.char_indices().peekable();
    let mut matched: Vec<usize> = Vec::new();
    for q in query.chars() {
        loop {
            match search.next() {
                Some((index, c)) if c == q => {
                    matched.push(index);
                    break;
                }
                Some(_) => continue,
                None => return None,
            }
        }
    }
    let spread = matched.last().copied().unwrap_or(0) - matched.first().copied().unwrap_or(0);
    Some(label_lower.len() + spread)
}

/// Levenshtein edit distance over chars, for the misspelling check.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut next = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            next[j] = (row[j] + 1).min(next[j - 1] + 1).min(row[j - 1] + cost);
        }
        row = next;
    }
    row[b.len()]
}

/// One inline text editor (title or description): the textarea plus the
/// blur-to-save subscription. The two editors share begin/commit/abandon
/// helpers; only the initial value, max lines, and persist step differ.
struct FieldEditor {
    input: Entity<TextareaState>,
    _subscription: Subscription,
}

pub struct TaskDetails {
    selected: Option<TaskWithMeta>,
    store: Store,
    editing_title: bool,
    title: Option<FieldEditor>,
    editing_description: bool,
    description: Option<FieldEditor>,
    editing_tags: bool,
    tags_input: Option<Entity<InputState>>,
    _tags_subscription: Option<Subscription>,
    /// The tags currently shown as chips inside the tags editor.
    tag_draft: Vec<String>,
    /// True when the tags input should be replaced with a fresh empty one on
    /// the next render — defers the recreation so the subscriber callback does
    /// not need to touch `Window`.
    needs_tag_input_clear: bool,
    /// Display labels of all known tags, for the fuzzy finder and the
    /// misspelling check. Loaded when the editor opens.
    all_tags: Vec<String>,
    /// Highlight position in the current tag suggestion list.
    tag_suggest_cursor: usize,
    /// True once Up/Down moved the highlight, so Enter picks it instead of
    /// flushing the typed text.
    tag_suggest_active: bool,
    /// Pending misspelling choice: typed text plus the close existing tag.
    tag_confirm: Option<TagConfirm>,
    confirming: bool,
    pending: Option<PendingTarget>,
    /// Open field editors, innermost last. Esc and the discard dialog unwind
    /// one entry at a time.
    focus_stack: Vec<EditedField>,
    blockers: Vec<storage::Task>,
    _blockers_fetch: Option<gpui::Task<()>>,
    until_picker: Option<Entity<DateTimePicker>>,
    _until_picker_subscription: Option<Subscription>,
    /// When the card was last closed by an outside mousedown. The toggle
    /// button ignores a click within a short window so the capture-phase
    /// close and the bubble-phase toggle don't cancel out.
    until_outside_closed_at: Option<std::time::Instant>,
    deadline_picker: Option<Entity<DateTimePicker>>,
    _deadline_subscription: Option<Subscription>,
    /// Same as `until_outside_closed_at`, for the deadline card.
    deadline_outside_closed_at: Option<std::time::Instant>,
    time_edit: Option<TimeEditInputs>,
    focus_time_edit: bool,
    blocker_picker: Option<Entity<TaskPicker>>,
    _blocker_picker_subscription: Option<Subscription>,
    /// Same as `until_outside_closed_at`, for the blocker picker card.
    blocker_outside_closed_at: Option<std::time::Instant>,
    after_tasks: Vec<storage::Task>,
    _after_fetch: Option<gpui::Task<()>>,
    after_picker: Option<Entity<TaskPicker>>,
    _after_picker_subscription: Option<Subscription>,
    /// Same as `blocker_outside_closed_at`, for the after-task picker card.
    after_outside_closed_at: Option<std::time::Instant>,
    /// Inline message when a relationship write fails, e.g. adding a link
    /// that would close a dependency cycle.
    link_error: Option<String>,
    /// True while the "+ subtasks" button shows an inline title input.
    adding_subtask: bool,
    subtask_input: Option<Entity<InputState>>,
    _subtask_subscription: Option<Subscription>,
    subtasks: Vec<storage::Task>,
    _subtasks_fetch: Option<gpui::Task<()>>,
    /// The selected task's parent (when it is a subtask), for the parent
    /// link in the details view.
    parent: Option<storage::Task>,
    _parent_fetch: Option<gpui::Task<()>>,
    /// True while the "+ follow-up task" button shows an inline title input.
    adding_follow_up: bool,
    follow_up_input: Option<Entity<InputState>>,
    _follow_up_subscription: Option<Subscription>,
    /// Tasks that this task blocks ("Linked to").
    blocking: Vec<storage::Task>,
    _blocking_fetch: Option<gpui::Task<()>>,
    repeat_picker: Option<Entity<RepeatPicker>>,
    _repeat_subscription: Option<Subscription>,
    /// Same as the other `*_outside_closed_at` markers, for the repeat card.
    repeat_outside_closed_at: Option<std::time::Instant>,
    /// The selected task's repeat template, shown as a "Repeats" field.
    repeat_template: Option<storage::RepeatTaskTemplate>,
    _repeat_template_fetch: Option<gpui::Task<()>>,
    /// The selected task's coding run (root or nested root), for the step list
    /// at the bottom of the panel.
    coding: Option<RunView>,
    /// Sub-tasks the model created *under* a phase step, keyed by step task id.
    step_subtasks: std::collections::HashMap<u64, Vec<TaskWithMeta>>,
    /// The run's real subtasks (never steps), for the coverage line, the
    /// nested spec rows and the merge gate (decisions #5/#11/#19).
    coding_subtasks: Vec<TaskWithMeta>,
    /// The coding run of the selected subtask's parent, when the selected task
    /// is a real subtask of a feature task with a run. Drives the subtask
    /// Spec block and its rewind (decisions #6/#22).
    subtask_parent_run: Option<RunView>,
    /// The manual spec editor for a subtask ("Write the spec").
    subtask_spec_open: bool,
    subtask_spec_input: Option<Entity<InputState>>,
    _subtask_spec_subscription: Option<Subscription>,
    /// The rewind's confirm dialog is open (decision #28): a phase is open, so
    /// reopening the interview has to say what it interrupts.
    coding_rewind_confirm: bool,
    /// Whether the current phase's agent turn is running (decision #27). Fed by
    /// the layout from the agent pane; a rewind is blocked until it stops.
    coding_phase_running: bool,
    /// The run's worktrees and its opened pull requests. A worktree with a
    /// GitHub remote turns the merge step into the PR step (§6.5).
    run_worktrees: Vec<storage::RunWorktree>,
    run_pull_requests: Vec<storage::RunPullRequest>,
    /// Worktrees the PR step refused over: uncommitted work, with its changed
    /// paths, which the panel offers to commit and continue past (§6.7).
    coding_dirty: Vec<(String, Vec<String>)>,
    /// Branches the PR step could not bring up to date with their base, with
    /// the paths that clashed. The rebase was aborted, so the panel names what
    /// clashed and sends the user to the agent to settle it by hand.
    coding_rebase_conflicts: Vec<storage::RebaseConflict>,
    _coding_fetch: Option<gpui::Task<()>>,
    /// Inline reason a coding action could not run (missing directory, dirty
    /// tree, merge conflict, …).
    coding_error: Option<String>,
    /// Whether the selected task sits in a directory-backed project (a
    /// `project:` tag or a tag with a configured directory). Only those
    /// tasks get a coding workflow at all.
    coding_directory_backed: bool,
    /// The reject-notes box is open (spec gate or review gate).
    coding_notes_open: bool,
    coding_notes_step: Option<u64>,
    coding_notes_input: Option<Entity<InputState>>,
    _coding_notes_subscription: Option<Subscription>,
    /// The manual-spec box is open (the fallback when no interview agent is
    /// wired up).
    coding_spec_open: bool,
    coding_spec_input: Option<Entity<InputState>>,
    _coding_spec_subscription: Option<Subscription>,
    /// The spec artifact is expanded.
    coding_spec_expanded: bool,
    /// Which nested subtask spec row is expanded under the umbrella (decision
    /// #21).
    coding_subtask_spec_expanded: Option<u64>,
    /// The GitHub issue the selected task is synced from, when it is
    /// issue-backed. Read-only: the source, the metadata chips and the
    /// one-way comment list (spec §5.2).
    issue: Option<storage::TaskIssue>,
    _issue_fetch: Option<gpui::Task<()>>,
    /// The issue's imported comments are folded open under the GitHub row.
    github_comments_expanded: bool,
    /// Labels of the directory-backed tags (projects), so a tag chip can show
    /// the folder icon instead of a hashtag. Refreshed with each selection.
    project_tags: std::collections::HashSet<String>,
    _project_tags_fetch: Option<gpui::Task<()>>,
    /// The copy control that last reached the clipboard, and the timer that
    /// takes its "Copied" note down. Held so the work is not cancelled by
    /// being dropped.
    copied: Option<Copied>,
    _copied_timer: Option<gpui::Task<()>>,
    /// The task read behind a JSON copy, held while it is in flight.
    _copy_task: Option<gpui::Task<()>>,
    /// Cmd-Enter (platform modifier) saves the description. Shift-Enter and
    /// a plain Enter are left alone so the textarea keeps inserting a
    /// newline. A focused `Textarea` binds Enter itself, and a binding on
    /// the element outranks one an ancestor could carry, so the key is
    /// taken ahead of the keymap.
    _key_interceptor: Subscription,
}

struct TimeEditInputs {
    hour: Entity<InputState>,
    minute: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl Clone for TimeEditInputs {
    fn clone(&self) -> Self {
        // Clones are for rendering only; subscriptions stay owned by the
        // original in `time_edit`.
        Self {
            hour: self.hour.clone(),
            minute: self.minute.clone(),
            _subscriptions: Vec::new(),
        }
    }
}

impl TaskDetails {
    pub fn new(store: Store, cx: &mut Context<Self>) -> Self {
        let details = cx.weak_entity();
        let _key_interceptor = cx.intercept_keystrokes(move |event, window, cx| {
            let handled = details
                .update(cx, |details, cx| {
                    details.on_intercepted_key(&event.keystroke, window, cx)
                })
                .unwrap_or(false);
            if handled {
                cx.stop_propagation();
            }
        });
        Self {
            selected: None,
            store,
            editing_title: false,
            title: None,
            editing_description: false,
            description: None,
            editing_tags: false,
            tags_input: None,
            _tags_subscription: None,
            tag_draft: Vec::new(),
            needs_tag_input_clear: false,
            all_tags: Vec::new(),
            tag_suggest_cursor: 0,
            tag_suggest_active: false,
            tag_confirm: None,
            confirming: false,
            pending: None,
            focus_stack: Vec::new(),
            blockers: Vec::new(),
            _blockers_fetch: None,
            until_picker: None,
            _until_picker_subscription: None,
            until_outside_closed_at: None,
            deadline_picker: None,
            _deadline_subscription: None,
            deadline_outside_closed_at: None,
            time_edit: None,
            focus_time_edit: false,
            blocker_picker: None,
            _blocker_picker_subscription: None,
            blocker_outside_closed_at: None,
            after_tasks: Vec::new(),
            _after_fetch: None,
            after_picker: None,
            _after_picker_subscription: None,
            after_outside_closed_at: None,
            link_error: None,
            adding_subtask: false,
            subtask_input: None,
            _subtask_subscription: None,
            subtasks: Vec::new(),
            _subtasks_fetch: None,
            parent: None,
            _parent_fetch: None,
            adding_follow_up: false,
            follow_up_input: None,
            _follow_up_subscription: None,
            blocking: Vec::new(),
            _blocking_fetch: None,
            repeat_picker: None,
            _repeat_subscription: None,
            repeat_outside_closed_at: None,
            repeat_template: None,
            _repeat_template_fetch: None,
            coding: None,
            step_subtasks: std::collections::HashMap::new(),
            coding_subtasks: Vec::new(),
            subtask_parent_run: None,
            subtask_spec_open: false,
            subtask_spec_input: None,
            _subtask_spec_subscription: None,
            coding_rewind_confirm: false,
            coding_phase_running: false,
            run_worktrees: Vec::new(),
            run_pull_requests: Vec::new(),
            coding_dirty: Vec::new(),
            coding_rebase_conflicts: Vec::new(),
            _coding_fetch: None,
            coding_error: None,
            coding_directory_backed: false,
            coding_notes_open: false,
            coding_notes_step: None,
            coding_notes_input: None,
            _coding_notes_subscription: None,
            coding_spec_open: false,
            coding_spec_input: None,
            _coding_spec_subscription: None,
            coding_spec_expanded: false,
            coding_subtask_spec_expanded: None,
            issue: None,
            _issue_fetch: None,
            github_comments_expanded: false,
            project_tags: std::collections::HashSet::new(),
            _project_tags_fetch: None,
            copied: None,
            _copied_timer: None,
            _copy_task: None,
            _key_interceptor,
        }
    }

    pub fn set_selected(&mut self, task: TaskWithMeta, cx: &mut Context<Self>) {
        self.apply_selected(task, cx);
    }

    fn apply_selected(&mut self, task: TaskWithMeta, cx: &mut Context<Self>) {
        let parent_id = task.parent_id;
        let task_id = task.id;
        // Only a top-level, open task can own a run, so only such a task has a
        // workflow to resolve: the project it would run in, and the phases it
        // will have. Opening the run stays the user's click.
        let resolve_workflow = task.node_id.is_none() && task.parent_id.is_none() && !task.done;
        let fetch = self.store.list_blockers(task.id, cx);
        let after_fetch = self.store.list_after(task.id, cx);
        let subtasks_fetch = self.store.list_subtasks(task.id, cx);
        let blocking_fetch = self.store.list_blocking_tasks(task.id, cx);
        self.selected = Some(task);
        self.blockers = Vec::new();
        self.after_tasks = Vec::new();
        self.subtasks = Vec::new();
        self.blocking = Vec::new();
        self.parent = None;
        self.repeat_template = None;
        self.link_error = None;
        self.coding = None;
        self.step_subtasks = std::collections::HashMap::new();
        self.coding_subtasks = Vec::new();
        self.subtask_parent_run = None;
        self.subtask_spec_open = false;
        self.subtask_spec_input = None;
        self._subtask_spec_subscription = None;
        self.coding_rewind_confirm = false;
        self.run_worktrees = Vec::new();
        self.run_pull_requests = Vec::new();
        self.coding_dirty = Vec::new();
        self.coding_rebase_conflicts = Vec::new();
        self.coding_error = None;
        self.coding_directory_backed = false;
        self.coding_spec_expanded = false;
        self.coding_subtask_spec_expanded = None;
        self.github_comments_expanded = false;
        self.issue = None;
        let issue_fetch = self.store.github_issue_for_task(task_id, cx);
        self._issue_fetch = Some(cx.spawn(async move |this, cx| match issue_fetch.await {
            Ok(issue) => {
                this.update(cx, |this, cx| {
                    this.issue = issue;
                    this._issue_fetch = None;
                    cx.notify();
                })
                .ok();
            }
            Err(e) => tracing::error!("Failed to fetch the GitHub issue: {e}"),
        }));
        let project_tags_fetch = self.store.directory_backed_tag_labels(cx);
        self._project_tags_fetch =
            Some(
                cx.spawn(async move |this, cx| match project_tags_fetch.await {
                    Ok(project_tags) => {
                        this.update(cx, |this, cx| {
                            this.project_tags = project_tags;
                            this._project_tags_fetch = None;
                            cx.notify();
                        })
                        .ok();
                    }
                    Err(e) => tracing::error!("Failed to fetch project tags: {e}"),
                }),
            );
        self.close_coding_notes();
        self.close_coding_spec();
        self.close_blocker_picker();
        self.close_after_picker();
        self.close_repeat_picker();
        self.close_deadline_picker();
        self.close_time_edit();
        self.abandon_subtask();
        self.abandon_follow_up();
        self.abandon_tags();
        self._blockers_fetch = Some(cx.spawn(async move |this, cx| match fetch.await {
            Ok(blockers) => {
                this.update(cx, |this, cx| {
                    this.blockers = blockers;
                    this._blockers_fetch = None;
                    cx.notify();
                })
                .ok();
            }
            Err(e) => {
                tracing::error!("Failed to fetch blockers: {e}");
            }
        }));
        self._after_fetch = Some(cx.spawn(async move |this, cx| match after_fetch.await {
            Ok(after_tasks) => {
                this.update(cx, |this, cx| {
                    this.after_tasks = after_tasks;
                    this._after_fetch = None;
                    cx.notify();
                })
                .ok();
            }
            Err(e) => {
                tracing::error!("Failed to fetch after tasks: {e}");
            }
        }));
        self._subtasks_fetch = Some(cx.spawn(async move |this, cx| match subtasks_fetch.await {
            Ok(subtasks) => {
                this.update(cx, |this, cx| {
                    this.subtasks = subtasks;
                    this._subtasks_fetch = None;
                    cx.notify();
                })
                .ok();
            }
            Err(e) => {
                tracing::error!("Failed to fetch subtasks: {e}");
            }
        }));
        if let Some(parent_id) = parent_id {
            let parent_fetch = self.store.get_task(parent_id, cx);
            self._parent_fetch = Some(cx.spawn(async move |this, cx| match parent_fetch.await {
                Ok(parent) => {
                    this.update(cx, |this, cx| {
                        this.parent = Some(parent);
                        this._parent_fetch = None;
                        cx.notify();
                    })
                    .ok();
                }
                Err(e) => {
                    tracing::error!("Failed to fetch parent task: {e}");
                }
            }));
        }
        self._blocking_fetch = Some(cx.spawn(async move |this, cx| match blocking_fetch.await {
            Ok(blocking) => {
                this.update(cx, |this, cx| {
                    this.blocking = blocking;
                    this._blocking_fetch = None;
                    cx.notify();
                })
                .ok();
            }
            Err(e) => {
                tracing::error!("Failed to fetch linked tasks: {e}");
            }
        }));
        let repeat_fetch = self.store.get_repeat(task_id, cx);
        self._repeat_template_fetch =
            Some(cx.spawn(async move |this, cx| match repeat_fetch.await {
                Ok(template) => {
                    this.update(cx, |this, cx| {
                        this.repeat_template = template;
                        this._repeat_template_fetch = None;
                        cx.notify();
                    })
                    .ok();
                }
                Err(e) => {
                    tracing::error!("Failed to fetch repeat template: {e}");
                }
            }));
        self.load_coding(task_id, resolve_workflow, cx);
        cx.notify();
    }

    /// Re-fetch the selected task's coding run (after a phase action, or when
    /// the workflow panel reports a change).
    pub fn refresh_coding(&mut self, cx: &mut Context<Self>) {
        let Some(task_id) = self.selected.as_ref().map(|task| task.id) else {
            return;
        };
        self.load_coding(task_id, false, cx);
    }

    /// Fetch the coding run for `task_id` together with the sub-tasks hanging
    /// off each of its phase steps, so the step rows can nest them. When
    /// `resolve_workflow` is set and the task has no run at all, resolve
    /// whether it sits in a directory-backed project, so the pane knows whether
    /// to show the workflow at all. Nothing is started here.
    fn load_coding(&mut self, task_id: u64, resolve_workflow: bool, cx: &mut Context<Self>) {
        let store = self.store.clone();
        // The selected task's parent, so a real subtask can show its own Spec
        // block against the parent's run.
        let parent_id = self
            .selected
            .as_ref()
            .filter(|task| task.id == task_id)
            .and_then(|task| task.parent_id);
        self._coding_fetch = Some(cx.spawn(async move |this, cx| {
            let view = match store.coding_run_for_task(task_id, cx).await {
                Ok(view) => view,
                Err(error) => {
                    tracing::error!("Failed to fetch coding run: {error}");
                    this.update(cx, |this, cx| {
                        if this.selected.as_ref().map(|task| task.id) != Some(task_id) {
                            return;
                        }
                        this.coding_error = Some(error.to_string());
                        this._coding_fetch = None;
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };
            if view.is_none() && resolve_workflow {
                // The workflow needs a project to run in: a travel checklist or
                // any other non-project tag's task has no repo, so it never
                // gets phases at all. Whether the run exists is separate — it
                // is opened by the user's click on the first phase's action.
                let directory_backed = store.coding_directory(task_id, cx).await.unwrap_or(false);
                this.update(cx, |this, cx| {
                    if this.selected.as_ref().map(|task| task.id) == Some(task_id) {
                        this.coding_directory_backed = directory_backed;
                        if !directory_backed {
                            this._coding_fetch = None;
                        }
                        cx.notify();
                    }
                })
                .ok();
                if !directory_backed {
                    return;
                }
            }
            let step_ids: Vec<u64> = view
                .as_ref()
                .map(|view| view.steps.iter().map(|step| step.task.id).collect())
                .unwrap_or_default();
            let (step_subtasks, run_worktrees, run_pull_requests) =
                load_run_extras(&store, view.as_ref().map(|view| view.run.id), step_ids, cx).await;
            let subtasks = match store.run_subtasks(task_id, cx).await {
                Ok(subtasks) => subtasks,
                Err(error) => {
                    tracing::error!("Failed to fetch run subtasks: {error}");
                    Vec::new()
                }
            };
            // The spec is namespaced data, not a `tasks` column, so a row that
            // came from a list query does not carry it. Read it here and fold
            // only the spec into the selection, leaving any in-progress edit
            // of the other fields alone.
            let spec = match store.get_task_meta(task_id, cx).await {
                Ok(fresh) => fresh.spec,
                Err(error) => {
                    tracing::error!("Failed to fetch the task spec: {error}");
                    None
                }
            };
            let subtask_parent_run = match parent_id {
                Some(parent_id) => match store.coding_run_for_task(parent_id, cx).await {
                    Ok(view) => view,
                    Err(error) => {
                        tracing::error!("Failed to fetch the parent run: {error}");
                        None
                    }
                },
                None => None,
            };
            let has_run = view.is_some();
            this.update(cx, |this, cx| {
                if this.selected.as_ref().map(|task| task.id) != Some(task_id) {
                    return;
                }
                this.coding = view;
                this.coding_subtasks = subtasks;
                if let Some(selected) = this.selected.as_mut()
                    && selected.id == task_id
                {
                    selected.spec = spec;
                }
                this.subtask_parent_run = subtask_parent_run;
                this.step_subtasks = step_subtasks;
                this.run_worktrees = run_worktrees;
                this.run_pull_requests = run_pull_requests;
                this._coding_fetch = None;
                if has_run {
                    this.coding_directory_backed = true;
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Reload the selected task's subtasks from the DB, e.g. right after a
    /// new subtask was created.
    fn refresh_subtasks(&mut self, cx: &mut Context<Self>) {
        let Some(task_id) = self.selected.as_ref().map(|task| task.id) else {
            return;
        };
        let fetch = self.store.list_subtasks(task_id, cx);
        self._subtasks_fetch = Some(cx.spawn(async move |this, cx| match fetch.await {
            Ok(subtasks) => {
                this.update(cx, |this, cx| {
                    this.subtasks = subtasks;
                    this._subtasks_fetch = None;
                    cx.notify();
                })
                .ok();
            }
            Err(e) => {
                tracing::error!("Failed to fetch subtasks: {e}");
            }
        }));
    }

    pub fn set_blockers(&mut self, blockers: Vec<storage::Task>, cx: &mut Context<Self>) {
        self.blockers = blockers;
        cx.notify();
    }

    pub fn set_after_tasks(&mut self, after_tasks: Vec<storage::Task>, cx: &mut Context<Self>) {
        self.after_tasks = after_tasks;
        cx.notify();
    }

    /// Fresh blocked state from the loaded blockers plus `blocked_until`,
    /// so reopening a blocker re-blocks immediately without a refetch.
    fn computed_blocked(&self) -> bool {
        let Some(task) = &self.selected else {
            return false;
        };
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if task.blocked_until.is_some_and(|until| until > now_secs) {
            return true;
        }
        self.blockers.iter().any(|blocker| !blocker.done)
    }

    pub fn selected_task(&self) -> Option<TaskWithMeta> {
        self.selected.clone()
    }

    /// Request selecting a task. When edits would be lost (a field open on a
    /// different task, with something changed), the request is stashed and a
    /// confirm dialog is shown instead; returns true when deferred. An
    /// untouched editor is unwound silently: there is nothing to lose.
    pub fn request_select(&mut self, task: TaskWithMeta, cx: &mut Context<Self>) -> bool {
        let same_task = self.selected.as_ref().is_some_and(|t| t.id == task.id);
        if self.is_editing() && !same_task {
            if self.any_dirty(cx) {
                self.pending = Some(PendingTarget::Select(task));
                self.confirming = true;
                cx.notify();
                return true;
            }
            self.cancel_editing(cx);
        }
        self.set_selected(task, cx);
        false
    }

    /// Request deselecting. Defers with a confirm dialog when edits would be
    /// lost; an untouched editor is unwound silently. Returns true when
    /// deferred.
    pub fn request_clear(&mut self, cx: &mut Context<Self>) -> bool {
        if self.is_editing() && self.any_dirty(cx) {
            self.pending = Some(PendingTarget::Deselect);
            self.confirming = true;
            cx.notify();
            return true;
        }
        self.clear(cx);
        false
    }

    /// Request opening another field editor. When the current edits are
    /// clean the switch happens immediately; when dirty, the save/discard
    /// dialog names the field at risk first.
    pub fn request_begin_field(
        &mut self,
        field: EditedField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected.is_none() {
            return;
        }
        let already_open = match field {
            EditedField::Title => self.editing_title,
            EditedField::Description => self.editing_description,
            EditedField::Tags => self.editing_tags,
        };
        if already_open {
            self.focus_field_input(field, window, cx);
            return;
        }
        if self.is_editing() {
            if self.any_dirty(cx) {
                self.pending = Some(PendingTarget::BeginField(field));
                self.confirming = true;
                cx.notify();
                return;
            }
            self.cancel_editing(cx);
        }
        self.open_field(field, window, cx);
    }

    /// Single click on a field value: only switches when another field is
    /// open, so plain clicks stay inert and double-click keeps opening.
    fn maybe_switch_to(&mut self, field: EditedField, window: &mut Window, cx: &mut Context<Self>) {
        let already_open = match field {
            EditedField::Title => self.editing_title,
            EditedField::Description => self.editing_description,
            EditedField::Tags => self.editing_tags,
        };
        if !already_open && self.is_editing() {
            self.request_begin_field(field, window, cx);
        }
    }

    fn open_field(&mut self, field: EditedField, window: &mut Window, cx: &mut Context<Self>) {
        match field {
            EditedField::Title => self.begin_title_edit(window, cx),
            EditedField::Description => self.begin_description_edit(window, cx),
            EditedField::Tags => self.begin_tags_edit(window, cx),
        }
    }

    /// Each field's editor state is its own type (the description is a
    /// textarea), so focus goes through the handles instead.
    fn focus_field_input(&self, field: EditedField, window: &mut Window, cx: &mut Context<Self>) {
        let handle = match field {
            EditedField::Title => self
                .title
                .as_ref()
                .map(|editor| editor.input.read(cx).focus_handle(cx)),
            EditedField::Description => self
                .description
                .as_ref()
                .map(|editor| editor.input.read(cx).focus_handle(cx)),
            EditedField::Tags => self
                .tags_input
                .as_ref()
                .map(|input| input.read(cx).focus_handle(cx)),
        };
        if let Some(handle) = handle {
            window.on_next_frame(move |window, cx| handle.focus(window, cx));
        }
    }

    /// Esc handling for the details pane. Dismisses the dialog first, then
    /// unwinds one field edit (prompting when dirty), else returns false so
    /// the caller can deselect.
    pub fn escape_details(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.tag_confirm.is_some() {
            self.tag_confirm = None;
            cx.notify();
            return true;
        }
        if self.confirming {
            self.cancel_pending(window, cx);
            return true;
        }
        if !self.is_editing() {
            return false;
        }
        if self.any_dirty(cx) {
            self.pending = Some(PendingTarget::Stay);
            self.confirming = true;
            cx.notify();
            return true;
        }
        self.cancel_top_edit(cx)
    }

    pub fn confirm_pending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Discard one field at a time, innermost first: the dialog names the
        // field being abandoned and reappears while edits remain.
        self.abandon_top_edit();
        if self.is_editing() {
            cx.notify();
            return;
        }
        self.proceed_with_pending(window, cx);
    }

    /// Save the innermost dirty field, then continue like a discard: while
    /// edits remain the dialog reappears, otherwise the pending target runs.
    pub fn save_pending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.top_edit() {
            Some(EditedField::Title) => self.commit_title_edit(cx),
            Some(EditedField::Description) => self.commit_description_edit(cx),
            Some(EditedField::Tags) => {
                // Typed-but-unconfirmed text belongs to the draft being saved.
                if let Some(input) = self.tags_input.clone() {
                    let text = input.read(cx).text().to_string();
                    self.add_pending_tag(&text);
                }
                self.commit_tags_edit(cx);
            }
            None => {}
        }
        if self.is_editing() {
            cx.notify();
            return;
        }
        self.proceed_with_pending(window, cx);
    }

    fn proceed_with_pending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = self.pending.take() else {
            self.confirming = false;
            cx.notify();
            return;
        };
        self.confirming = false;
        self.abandon_edits();
        self.abandon_subtask();
        self.abandon_follow_up();
        self.abandon_tags();
        self.close_blocker_picker();
        self.close_after_picker();
        self.close_repeat_picker();
        self.close_deadline_picker();
        match pending {
            PendingTarget::Select(task) => self.apply_selected(task, cx),
            PendingTarget::Deselect => self.clear(cx),
            PendingTarget::BeginField(field) => self.open_field(field, window, cx),
            PendingTarget::Stay => {}
        }
        let selected = self.selected.clone();
        cx.emit(TaskDetailsEvent::PendingConfirmed { selected });
        cx.notify();
    }

    pub fn cancel_pending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.confirming {
            return;
        }
        self.pending = None;
        self.confirming = false;
        cx.emit(TaskDetailsEvent::PendingCancelled);
        if let Some(field) = self.top_edit() {
            self.focus_field_input(field, window, cx);
        }
        cx.notify();
    }

    pub fn has_selection(&self) -> bool {
        self.selected.is_some()
    }

    pub fn confirming(&self) -> bool {
        self.confirming
    }

    pub fn update_title(&mut self, task_id: u64, title: String, cx: &mut Context<Self>) {
        if self
            .selected
            .as_ref()
            .is_some_and(|task| task.id == task_id)
        {
            if let Some(selected) = &mut self.selected {
                selected.task.title = title;
            }
            cx.notify();
        }
    }

    /// Reload the selected task after an outside change (e.g. a GitHub sync
    /// pulled a remote description), so the pane shows what GitHub has.
    /// Skipped while a field editor is open, so in-progress edits are never
    /// clobbered; the emitted event keeps the task list's row in sync too.
    /// Skipped as well when the reload found the same task, which is the usual
    /// case on a sync tick: re-taking it would redraw the pane for nothing.
    pub fn refresh_selected(&mut self, cx: &mut Context<Self>) {
        let Some(task_id) = self.selected.as_ref().map(|task| task.id) else {
            return;
        };
        if self.is_editing() {
            return;
        }
        let reload = self.store.reload_task(task_id, cx);
        cx.spawn(async move |this, cx| match reload.await {
            Ok(fresh) => {
                this.update(cx, |this, cx| {
                    let Some(current) = this.selected.as_ref().filter(|task| task.id == task_id)
                    else {
                        return;
                    };
                    // Nothing moved. A sync tick reloads the selected task
                    // whether or not it touched it, and taking the reload
                    // anyway would re-render the pane and hand the task list a
                    // change it would re-measure for.
                    if current.same_data(&fresh) {
                        return;
                    }
                    this.selected = Some(fresh.clone());
                    cx.emit(TaskDetailsEvent::TaskRefreshed(fresh));
                    cx.notify();
                })
                .ok();
            }
            Err(e) => tracing::error!("Failed to reload task after sync: {e}"),
        })
        .detach();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.selected = None;
        self.issue = None;
        self.blockers = Vec::new();
        self.after_tasks = Vec::new();
        self.subtasks = Vec::new();
        self.blocking = Vec::new();
        self.parent = None;
        self.repeat_template = None;
        self.link_error = None;
        self.close_until_panel();
        self.close_blocker_picker();
        self.close_after_picker();
        self.close_repeat_picker();
        self.close_deadline_picker();
        self.abandon_subtask();
        self.abandon_follow_up();
        self.cancel_editing(cx);
        cx.notify();
    }

    pub fn is_editing(&self) -> bool {
        self.editing_title || self.editing_description || self.editing_tags
    }

    fn push_edit(&mut self, field: EditedField) {
        if !self.focus_stack.contains(&field) {
            self.focus_stack.push(field);
        }
    }

    fn pop_edit(&mut self, field: EditedField) {
        if let Some(position) = self.focus_stack.iter().rposition(|entry| *entry == field) {
            self.focus_stack.remove(position);
        }
    }

    fn top_edit(&self) -> Option<EditedField> {
        self.focus_stack.last().copied()
    }

    /// Abandon the innermost open field edit without notifying; callers that
    /// resolve several edits notify themselves.
    fn abandon_top_edit(&mut self) {
        let Some(field) = self.top_edit() else {
            return;
        };
        match field {
            EditedField::Title | EditedField::Description => self.abandon_text_edit(field),
            EditedField::Tags => self.abandon_tags(),
        }
    }

    /// Abandon the innermost open field edit, if any. Returns true when an
    /// edit was unwound, so Esc can fall through to deselect otherwise.
    pub fn cancel_top_edit(&mut self, cx: &mut Context<Self>) -> bool {
        if self.top_edit().is_none() {
            return false;
        }
        self.abandon_top_edit();
        cx.notify();
        true
    }

    fn title_dirty(&self, cx: &App) -> bool {
        self.text_dirty(EditedField::Title, cx)
    }

    fn description_dirty(&self, cx: &App) -> bool {
        self.text_dirty(EditedField::Description, cx)
    }

    fn tags_dirty(&self, cx: &App) -> bool {
        if !self.editing_tags {
            return false;
        }
        let Some(task) = &self.selected else {
            return false;
        };
        if let Some(input) = &self.tags_input
            && !input.read(cx).text().to_string().trim().is_empty()
        {
            return true;
        }
        let mut draft = self.tag_draft.clone();
        let mut saved = task.direct_tags.clone();
        draft.sort();
        saved.sort();
        draft != saved
    }

    fn any_dirty(&self, cx: &App) -> bool {
        self.title_dirty(cx) || self.description_dirty(cx) || self.tags_dirty(cx)
    }

    fn abandon_edits(&mut self) {
        self.abandon_text_edit(EditedField::Title);
        self.abandon_text_edit(EditedField::Description);
        self.close_time_edit();
    }

    fn close_time_edit(&mut self) {
        self.time_edit = None;
        self.focus_time_edit = false;
    }

    /// Today's or tomorrow's date label plus current time for the Until row.
    /// Returns None for other dates, which render as static text.
    fn until_today_tomorrow(&self) -> Option<(String, u8, u8)> {
        let until = self.selected.as_ref()?.blocked_until?;
        let zoned = jiff::Timestamp::from_second(until as i64)
            .ok()?
            .to_zoned(jiff::tz::TimeZone::system());
        let today = crate::components::date_time_picker::today_date();
        let day_label = if zoned.date() == today {
            "today".to_string()
        } else if Some(zoned.date()) == today.tomorrow().ok() {
            "tomorrow".to_string()
        } else {
            return None;
        };
        Some((day_label, zoned.hour() as u8, zoned.minute() as u8))
    }

    /// Ensure the HH:MM inputs exist (creating + autofocus on first need),
    /// then commit their content, rebuilding them from the stored time when
    /// invalid or in the past.
    fn commit_time_inputs(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.time_edit.clone() else {
            return;
        };
        let Some(until) = self.selected.as_ref().and_then(|task| task.blocked_until) else {
            return;
        };
        let parse_cell = |entity: &Entity<InputState>, cx: &App| {
            entity
                .read(cx)
                .text()
                .to_string()
                .trim()
                .to_string()
                .parse::<u8>()
                .ok()
        };
        let (hour, minute) = (parse_cell(&edit.hour, cx), parse_cell(&edit.minute, cx));
        let timestamp = jiff::Timestamp::from_second(until as i64)
            .ok()
            .map(|stamp| stamp.to_zoned(jiff::tz::TimeZone::system()))
            .and_then(|zoned| {
                if hour.is_some_and(|h| h < 24) && minute.is_some_and(|m| m < 60) {
                    zoned
                        .date()
                        .at(hour.unwrap_or(0) as i8, minute.unwrap_or(0) as i8, 0, 0)
                        .to_zoned(jiff::tz::TimeZone::system())
                        .ok()
                        .map(|zoned| zoned.timestamp().as_second())
                } else {
                    None
                }
            });
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0) as i64;
        match timestamp {
            Some(timestamp) if timestamp > now => {
                self.apply_blocked_until(timestamp as u64, false, cx);
            }
            _ => {
                self.time_edit = None;
                self.focus_time_edit = false;
                cx.notify();
            }
        }
    }

    pub fn cancel_editing(&mut self, cx: &mut Context<Self>) {
        if self.editing_title || self.editing_description || self.editing_tags {
            self.abandon_text_edit(EditedField::Title);
            self.abandon_text_edit(EditedField::Description);
            self.abandon_tags();
            self.focus_stack.clear();
            cx.notify();
        }
    }

    /// An app owns the selected task and has not made it editable: its
    /// content fields are locked here too (completion stays available).
    fn selected_read_only(&self) -> bool {
        self.selected
            .as_ref()
            .is_some_and(|task| task.is_managed_read_only())
    }

    /// Shared begin for the title/description editors: multi-line, so Enter
    /// and Shift-Enter insert a newline while Cmd-Enter saves (see
    /// `on_intercepted_key`). Losing focus saves too.
    fn begin_text_edit(
        &mut self,
        field: EditedField,
        initial: &str,
        max_lines: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editing = match field {
            EditedField::Title => &mut self.editing_title,
            EditedField::Description => &mut self.editing_description,
            EditedField::Tags => return,
        };
        if *editing {
            return;
        }
        let input = cx.new(|cx| {
            let mut state = TextareaState::new(window, cx).auto_grow(1, max_lines);
            state.set_value(initial, window, cx);
            state
        });
        // A blur is only the user leaving the field while the window still
        // has their attention. Switching to another app blurs the focused
        // input too, and that must not save-and-close the editor.
        let subscription = cx.subscribe_in(&input, window, move |this, _, event, window, cx| {
            if matches!(event, InputEvent::Blur) && window.is_window_active() {
                match field {
                    EditedField::Title => this.commit_title_edit(cx),
                    EditedField::Description => this.commit_description_edit(cx),
                    EditedField::Tags => {}
                }
            }
        });
        let editor = FieldEditor {
            input: input.clone(),
            _subscription: subscription,
        };
        match field {
            EditedField::Title => self.title = Some(editor),
            EditedField::Description => self.description = Some(editor),
            EditedField::Tags => {}
        }
        *editing = true;
        self.push_edit(field);
        cx.notify();
        window.on_next_frame(move |window, cx| {
            input.update(cx, |state, cx| state.focus(window, cx));
        });
    }

    /// Shared abandon for the title/description editors without notifying.
    fn abandon_text_edit(&mut self, field: EditedField) {
        match field {
            EditedField::Title => {
                self.editing_title = false;
                self.title = None;
            }
            EditedField::Description => {
                self.editing_description = false;
                self.description = None;
            }
            EditedField::Tags => return,
        }
        self.pop_edit(field);
    }

    /// Shared dirty check: trimmed editor text against the saved value.
    fn text_input(&self, field: EditedField) -> Option<Entity<TextareaState>> {
        match field {
            EditedField::Title => self.title.as_ref().map(|editor| editor.input.clone()),
            EditedField::Description => {
                self.description.as_ref().map(|editor| editor.input.clone())
            }
            EditedField::Tags => None,
        }
    }

    /// Shared dirty check: trimmed editor text against the saved value.
    fn text_dirty(&self, field: EditedField, cx: &App) -> bool {
        let Some(task) = &self.selected else {
            return false;
        };
        let (editing, editor, saved) = match field {
            EditedField::Title => (self.editing_title, self.title.as_ref(), task.title.clone()),
            EditedField::Description => (
                self.editing_description,
                self.description.as_ref(),
                task.description.clone().unwrap_or_default(),
            ),
            EditedField::Tags => return false,
        };
        if !editing {
            return false;
        }
        let Some(editor) = editor else {
            return false;
        };
        editor.input.read(cx).text().to_string().trim() != saved
    }

    fn begin_title_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_read_only() {
            return;
        }
        let Some(task) = self.selected.clone() else {
            return;
        };
        self.begin_text_edit(EditedField::Title, &task.title, TITLE_MAX_LINES, window, cx);
    }

    fn commit_title_edit(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.text_input(EditedField::Title) else {
            return;
        };
        let Some(task) = &self.selected else {
            return;
        };
        let title = input.read(cx).text().to_string();
        let title = title.trim().to_string();
        if title.is_empty() {
            self.abandon_text_edit(EditedField::Title);
            cx.notify();
            return;
        }
        let task_id = task.id;
        if let Some(selected) = &mut self.selected {
            selected.task.title = title.clone();
        }
        self.abandon_text_edit(EditedField::Title);
        self.store.rename_task(task_id, title.clone(), cx).detach();
        cx.emit(TaskDetailsEvent::TitleCommitted { task_id, title });
        cx.notify();
    }

    /// Handle a key taken ahead of the keymap: Cmd-Enter (platform
    /// modifier) saves the title or the description. A plain Enter or
    /// Shift-Enter is untouched, so it keeps inserting a newline. Returns
    /// whether the key was taken.
    fn on_intercepted_key(
        &mut self,
        keystroke: &gpui::Keystroke,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if keystroke.key != "enter" {
            return false;
        }
        let modifiers = keystroke.modifiers;
        let platform_only = modifiers.platform
            && !(modifiers.shift || modifiers.control || modifiers.alt || modifiers.function);
        if !platform_only {
            return false;
        }
        // The interceptor is window-wide, so the details pane only answers
        // while the title or the description is the editor that holds the
        // focus.
        if let Some(input) = self.text_input(EditedField::Title)
            && input.read(cx).focus_handle(cx).is_focused(window)
        {
            self.commit_title_edit(cx);
            return true;
        }
        let Some(input) = self.text_input(EditedField::Description) else {
            return false;
        };
        if !input.read(cx).focus_handle(cx).is_focused(window) {
            return false;
        }
        self.commit_description_edit(cx);
        true
    }

    fn begin_description_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_read_only() {
            return;
        }
        let Some(task) = self.selected.clone() else {
            return;
        };
        let initial = task.description.clone().unwrap_or_default();
        self.begin_text_edit(
            EditedField::Description,
            &initial,
            DESCRIPTION_MAX_LINES,
            window,
            cx,
        );
    }

    fn commit_description_edit(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.text_input(EditedField::Description) else {
            return;
        };
        let Some(task) = &self.selected else {
            return;
        };
        let description = input.read(cx).text().to_string();
        let description = description.trim().to_string();
        let task_id = task.id;
        let store = self.store.clone();
        if let Some(selected) = &mut self.selected {
            selected.task.description = if description.is_empty() {
                None
            } else {
                Some(description.clone())
            };
        }
        self.abandon_text_edit(EditedField::Description);
        let value = if description.is_empty() {
            None
        } else {
            Some(description)
        };
        cx.spawn(async move |this, cx| {
            if let Err(e) = store.set_task_description(task_id, value, cx).await {
                tracing::error!(?e, "Failed set_task_description");
            }
            this.update(cx, |_, cx| {
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Drop the inline tag input without notifying (callers that clear state
    /// on selection change notify themselves).
    fn abandon_tags(&mut self) {
        self.editing_tags = false;
        self.tags_input = None;
        self._tags_subscription = None;
        self.tag_draft = Vec::new();
        self.needs_tag_input_clear = false;
        self.all_tags = Vec::new();
        self.tag_suggest_cursor = 0;
        self.tag_suggest_active = false;
        self.tag_confirm = None;
        self.pop_edit(EditedField::Tags);
    }

    /// Open the tags editor: the current tags as chips inline in the field,
    /// with a blank text slot after the last one. Enter turns the pending
    /// text into a chip; Enter with no pending text saves the lot.
    fn begin_tags_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_read_only() {
            return;
        }
        if self.editing_tags {
            return;
        }
        let Some(task) = &self.selected else {
            return;
        };
        self.tag_draft = task.direct_tags.clone();
        self.reset_tag_input(window, cx);
        self.editing_tags = true;
        self.push_edit(EditedField::Tags);
        let store = self.store.clone();
        cx.spawn(async move |this, cx| {
            let tags = store.list_tags(cx).await.unwrap_or_default();
            this.update(cx, |this, cx| {
                if !this.editing_tags {
                    return;
                }
                this.all_tags = tags.into_iter().map(|tag| tag.label()).collect();
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Swap in a fresh, empty tag input. Used both to open the editor and,
    /// after Enter turns the pending text into a chip, to restart typing.
    fn reset_tag_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.needs_tag_input_clear = false;
        self.tag_suggest_cursor = 0;
        self.tag_suggest_active = false;
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_placeholder("Add tags…", window, cx);
            state
        });
        // As with the title and description editors, a blur caused by leaving
        // the window is not the user leaving the tags field.
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.on_tag_input_enter(cx),
                InputEvent::Change => this.on_tag_input_change(cx),
                InputEvent::Blur if window.is_window_active() => this.commit_tags_edit(cx),
                _ => {}
            });
        self.tags_input = Some(input.clone());
        self._tags_subscription = Some(subscription);
        window.on_next_frame(move |window, cx| {
            input.update(cx, |state, cx| state.focus(window, cx));
        });
    }

    /// Enter in the tag input: with an open misspelling choice it picks the
    /// existing tag; with a keyboard-highlighted suggestion it adds it;
    /// otherwise the typed text goes through the resolve flow (exact match,
    /// misspelling check, or new chip). Empty text saves all current chips.
    fn on_tag_input_enter(&mut self, cx: &mut Context<Self>) {
        if self.tag_confirm.is_some() {
            self.resolve_use_existing(cx);
            return;
        }
        self.flush_pending_text(cx);
    }

    /// Tab in the tag input: with an open misspelling choice it creates the
    /// typed text as a new tag; otherwise it behaves like Enter.
    fn on_tag_text_action(&mut self, cx: &mut Context<Self>) {
        if self.tag_confirm.is_some() {
            self.resolve_create_new(cx);
            return;
        }
        self.flush_pending_text(cx);
    }

    fn flush_pending_text(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.tags_input.clone() else {
            return;
        };
        let text = input.read(cx).text().to_string();
        if text.trim().is_empty() {
            self.commit_tags_edit(cx);
            return;
        }
        if self.tag_suggest_active
            && let Some(label) = self.highlighted_suggestion(&text)
        {
            self.push_draft_label(&label);
            self.tag_suggest_active = false;
            self.needs_tag_input_clear = true;
            cx.notify();
            return;
        }
        self.resolve_tag_text(&text, cx);
    }

    /// Resolve typed text into a chip: exact matches of existing tags apply
    /// silently, close-but-inexact text opens the misspelling choice,
    /// anything else becomes a new tag.
    fn resolve_tag_text(&mut self, raw: &str, cx: &mut Context<Self>) {
        let typed = raw.trim().trim_start_matches('#').to_lowercase();
        if typed.is_empty() {
            self.needs_tag_input_clear = true;
            cx.notify();
            return;
        }
        if let Some(label) = self
            .all_tags
            .iter()
            .find(|label| label.to_lowercase() == typed)
            .cloned()
        {
            self.push_draft_label(&label);
            self.needs_tag_input_clear = true;
            cx.notify();
            return;
        }
        if let Some(suggestion) = self.closest_tag(&typed) {
            self.tag_confirm = Some(TagConfirm { typed, suggestion });
            cx.notify();
            return;
        }
        self.add_pending_tag(&typed);
        self.needs_tag_input_clear = true;
        cx.notify();
    }

    /// Closest existing tag by edit distance, if close enough to be a
    /// misspelling rather than a genuinely new tag.
    fn closest_tag(&self, typed: &str) -> Option<String> {
        if typed.len() < 3 {
            return None;
        }
        let mut best: Option<(usize, String)> = None;
        for label in &self.all_tags {
            let candidate = label.to_lowercase();
            if candidate == typed
                || self
                    .tag_draft
                    .iter()
                    .any(|draft| draft.to_lowercase() == candidate)
            {
                continue;
            }
            let distance = edit_distance(typed, &candidate);
            if distance == 0 || distance > 2 {
                continue;
            }
            if best.as_ref().is_some_and(|(best, _)| *best <= distance) {
                continue;
            }
            best = Some((distance, label.clone()));
        }
        best.map(|(_, label)| label)
    }

    /// Ranked suggestion labels for the current query, excluding chips
    /// already in the draft.
    fn tag_suggestions_for(&self, query: &str) -> Vec<String> {
        let query = query.trim().trim_start_matches('#').to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        let mut ranked: Vec<(usize, String)> = self
            .all_tags
            .iter()
            .filter(|label| {
                !self
                    .tag_draft
                    .iter()
                    .any(|draft| draft.to_lowercase() == label.to_lowercase())
            })
            .filter_map(|label| rank_tag(&query, label).map(|score| (score, label.clone())))
            .collect();
        ranked.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        ranked.into_iter().map(|(_, label)| label).collect()
    }

    fn highlighted_suggestion(&self, query: &str) -> Option<String> {
        self.tag_suggestions_for(query)
            .get(self.tag_suggest_cursor)
            .cloned()
    }

    fn move_tag_suggestion(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(input) = self.tags_input.clone() else {
            return;
        };
        let query = input.read(cx).text().to_string();
        let count = self.tag_suggestions_for(&query).len();
        if count == 0 {
            return;
        }
        self.tag_suggest_cursor =
            (self.tag_suggest_cursor as isize + delta).rem_euclid(count as isize) as usize;
        self.tag_suggest_active = true;
        cx.notify();
    }

    /// Use the suggested existing tag for the pending misspelling choice.
    fn resolve_use_existing(&mut self, cx: &mut Context<Self>) {
        if let Some(confirm) = self.tag_confirm.take() {
            self.push_draft_label(&confirm.suggestion);
        }
        self.tag_suggest_active = false;
        self.needs_tag_input_clear = true;
        cx.notify();
    }

    /// Create the typed text as a new tag for the pending misspelling choice.
    fn resolve_create_new(&mut self, cx: &mut Context<Self>) {
        if let Some(confirm) = self.tag_confirm.take() {
            self.add_pending_tag(&confirm.typed);
        }
        self.tag_suggest_active = false;
        self.needs_tag_input_clear = true;
        cx.notify();
    }

    /// Comma in the tag input: flush whatever was typed as a chip and restart
    /// with an empty field.
    fn on_tag_input_change(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.tags_input.clone() else {
            return;
        };
        let text = input.read(cx).text().to_string();
        if !text.trim_end().ends_with(',') {
            self.tag_suggest_cursor = 0;
            self.tag_suggest_active = false;
            return;
        }
        if self.tag_confirm.is_some() {
            return;
        }
        let text = text.trim_end_matches(',').trim().to_string();
        if text.is_empty() {
            self.needs_tag_input_clear = true;
            cx.notify();
            return;
        }
        self.resolve_tag_text(&text, cx);
    }

    /// Turn raw pending text into a chip, unless it is empty or already present.
    fn add_pending_tag(&mut self, tag_raw: &str) {
        let tag = tag_raw.trim().trim_start_matches('#').to_lowercase();
        if tag.is_empty() {
            return;
        }
        self.push_draft_label(&tag);
    }

    /// Add a chip unless an equal (case-insensitive) one is already present.
    fn push_draft_label(&mut self, label: &str) {
        if !self
            .tag_draft
            .iter()
            .any(|draft| draft.eq_ignore_ascii_case(label))
        {
            self.tag_draft.push(label.to_string());
        }
    }

    /// Remove a chip from the draft and keep editing.
    fn remove_tag_draft(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.tag_draft.len() {
            self.tag_draft.remove(index);
            cx.notify();
        }
    }

    fn commit_tags_edit(&mut self, cx: &mut Context<Self>) {
        if !self.editing_tags {
            return;
        }
        let Some(task) = &self.selected else {
            return;
        };
        let tags = self.tag_draft.clone();
        let task_id = task.id;
        let store = self.store.clone();
        if let Some(selected) = &mut self.selected {
            selected.direct_tags = tags.clone();
        }
        self.abandon_tags();
        cx.spawn(async move |this, cx| {
            if let Err(e) = store.set_task_tags(task_id, tags, cx).await {
                tracing::error!("Failed to set tags: {e}");
                return;
            }
            let reload = store.reload_task(task_id, cx);
            match reload.await {
                Ok(fresh) => {
                    this.update(cx, |this, cx| {
                        if this.selected.as_ref().map(|task| task.id) != Some(task_id) {
                            return;
                        }
                        this.selected = Some(fresh.clone());
                        cx.emit(TaskDetailsEvent::TaskRefreshed(fresh));
                        cx.notify();
                    })
                    .ok();
                }
                Err(e) => {
                    tracing::error!("Failed to reload task after tags write: {e}");
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// Drop the inline subtask input without notifying (callers that clear
    /// state on selection change notify themselves).
    fn abandon_subtask(&mut self) {
        self.adding_subtask = false;
        self.subtask_input = None;
        self._subtask_subscription = None;
    }

    pub fn adding_subtask(&self) -> bool {
        self.adding_subtask
    }

    /// Toggle the inline subtask input: clicking the button while already
    /// adding cancels, otherwise an autofocused title input appears below
    /// the relationship buttons.
    fn begin_subtask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_none() {
            return;
        }
        if self.adding_subtask {
            self.cancel_subtask(cx);
            return;
        }
        self.abandon_follow_up();
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_placeholder("Subtask title...", window, cx);
            state
        });
        let subscription = cx.subscribe(&input, |this, _, event, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.commit_subtask(cx);
            }
        });
        let focus_input = input.clone();
        self.subtask_input = Some(input);
        self._subtask_subscription = Some(subscription);
        self.adding_subtask = true;
        cx.notify();
        window.on_next_frame(move |window, cx| {
            focus_input.update(cx, |state, cx| state.focus(window, cx));
        });
    }

    fn commit_subtask(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.subtask_input.clone() else {
            return;
        };
        let Some(task) = &self.selected else {
            return;
        };
        let parent_id = task.id;
        let title = input.read(cx).text().to_string();
        let title = title.trim().to_string();
        self.abandon_subtask();
        if title.is_empty() {
            cx.notify();
            return;
        }
        let create = self.store.insert_subtask(parent_id, title, cx);
        cx.spawn(async move |this, cx| match create.await {
            Ok(_created) => {
                this.update(cx, |this, cx| {
                    this.refresh_subtasks(cx);
                    cx.emit(TaskDetailsEvent::SubtaskCreated);
                    cx.notify();
                })
                .ok();
            }
            Err(e) => {
                tracing::error!("Failed to create subtask: {e}");
                this.update(cx, |this, cx| {
                    this.link_error = Some(format!("Couldn't create subtask: {e}"));
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    pub fn cancel_subtask(&mut self, cx: &mut Context<Self>) {
        if !self.adding_subtask {
            return;
        }
        self.abandon_subtask();
        cx.notify();
    }

    /// Drop the inline follow-up input without notifying (callers that
    /// clear state on selection change notify themselves).
    fn abandon_follow_up(&mut self) {
        self.adding_follow_up = false;
        self.follow_up_input = None;
        self._follow_up_subscription = None;
    }

    pub fn adding_follow_up(&self) -> bool {
        self.adding_follow_up
    }

    /// Toggle the inline follow-up input: clicking the button while already
    /// adding cancels, otherwise an autofocused title input appears below
    /// the relationship buttons.
    fn begin_follow_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_none() {
            return;
        }
        if self.adding_follow_up {
            self.cancel_follow_up(cx);
            return;
        }
        self.abandon_subtask();
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_placeholder("Follow-up title...", window, cx);
            state
        });
        let subscription = cx.subscribe(&input, |this, _, event, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.commit_follow_up(cx);
            }
        });
        let focus_input = input.clone();
        self.follow_up_input = Some(input);
        self._follow_up_subscription = Some(subscription);
        self.adding_follow_up = true;
        cx.notify();
        window.on_next_frame(move |window, cx| {
            focus_input.update(cx, |state, cx| state.focus(window, cx));
        });
    }

    fn commit_follow_up(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.follow_up_input.clone() else {
            return;
        };
        let Some(task) = &self.selected else {
            return;
        };
        let blocked_by = task.id;
        let title = input.read(cx).text().to_string();
        let title = title.trim().to_string();
        self.abandon_follow_up();
        if title.is_empty() {
            cx.notify();
            return;
        }
        let create = self.store.create_follow_up(blocked_by, title, cx);
        cx.spawn(async move |this, cx| match create.await {
            Ok(_created) => {
                this.update(cx, |this, cx| {
                    this.link_error = None;
                    this.refresh_blocking(cx);
                    cx.emit(TaskDetailsEvent::FollowUpCreated);
                    cx.notify();
                })
                .ok();
            }
            Err(e) => {
                tracing::error!("Failed to create follow-up task: {e}");
                this.update(cx, |this, cx| {
                    this.link_error = Some(format!("Couldn't create follow-up: {e}"));
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    pub fn cancel_follow_up(&mut self, cx: &mut Context<Self>) {
        if !self.adding_follow_up {
            return;
        }
        self.abandon_follow_up();
        cx.notify();
    }

    /// Reload the tasks this task blocks ("Linked to"), e.g. right after a
    /// follow-up task was created.
    fn refresh_blocking(&mut self, cx: &mut Context<Self>) {
        let Some(task_id) = self.selected.as_ref().map(|task| task.id) else {
            return;
        };
        let fetch = self.store.list_blocking_tasks(task_id, cx);
        self._blocking_fetch = Some(cx.spawn(async move |this, cx| match fetch.await {
            Ok(blocking) => {
                this.update(cx, |this, cx| {
                    this.blocking = blocking;
                    this._blocking_fetch = None;
                    cx.notify();
                })
                .ok();
            }
            Err(e) => {
                tracing::error!("Failed to fetch linked tasks: {e}");
            }
        }));
    }

    /// Remove the blocker link so `linked_id` is no longer blocked by the
    /// selected task.
    fn remove_linked(&mut self, linked_id: u64, cx: &mut Context<Self>) {
        let Some(task) = &self.selected else {
            return;
        };
        let remove = self.store.remove_blocker(linked_id, task.id, cx);
        cx.spawn(async move |this, cx| match remove.await {
            Ok(_) => {
                this.update(cx, |this, cx| {
                    this.refresh_blocking(cx);
                    cx.notify();
                })
                .ok();
            }
            Err(e) => {
                tracing::error!("Failed to unlink task: {e}");
            }
        })
        .detach();
    }

    fn close_repeat_picker(&mut self) {
        self.repeat_picker = None;
        self._repeat_subscription = None;
    }

    pub fn close_repeat_picker_and_notify(&mut self, cx: &mut Context<Self>) {
        self.close_repeat_picker();
        cx.notify();
    }

    pub fn repeat_picker_open(&self) -> bool {
        self.repeat_picker.is_some()
    }

    /// True when the card was closed by an outside mousedown within the
    /// ignore window, consuming the marker so only that closing click is
    /// swallowed.
    fn take_recent_repeat_outside_close(&mut self) -> bool {
        let Some(closed_at) = self.repeat_outside_closed_at.take() else {
            return false;
        };
        closed_at.elapsed() < OUTSIDE_CLOSE_IGNORE_WINDOW
    }

    fn open_repeat_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task_id) = self.selected.as_ref().map(|task| task.id) else {
            return;
        };
        self.until_outside_closed_at = None;
        self.blocker_outside_closed_at = None;
        self.after_outside_closed_at = None;
        self.deadline_outside_closed_at = None;
        self.close_until_panel();
        self.close_blocker_picker();
        self.close_after_picker();
        self.abandon_subtask();
        self.abandon_follow_up();
        self.link_error = None;
        let picker = cx.new(|cx| RepeatPicker::new(None, window, cx));
        let subscription = cx.subscribe(&picker, |this, _picker, event, cx| match event {
            RepeatPickerEvent::Saved {
                interval_days,
                time_of_day,
            } => {
                this.close_repeat_picker();
                let Some(task) = this.selected.clone() else {
                    return;
                };
                let task_id = task.id;
                let name = task.title.clone();
                // The picker edits interval and due time only; keep any
                // existing start time.
                let start_time_of_day = this
                    .repeat_template
                    .clone()
                    .and_then(|t| t.start_time_of_day);
                let set = this.store.set_repeat(
                    task_id,
                    name,
                    *interval_days,
                    *time_of_day,
                    start_time_of_day,
                    cx,
                );
                cx.spawn(async move |this, cx| match set.await {
                    Ok(template) => {
                        this.update(cx, |this, cx| {
                            this.link_error = None;
                            // Show the chosen interval in the details right away.
                            this.repeat_template = Some(template);
                            cx.notify();
                        })
                        .ok();
                    }
                    Err(e) => {
                        tracing::error!("Failed to save repeat template: {e}");
                        this.update(cx, |this, cx| {
                            this.link_error = Some(format!("Couldn't save repeat: {e}"));
                            cx.notify();
                        })
                        .ok();
                    }
                })
                .detach();
            }
            RepeatPickerEvent::Removed => {
                this.close_repeat_picker();
                let Some(task_id) = this.selected.as_ref().map(|task| task.id) else {
                    return;
                };
                let remove = this.store.remove_repeat(task_id, cx);
                cx.spawn(async move |this, cx| match remove.await {
                    Ok(()) => {
                        this.update(cx, |this, cx| {
                            this.link_error = None;
                            this.repeat_template = None;
                            cx.notify();
                        })
                        .ok();
                    }
                    Err(e) => {
                        tracing::error!("Failed to remove repeat template: {e}");
                        this.update(cx, |this, cx| {
                            this.link_error = Some(format!("Couldn't remove repeat: {e}"));
                            cx.notify();
                        })
                        .ok();
                    }
                })
                .detach();
            }
        });
        self.repeat_picker = Some(picker.clone());
        self._repeat_subscription = Some(subscription);
        cx.notify();
        let fetch = self.store.get_repeat(task_id, cx);
        cx.spawn(async move |this, cx| {
            let template = match fetch.await {
                Ok(template) => template,
                Err(e) => {
                    tracing::error!("Failed to fetch repeat template: {e}");
                    return;
                }
            };
            this.update(cx, |this, cx| {
                if let Some(picker) = this.repeat_picker.clone() {
                    picker.update(cx, |picker, cx| picker.set_current(template, cx));
                }
            })
            .ok();
        })
        .detach();
    }

    fn repeat_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(picker) = self.repeat_picker.clone() {
            div()
                .absolute()
                .top(relative(1.))
                .mt(px(4.))
                .left(px(0.))
                .right(px(0.))
                .bg(rgb(CARD_BG))
                .border_1()
                .border_color(rgb(HAIRLINE))
                .rounded_md()
                .px_3()
                .py_2()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.repeat_outside_closed_at = Some(std::time::Instant::now());
                    this.close_repeat_picker_and_notify(cx);
                }))
                .child(picker)
                .into_any_element()
        } else {
            div().into_any_element()
        }
    }

    fn close_until_panel(&mut self) {
        self.until_picker = None;
        self._until_picker_subscription = None;
    }

    pub fn until_panel_open(&self) -> bool {
        self.until_picker.is_some()
    }

    pub fn close_until_panel_and_notify(&mut self, cx: &mut Context<Self>) {
        self.close_until_panel();
        cx.notify();
    }

    /// True when the card was closed by an outside mousedown within the
    /// ignore window, consuming the marker so only that closing click is
    /// swallowed.
    fn take_recent_until_outside_close(&mut self) -> bool {
        let Some(closed_at) = self.until_outside_closed_at.take() else {
            return false;
        };
        closed_at.elapsed() < OUTSIDE_CLOSE_IGNORE_WINDOW
    }

    fn close_deadline_picker(&mut self) {
        self.deadline_picker = None;
        self._deadline_subscription = None;
    }

    pub fn deadline_picker_open(&self) -> bool {
        self.deadline_picker.is_some()
    }

    pub fn close_deadline_picker_and_notify(&mut self, cx: &mut Context<Self>) {
        self.close_deadline_picker();
        cx.notify();
    }

    /// True when the card was closed by an outside mousedown within the
    /// ignore window, consuming the marker so only that closing click is
    /// swallowed.
    fn take_recent_deadline_outside_close(&mut self) -> bool {
        let Some(closed_at) = self.deadline_outside_closed_at.take() else {
            return false;
        };
        closed_at.elapsed() < OUTSIDE_CLOSE_IGNORE_WINDOW
    }

    fn open_deadline_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_none() {
            return;
        }
        // Preselect the current deadline so the picker's top row, preset
        // highlight and calendar circle reflect it from the start.
        let deadline = self.selected.as_ref().and_then(|task| task.deadline);
        self.until_outside_closed_at = None;
        self.blocker_outside_closed_at = None;
        self.after_outside_closed_at = None;
        self.repeat_outside_closed_at = None;
        self.close_until_panel();
        self.close_blocker_picker();
        self.close_after_picker();
        self.close_repeat_picker();
        let picker = cx.new(|cx| DateTimePicker::new(window, cx));
        if let Some(deadline) = deadline {
            picker.update(cx, |picker, cx| picker.set_picked(deadline, cx));
        }
        let subscription = cx.subscribe(&picker, |this, _picker, event, cx| match event {
            DateTimePickerEvent::Committed(deadline) => {
                this.write_deadline(Some(*deadline), cx);
            }
        });
        self.deadline_picker = Some(picker);
        self._deadline_subscription = Some(subscription);
        cx.notify();
    }

    /// Optimistic local update, then persist and reload from the DB so both
    /// this panel and the task list converge on stored truth.
    fn write_deadline(&mut self, value: Option<u64>, cx: &mut Context<Self>) {
        let Some(task) = &self.selected else {
            return;
        };
        let task_id = task.id;
        let store = self.store.clone();
        if let Some(selected) = &mut self.selected {
            selected.task.deadline = value;
        }
        self.close_deadline_picker();
        let write = store.set_deadline(task_id, value, cx);
        cx.spawn(async move |this, cx| {
            if let Err(e) = write.await {
                tracing::error!(?e, "Failed set_deadline");
                return;
            }
            let reload = store.reload_task(task_id, cx);
            match reload.await {
                Ok(fresh) => {
                    this.update(cx, |this, cx| {
                        this.selected = Some(fresh.clone());
                        cx.emit(TaskDetailsEvent::TaskRefreshed(fresh));
                        cx.notify();
                    })
                    .ok();
                }
                Err(e) => {
                    tracing::error!(?e, "Failed to reload task after deadline write");
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// Floating card below the deadline property, mirroring `until_card`.
    /// Hug the picker instead of stretching across the pane.
    fn deadline_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(picker) = self.deadline_picker.clone() {
            div()
                .absolute()
                .top(relative(1.))
                .mt(px(4.))
                .left(px(0.))
                .bg(rgb(CARD_BG))
                .border_1()
                .border_color(rgb(HAIRLINE))
                .rounded_md()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.deadline_outside_closed_at = Some(std::time::Instant::now());
                    this.close_deadline_picker_and_notify(cx);
                }))
                .child(picker)
        } else {
            div()
        }
    }

    fn open_until_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_none() {
            return;
        }
        self.blocker_outside_closed_at = None;
        self.after_outside_closed_at = None;
        self.repeat_outside_closed_at = None;
        self.deadline_outside_closed_at = None;
        self.close_blocker_picker();
        self.close_after_picker();
        self.close_repeat_picker();
        self.close_deadline_picker();
        let picker = cx.new(|cx| DateTimePicker::new(window, cx));
        let subscription = cx.subscribe(&picker, |this, _picker, event, cx| match event {
            DateTimePickerEvent::Committed(until) => {
                eprintln!("DBG committed: {until}");
                this.apply_blocked_until(*until, true, cx);
            }
        });
        self.until_picker = Some(picker);
        self._until_picker_subscription = Some(subscription);
        cx.notify();
    }

    fn close_blocker_picker(&mut self) {
        self.blocker_picker = None;
        self._blocker_picker_subscription = None;
    }

    pub fn close_blocker_picker_and_notify(&mut self, cx: &mut Context<Self>) {
        self.close_blocker_picker();
        cx.notify();
    }

    pub fn blocker_picker_open(&self) -> bool {
        self.blocker_picker.is_some()
    }

    /// True when the picker was closed by an outside mousedown within the
    /// ignore window, consuming the marker so only that closing click is
    /// swallowed.
    fn take_recent_blocker_outside_close(&mut self) -> bool {
        let Some(closed_at) = self.blocker_outside_closed_at.take() else {
            return false;
        };
        closed_at.elapsed() < OUTSIDE_CLOSE_IGNORE_WINDOW
    }

    fn open_blocker_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task_id) = self.selected.as_ref().map(|task| task.id) else {
            return;
        };
        self.until_outside_closed_at = None;
        self.after_outside_closed_at = None;
        self.repeat_outside_closed_at = None;
        self.deadline_outside_closed_at = None;
        self.close_until_panel();
        self.close_after_picker();
        self.close_repeat_picker();
        self.close_deadline_picker();
        let picker = cx.new(|cx| TaskPicker::new(Vec::new(), window, cx));
        let subscription = cx.subscribe(&picker, move |this, _picker, event, cx| match event {
            TaskPickerEvent::Selected(blocker_id) => {
                this.close_blocker_picker();
                let add = this.store.add_blocker(task_id, *blocker_id, cx);
                cx.spawn(async move |this, cx| match add.await {
                    Ok(blockers) => {
                        this.update(cx, |this, cx| {
                            this.set_blockers(blockers, cx);
                        })
                        .ok();
                    }
                    Err(e) => {
                        tracing::error!("Failed to add blocker: {e}");
                    }
                })
                .detach();
            }
            TaskPickerEvent::Dismissed => {
                this.close_blocker_picker();
                cx.notify();
            }
        });
        self.blocker_picker = Some(picker.clone());
        self._blocker_picker_subscription = Some(subscription);
        cx.notify();
        window.on_next_frame(move |window, cx| {
            picker.update(cx, |picker, cx| {
                picker.focus_filter(window, cx);
            });
        });
        let fetch = self.store.blocker_candidates(task_id, cx);
        cx.spawn(async move |this, cx| {
            let tasks = match fetch.await {
                Ok(tasks) => tasks,
                Err(e) => {
                    tracing::error!("Failed to fetch blocker candidates: {e}");
                    return;
                }
            };
            this.update(cx, |this, cx| {
                if let Some(picker) = this.blocker_picker.clone() {
                    picker.update(cx, |picker, cx| picker.set_tasks(tasks, cx));
                }
            })
            .ok();
        })
        .detach();
    }

    fn close_after_picker(&mut self) {
        self.after_picker = None;
        self._after_picker_subscription = None;
    }

    pub fn close_after_picker_and_notify(&mut self, cx: &mut Context<Self>) {
        self.close_after_picker();
        cx.notify();
    }

    pub fn after_picker_open(&self) -> bool {
        self.after_picker.is_some()
    }

    /// True when the picker was closed by an outside mousedown within the
    /// ignore window, consuming the marker so only that closing click is
    /// swallowed.
    fn take_recent_after_outside_close(&mut self) -> bool {
        let Some(closed_at) = self.after_outside_closed_at.take() else {
            return false;
        };
        closed_at.elapsed() < OUTSIDE_CLOSE_IGNORE_WINDOW
    }

    fn open_after_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task_id) = self.selected.as_ref().map(|task| task.id) else {
            return;
        };
        self.until_outside_closed_at = None;
        self.blocker_outside_closed_at = None;
        self.repeat_outside_closed_at = None;
        self.deadline_outside_closed_at = None;
        self.close_until_panel();
        self.close_blocker_picker();
        self.close_repeat_picker();
        self.close_deadline_picker();
        self.link_error = None;
        let picker = cx.new(|cx| TaskPicker::new(Vec::new(), window, cx));
        let subscription = cx.subscribe(&picker, move |this, _picker, event, cx| match event {
            TaskPickerEvent::Selected(after_id) => {
                this.close_after_picker();
                let add = this.store.add_after(task_id, *after_id, cx);
                cx.spawn(async move |this, cx| match add.await {
                    Ok(after_tasks) => {
                        this.update(cx, |this, cx| {
                            this.link_error = None;
                            this.set_after_tasks(after_tasks, cx);
                        })
                        .ok();
                    }
                    Err(e) => {
                        tracing::error!("Failed to add after link: {e}");
                        this.update(cx, |this, cx| {
                            this.link_error = Some(format!("Couldn't add task: {e}"));
                            cx.notify();
                        })
                        .ok();
                    }
                })
                .detach();
            }
            TaskPickerEvent::Dismissed => {
                this.close_after_picker();
                cx.notify();
            }
        });
        self.after_picker = Some(picker.clone());
        self._after_picker_subscription = Some(subscription);
        cx.notify();
        window.on_next_frame(move |window, cx| {
            picker.update(cx, |picker, cx| {
                picker.focus_filter(window, cx);
            });
        });
        let fetch = self.store.after_candidates(task_id, cx);
        cx.spawn(async move |this, cx| {
            let tasks = match fetch.await {
                Ok(tasks) => tasks,
                Err(e) => {
                    tracing::error!("Failed to fetch after candidates: {e}");
                    return;
                }
            };
            this.update(cx, |this, cx| {
                if let Some(picker) = this.after_picker.clone() {
                    picker.update(cx, |picker, cx| picker.set_tasks(tasks, cx));
                }
            })
            .ok();
        })
        .detach();
    }

    fn apply_blocked_until(&mut self, until: u64, refocus_time: bool, cx: &mut Context<Self>) {
        self.write_blocked_until(Some(until), refocus_time, cx);
    }

    fn clear_blocked_until(&mut self, cx: &mut Context<Self>) {
        self.write_blocked_until(None, false, cx);
    }

    /// Optimistic local update, then persist and reload from the DB so both
    /// this panel and the task list converge on stored truth.
    fn write_blocked_until(
        &mut self,
        value: Option<u64>,
        refocus_time: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(task) = &self.selected else {
            return;
        };
        let task_id = task.id;
        let store = self.store.clone();
        if let Some(selected) = &mut self.selected {
            selected.task.blocked_until = value;
        }
        self.close_until_panel();
        self.time_edit = None;
        self.focus_time_edit = refocus_time && self.until_today_tomorrow().is_some();
        let write = store.set_blocked_until(task_id, value, cx);
        cx.spawn(async move |this, cx| {
            if let Err(e) = write.await {
                tracing::error!(?e, "Failed set_blocked_until");
                return;
            }
            let reload = store.reload_task(task_id, cx);
            match reload.await {
                Ok(fresh) => {
                    this.update(cx, |this, cx| {
                        this.selected = Some(fresh.clone());
                        cx.emit(TaskDetailsEvent::TaskRefreshed(fresh));
                        cx.notify();
                    })
                    .ok();
                }
                Err(e) => {
                    tracing::error!(?e, "Failed to reload task after blocked_until write");
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// Floating card below the "+ blocked until" button: menu-style rows
    /// separated by hairlines, floating above the content underneath.
    fn until_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(picker) = self.until_picker.clone() {
            div()
                .absolute()
                .top(relative(1.))
                .mt(px(4.))
                .left(px(0.))
                .right(px(0.))
                .bg(rgb(CARD_BG))
                .border_1()
                .border_color(rgb(HAIRLINE))
                .rounded_md()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.until_outside_closed_at = Some(std::time::Instant::now());
                    this.close_until_panel_and_notify(cx);
                }))
                .child(picker)
        } else {
            div()
        }
    }

    fn blocker_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(picker) = self.blocker_picker.clone() {
            div()
                .absolute()
                .top(relative(1.))
                .mt(px(4.))
                .left(px(0.))
                .right(px(0.))
                .bg(rgb(CARD_BG))
                .border_1()
                .border_color(rgb(HAIRLINE))
                .rounded_md()
                .px_3()
                .py_2()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.blocker_outside_closed_at = Some(std::time::Instant::now());
                    this.close_blocker_picker_and_notify(cx);
                }))
                .child(picker)
                .into_any_element()
        } else {
            div().into_any_element()
        }
    }

    fn after_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(picker) = self.after_picker.clone() {
            div()
                .absolute()
                .top(relative(1.))
                .mt(px(4.))
                .left(px(0.))
                .right(px(0.))
                .bg(rgb(CARD_BG))
                .border_1()
                .border_color(rgb(HAIRLINE))
                .rounded_md()
                .px_3()
                .py_2()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.after_outside_closed_at = Some(std::time::Instant::now());
                    this.close_after_picker_and_notify(cx);
                }))
                .child(picker)
                .into_any_element()
        } else {
            div().into_any_element()
        }
    }

    fn remove_blocker(&mut self, blocker_id: u64, cx: &mut Context<Self>) {
        let Some(task) = &self.selected else {
            return;
        };
        let remove = self.store.remove_blocker(task.id, blocker_id, cx);
        cx.spawn(async move |this, cx| match remove.await {
            Ok(blockers) => {
                this.update(cx, |this, cx| {
                    this.set_blockers(blockers, cx);
                })
                .ok();
            }
            Err(e) => {
                tracing::error!("Failed to remove blocker: {e}");
            }
        })
        .detach();
    }

    fn remove_after(&mut self, after_id: u64, cx: &mut Context<Self>) {
        let Some(task) = &self.selected else {
            return;
        };
        let remove = self.store.remove_after(task.id, after_id, cx);
        cx.spawn(async move |this, cx| match remove.await {
            Ok(after_tasks) => {
                this.update(cx, |this, cx| {
                    this.set_after_tasks(after_tasks, cx);
                })
                .ok();
            }
            Err(e) => {
                tracing::error!("Failed to remove after link: {e}");
            }
        })
        .detach();
    }

    /// "Blocked until" row. For today/tomorrow the right side is an
    /// editable HH:MM pair (created lazily, autofocused once after picking);
    /// other dates render as static text.
    fn until_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A stale time block (already past) shows nothing at all, mirroring
        // `computed_blocked` which stops treating it as blocking.
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let fresh = self
            .selected
            .as_ref()
            .and_then(|task| task.blocked_until)
            .is_some_and(|until| until > now_secs);
        if !fresh {
            return div();
        }

        let clear_button = Button::new("clear-blocked-until")
            .ghost()
            .compact()
            .cursor_pointer()
            .label("×")
            .tooltip("Clear time block")
            .on_click(cx.listener(|this, _, _, cx| {
                this.clear_blocked_until(cx);
            }));

        if let Some((day_label, hour, minute)) = self.until_today_tomorrow() {
            if self.time_edit.is_none() {
                let make_cell = |value: String, window: &mut Window, cx: &mut Context<Self>| {
                    let input = cx.new(|cx| {
                        let mut state = InputState::new(window, cx);
                        state.set_value(&value, window, cx);
                        state
                    });
                    let subscription = cx.subscribe(&input, |this, _, event, cx| {
                        if matches!(event, InputEvent::PressEnter { .. }) {
                            this.commit_time_inputs(cx);
                        }
                    });
                    (input, subscription)
                };
                let (hour_input, hour_sub) = make_cell(format!("{hour:02}"), window, cx);
                let (minute_input, minute_sub) = make_cell(format!("{minute:02}"), window, cx);
                self.time_edit = Some(TimeEditInputs {
                    hour: hour_input.clone(),
                    minute: minute_input,
                    _subscriptions: vec![hour_sub, minute_sub],
                });
                if self.focus_time_edit {
                    self.focus_time_edit = false;
                    window.on_next_frame(move |window, cx| {
                        hour_input.update(cx, |state, cx| state.focus(window, cx));
                    });
                }
            }
            let time_cells = self.time_edit.clone().map(|edit| {
                div()
                    .h_flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .w(px(30.))
                            .child(Input::new(&edit.hour).small().appearance(false)),
                    )
                    .child(div().text_sm().text_color(rgb(0xa3a3a3)).child(":"))
                    .child(
                        div()
                            .w(px(30.))
                            .child(Input::new(&edit.minute).small().appearance(false)),
                    )
            });
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .text_color(rgb(0xe5e5e5))
                        .child(format!("Blocked until {day_label}")),
                )
                .children(time_cells)
                .child(clear_button)
        } else if let Some(until) = self.selected.as_ref().and_then(|t| t.blocked_until) {
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .text_color(rgb(0xe5e5e5))
                        .child(format!("Blocked until {}", format_deadline(until))),
                )
                .child(clear_button)
        } else {
            div()
        }
    }

    /// Branch and worktree on one line, both with Zed's icons: the task's
    /// branch, then the run's chosen worktree (its directory name). The
    /// worktree defaults to the branch name while the run has no worktree
    /// on disk yet; a real worktree also gets a link button opening its
    /// directory.
    fn branch_row(&self, branch: &str) -> impl IntoElement {
        let worktree_dir: Option<String> = self
            .coding
            .as_ref()
            .map(|view| view.run.id)
            .and_then(|run_id| {
                self.run_worktrees
                    .iter()
                    .find(|worktree| worktree.run_id == run_id && worktree.removed_at.is_none())
            })
            .map(|worktree| worktree.worktree_path.clone())
            .filter(|path| !path.is_empty());
        let worktree = worktree_dir
            .as_deref()
            .and_then(|path| {
                std::path::Path::new(path)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| branch.to_string());
        div()
            .h_flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .id("details-branch")
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .text_xs()
                    .text_color(rgb(0xa3a3a3))
                    .tooltip(move |window, cx| {
                        gpui_component::tooltip::Tooltip::new("branch").build(window, cx)
                    })
                    .child(
                        svg()
                            .data(GIT_BRANCH_ICON_SVG)
                            .size(px(14.))
                            .text_color(rgb(0x737373)),
                    )
                    .child(branch.to_string()),
            )
            .child(
                div()
                    .id("details-worktree")
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .text_xs()
                    .text_color(rgb(0xa3a3a3))
                    .tooltip(move |window, cx| {
                        gpui_component::tooltip::Tooltip::new("worktree").build(window, cx)
                    })
                    .child(
                        svg()
                            .data(GIT_WORKTREE_ICON_SVG)
                            .size(px(14.))
                            .text_color(rgb(0x737373)),
                    )
                    .child(worktree),
            )
            .when_some(worktree_dir, |this, dir| {
                this.child(
                    Button::new("open-worktree-dir")
                        .ghost()
                        .compact()
                        .cursor_pointer()
                        .icon(IconName::ExternalLink)
                        .tooltip("Open worktree directory")
                        .on_click(move |_, _, _| {
                            crate::todoist_auth::open_path(&dir);
                        }),
                )
            })
    }

    /// Copy the whole task as JSON: what the pane shows, in one object a
    /// prompt or another tool can take as it stands.
    ///
    /// The spec is namespaced data the selection does not carry (see
    /// [`Self::load_coding`]), so the copy reads it fresh; a read that fails is
    /// reported instead of copied around, since a spec-less object would look
    /// like a task that has no spec.
    fn copy_task_json(&mut self, cx: &mut Context<Self>) {
        let Some(task_id) = self.selected.as_ref().map(|task| task.id) else {
            return;
        };
        let store = self.store.clone();
        self._copy_task = Some(cx.spawn(async move |this, cx| {
            let task = match store.get_task_meta(task_id, cx).await {
                Ok(task) => task,
                Err(error) => {
                    tracing::error!("Failed to read the task to copy: {error}");
                    return;
                }
            };
            this.update(cx, |this, cx| {
                // The read outlived the click: only copy for the task that is
                // still on screen.
                if this.selected.as_ref().map(|task| task.id) == Some(task_id) {
                    this.copy_task(&task, cx);
                }
            })
            .ok();
        }));
    }

    /// Put the task's JSON on the clipboard, for a selection already in hand.
    fn copy_task(&mut self, task: &TaskWithMeta, cx: &mut Context<Self>) {
        let json = task_json(task, &self.project_tags);
        self.copy_text(Copied::Task, json, cx);
    }

    /// Copy the description on its own, without the task around it.
    fn copy_description(&mut self, cx: &mut Context<Self>) {
        let Some(description) = self
            .selected
            .as_ref()
            .and_then(|task| task.description.clone())
            .filter(|description| !description.is_empty())
        else {
            return;
        };
        self.copy_text(Copied::Description, description, cx);
    }

    /// Put `text` on the clipboard and say so beside the control that asked.
    fn copy_text(&mut self, copied: Copied, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.copied = Some(copied);
        cx.notify();
        self._copied_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_HINT_WINDOW).await;
            this.update(cx, |this, cx| {
                // A later copy owns the note by now if it replaced this one.
                if this.copied == Some(copied) {
                    this.copied = None;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// The header's copy control: the task as JSON, with the "Copied" note
    /// beside it once it has copied. It ends the title row, which puts it at
    /// the pane's top right without the close button's corner (that one is
    /// painted outside the scrolling body).
    fn json_copy_control(&self, task_id: u64, cx: &mut Context<Self>) -> AnyElement {
        div()
            .debug_selector(|| "details-copy-json".to_string())
            .flex_shrink_0()
            .h_flex()
            .items_center()
            .gap_1()
            .child(
                Button::new(("details-copy-json-button", task_id))
                    .ghost()
                    .compact()
                    .icon(Icon::default().data(COPY_JSON_ICON_SVG))
                    .tooltip("Copy the task as JSON (title, description, spec, context)")
                    .on_click(cx.listener(|this, _, _, cx| this.copy_task_json(cx))),
            )
            .when(self.copied == Some(Copied::Task), |this| {
                this.child(copied_hint())
            })
            .into_any_element()
    }

    /// The description's copy control, revealed on hover: the description is
    /// the pane's largest block of prose, so it gets its own button rather
    /// than a trip through the JSON. A sibling of the text, not a layer over
    /// it, so no line is ever covered.
    fn description_copy_control(&self, task_id: u64, cx: &mut Context<Self>) -> AnyElement {
        let copied = self.copied == Some(Copied::Description);
        div()
            .debug_selector(|| "details-copy-description".to_string())
            .flex_shrink_0()
            .h_flex()
            .items_center()
            .gap_1()
            .when(!copied, |this| {
                // Hidden until the description is hovered; the note is what
                // keeps it on screen once it has copied.
                this.opacity(0.0)
                    .group_hover(DESCRIPTION_HOVER_GROUP, |style| style.opacity(1.0))
            })
            .child(
                Button::new(("details-copy-description-button", task_id))
                    .ghost()
                    .compact()
                    .icon(IconName::Copy)
                    .tooltip("Copy the description")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.copy_description(cx);
                        // The block underneath opens the editor on a click;
                        // copying is not that click.
                        cx.stop_propagation();
                    })),
            )
            .when(copied, |this| this.child(copied_hint()))
            .into_any_element()
    }

    /// Deadline and repeats on one inline row. A set property renders as
    /// its icon plus the value (the deadline keeps its text in a hover
    /// tooltip); an unset one renders as a "+ …" button opening its picker.
    fn deadline_repeat_row(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let deadline = self.selected.as_ref().and_then(|task| task.deadline);
        let repeat = self
            .repeat_template
            .as_ref()
            .map(|template| repeat_label(template.interval_days, template.time_of_day));
        let mut row = div().h_flex().flex_wrap().items_center().gap_3();
        row =
            match deadline {
                Some(deadline) => {
                    let label = format_deadline(deadline);
                    row.child(
                        div()
                            .id(("details-deadline", deadline))
                            .h_flex()
                            .items_center()
                            .gap_1p5()
                            .text_sm()
                            .text_color(rgb(0xe5e5e5))
                            .cursor_pointer()
                            .tooltip(move |window, cx| {
                                gpui_component::tooltip::Tooltip::new("due at").build(window, cx)
                            })
                            .child(
                                svg()
                                    .data(DEADLINE_ICON_SVG)
                                    .size(px(14.))
                                    .text_color(rgb(0xa3a3a3)),
                            )
                            .child(label)
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.deadline_picker_open() {
                                    this.close_deadline_picker_and_notify(cx);
                                } else if this.take_recent_deadline_outside_close() {
                                    // The mousedown before this click already
                                    // closed the card; don't reopen it.
                                } else {
                                    this.open_deadline_picker(window, cx);
                                }
                            })),
                    )
                }
                None => row.child(relation_button("add-deadline", "+ deadline").on_click(
                    cx.listener(|this, _, window, cx| {
                        if this.deadline_picker_open() {
                            this.close_deadline_picker_and_notify(cx);
                        } else if this.take_recent_deadline_outside_close() {
                            // The mousedown before this click already closed
                            // the card; don't reopen it.
                        } else {
                            this.open_deadline_picker(window, cx);
                        }
                    }),
                )),
            };
        row = match repeat {
            Some(label) => {
                let label_for_hover = label.clone();
                row.child(
                    div()
                        .id("details-repeat")
                        .h_flex()
                        .items_center()
                        .gap_1p5()
                        .text_sm()
                        .text_color(rgb(0xe5e5e5))
                        .cursor_pointer()
                        .tooltip(move |window, cx| {
                            gpui_component::tooltip::Tooltip::new(format!(
                                "Repeats {label_for_hover}"
                            ))
                            .build(window, cx)
                        })
                        .child(
                            svg()
                                .data(REFRESH_ICON_SVG)
                                .size(px(14.))
                                .text_color(rgb(0xa3a3a3)),
                        )
                        .child(label)
                        .on_click(cx.listener(|this, _, window, cx| {
                            if this.repeat_picker_open() {
                                this.close_repeat_picker_and_notify(cx);
                            } else if this.take_recent_repeat_outside_close() {
                                // The mousedown before this click already closed
                                // the card; don't reopen it.
                            } else {
                                this.open_repeat_picker(window, cx);
                            }
                        })),
                )
            }
            None => row.child(
                relation_button("add-repeat", "+ repeat").on_click(cx.listener(
                    |this, _, window, cx| {
                        if this.repeat_picker_open() {
                            this.close_repeat_picker_and_notify(cx);
                        } else if this.take_recent_repeat_outside_close() {
                            // The mousedown before this click already closed the
                            // card; don't reopen it.
                        } else {
                            this.open_repeat_picker(window, cx);
                        }
                    },
                )),
            ),
        };
        let _ = window;
        // Blocked-by, blocked-until and after-task live on the same
        // wrapping line as deadline and repeat; their picker cards float
        // below this row.
        row = row
            .child(
                relation_button("add-blocker", "+ blocked by task").on_click(cx.listener(
                    |this, _, window, cx| {
                        if this.blocker_picker_open() {
                            this.close_blocker_picker_and_notify(cx);
                        } else if this.take_recent_blocker_outside_close() {
                            // The mousedown before this click already
                            // closed the picker; don't reopen it.
                        } else {
                            this.open_blocker_picker(window, cx);
                        }
                    },
                )),
            )
            .child(
                relation_button("add-blocked-until", "+ blocked until").on_click(cx.listener(
                    |this, _, window, cx| {
                        if this.until_panel_open() {
                            this.close_until_panel_and_notify(cx);
                        } else if this.take_recent_until_outside_close() {
                            // The mousedown before this click already
                            // closed the card; don't reopen it.
                        } else {
                            this.open_until_panel(window, cx);
                        }
                    },
                )),
            )
            .child(
                relation_button("add-after", "+ after task").on_click(cx.listener(
                    |this, _, window, cx| {
                        if this.after_picker_open() {
                            this.close_after_picker_and_notify(cx);
                        } else if this.take_recent_after_outside_close() {
                            // The mousedown before this click already
                            // closed the picker; don't reopen it.
                        } else {
                            this.open_after_picker(window, cx);
                        }
                    },
                )),
            );
        // Every picker card anchors just below this row and paints
        // deferred, over the pane content underneath.
        div()
            .relative()
            .child(row)
            .when(self.deadline_picker_open(), |this| {
                this.child(deferred(self.deadline_card(cx)))
            })
            .when(self.until_panel_open(), |this| {
                this.child(deferred(self.until_card(cx)))
            })
            .child(deferred(self.blocker_card(cx)))
            .child(deferred(self.after_card(cx)))
            .child(deferred(self.repeat_card(cx)))
    }

    fn relationships_section(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut section = div().v_flex().gap_2().mt_2();

        // The lists stack in normal flow; the "+ subtask" / "+ follow-up"
        // buttons sit under them. Picker cards float from the
        // deadline/repeat row above, painted deferred over this content.
        let mut lists = div().v_flex().gap_2();

        if self.computed_blocked() {
            lists = lists.child(
                div()
                    .text_xs()
                    .text_color(rgb(0xa3a3a3))
                    .child("Blocked by"),
            );
        }

        let blocker_rows = self
            .blockers
            .clone()
            .into_iter()
            .map(|blocker| {
                let blocker_id = blocker.id;
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id(("blocker-title", blocker_id))
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .cursor_pointer()
                            .text_color(if blocker.done {
                                rgb(0x666666)
                            } else {
                                rgb(0xe5e5e5)
                            })
                            .child(blocker.title.clone())
                            .on_click(cx.listener(move |_this, _, _, cx| {
                                cx.emit(TaskDetailsEvent::SelectTask {
                                    task_id: blocker_id,
                                });
                            })),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x737373))
                            .child(if blocker.done { "done" } else { "" }.to_string()),
                    )
                    .child(
                        Button::new(("remove-blocker", blocker_id))
                            .ghost()
                            .compact()
                            .cursor_pointer()
                            .label("×")
                            .tooltip("Remove blocker")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_blocker(blocker_id, cx);
                            })),
                    )
            })
            .collect::<Vec<_>>();
        if !blocker_rows.is_empty() {
            lists = lists.child(div().v_flex().gap_1().ml_2().children(blocker_rows));
        }

        if self
            .selected
            .as_ref()
            .and_then(|t| t.blocked_until)
            .is_some()
        {
            lists = lists.child(self.until_row(window, cx));
        }

        if !self.after_tasks.is_empty() {
            lists = lists.child(div().text_xs().text_color(rgb(0xa3a3a3)).child("After"));
        }

        let after_rows = self
            .after_tasks
            .clone()
            .into_iter()
            .map(|after| {
                let after_id = after.id;
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id(("after-title", after_id))
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .cursor_pointer()
                            .text_color(if after.done {
                                rgb(0x666666)
                            } else {
                                rgb(0xe5e5e5)
                            })
                            .child(after.title.clone())
                            .on_click(cx.listener(move |_this, _, _, cx| {
                                cx.emit(TaskDetailsEvent::SelectTask { task_id: after_id });
                            })),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x737373))
                            .child(if after.done { "done" } else { "" }.to_string()),
                    )
                    .child(
                        Button::new(("remove-after", after_id))
                            .ghost()
                            .compact()
                            .cursor_pointer()
                            .label("×")
                            .tooltip("Remove after task")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_after(after_id, cx);
                            })),
                    )
            })
            .collect::<Vec<_>>();
        if !after_rows.is_empty() {
            lists = lists.child(div().v_flex().gap_1().ml_2().children(after_rows));
        }

        // Subtasks live inside the lists so they paint before (under) the
        // floating picker cards, which are siblings added after `lists`.
        // Coding phase steps are subtasks too, but they read as the run's step
        // list at the bottom of the panel, so they are left out here.
        // Run steps are filtered at the query, but the pane keeps its own
        // gate on the explicit role: the tree may only ever list real subtasks
        // (decisions #4/#5/#25).
        let plain_subtasks: Vec<storage::Task> = self
            .subtasks
            .iter()
            .filter(|subtask| !storage::prelude::is_step(subtask))
            .cloned()
            .collect();
        if plain_subtasks.is_empty() {
            lists = lists.child(
                div()
                    .text_xs()
                    .text_color(rgb(0xa3a3a3))
                    .child("No subtasks"),
            );
        } else {
            lists = lists.child(
                div()
                    .text_xs()
                    .text_color(rgb(0xa3a3a3))
                    .child(format!("Subtasks ({})", plain_subtasks.len())),
            );
        }
        let subtask_rows = plain_subtasks
            .into_iter()
            .map(|subtask| {
                let subtask_id = subtask.id;
                MiniTaskItem::new(subtask_id, subtask.title.clone(), subtask.done).on_select(
                    cx.listener(move |_this, _: &ClickEvent, _window, cx| {
                        cx.emit(TaskDetailsEvent::SelectTask {
                            task_id: subtask_id,
                        });
                    }),
                )
            })
            .collect::<Vec<_>>();
        if !subtask_rows.is_empty() {
            lists = lists.child(mini_task_list(subtask_rows).ml_2());
        }

        // Tasks blocked by this task, grouped with its follow-ups (which
        // are blocked by it too): everything that comes after this task.
        // Follow-ups first, then the remaining blocked tasks.
        let selected_id = self.selected.as_ref().map(|t| t.id);
        let (follow_ups, other_blocked): (Vec<_>, Vec<_>) = self
            .blocking
            .clone()
            .into_iter()
            .partition(|task| selected_id.is_some_and(|id| task.source_task_id == Some(id)));
        let after_this_rows = follow_ups
            .into_iter()
            .chain(other_blocked)
            .map(|linked| {
                let linked_id = linked.id;
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id(("linked-title", linked_id))
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .cursor_pointer()
                            .text_color(if linked.done {
                                rgb(0x666666)
                            } else {
                                rgb(0xa3a3a3)
                            })
                            .child(linked.title.clone())
                            .on_click(cx.listener(move |_this, _, _, cx| {
                                cx.emit(TaskDetailsEvent::SelectTask { task_id: linked_id });
                            })),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x737373))
                            .child(if linked.done { "done" } else { "" }.to_string()),
                    )
                    .child(
                        Button::new(("remove-linked", linked_id))
                            .ghost()
                            .compact()
                            .cursor_pointer()
                            .label("×")
                            .tooltip("Unlink task")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_linked(linked_id, cx);
                            })),
                    )
            })
            .collect::<Vec<_>>();
        if !after_this_rows.is_empty() {
            lists = lists.child(div().text_xs().text_color(rgb(0xa3a3a3)).child("then"));
            lists = lists.child(div().v_flex().gap_1().ml_2().children(after_this_rows));
        }

        if let Some(error) = &self.link_error {
            lists = lists.child(
                div()
                    .text_xs()
                    .text_color(rgb(0xff6b6b))
                    .child(error.clone()),
            );
        }

        // Only "+ subtask" and "+ follow-up task" remain here, under the
        // lists: blocked-by, blocked-until and after-task moved up to the
        // deadline/repeat row.
        let mut actions = div().v_flex().gap_2();
        if self.adding_subtask
            && let Some(input) = self.subtask_input.clone()
        {
            actions = actions.child(div().ml_2().child(Input::new(&input)));
        }
        if self.adding_follow_up
            && let Some(input) = self.follow_up_input.clone()
        {
            actions = actions.child(div().ml_2().child(Input::new(&input)));
        }
        actions = actions.child(
            div()
                .h_flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    relation_button("add-subtask", "+ subtask").on_click(cx.listener(
                        |this, _, window, cx| {
                            this.begin_subtask(window, cx);
                        },
                    )),
                )
                .child(
                    relation_button("add-follow-up", "+ follow-up task").on_click(cx.listener(
                        |this, _, window, cx| {
                            this.begin_follow_up(window, cx);
                        },
                    )),
                ),
        );

        section = section.child(div().v_flex().gap_2().child(lists).child(actions));

        section
    }
}

/// The description editor grows with its text up to this many lines, then
/// scrolls inside that height.
const DESCRIPTION_MAX_LINES: usize = 12;

/// The title editor grows with its text from a single line up to this many
/// lines, then scrolls inside that height.
const TITLE_MAX_LINES: usize = 8;

/// Lucide `refresh-cw`: two half-circle arrows chasing each other. Drawn
/// with an opaque stroke; GPUI renders SVG data as an alpha mask tinted by
/// the element's text color, so the icon picks up the surrounding text
/// color automatically.
const REFRESH_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#000000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/></svg>"##;

/// Deadline glyph (a calendar outline), same stroke technique as the repeat
/// icon so it tints with the element's text color.
const DEADLINE_ICON_SVG: &[u8] = include_bytes!("../../assets/icons/deadline.svg");

/// Zed's `git_branch` icon (Lucide, ISC — see Zed's `assets/icons/LICENSES`).
/// Strokes converted to opaque black so GPUI's alpha-mask rendering tints it
/// with the element's text color, like the other icons here.
const GIT_BRANCH_ICON_SVG: &[u8] = include_bytes!("../../assets/icons/git_branch.svg");

/// Zed's `git_worktree` icon (Lucide, ISC), same opaque-stroke conversion.
const GIT_WORKTREE_ICON_SVG: &[u8] = include_bytes!("../../assets/icons/git_worktree.svg");

/// Copying a task as JSON: Lucide's `copy` page (ISC) with JSON braces inside
/// the front page. The panel has no bundled icon for "as data", and two copy
/// buttons whose only difference is a tooltip are indistinguishable.
const COPY_JSON_ICON_SVG: &[u8] = include_bytes!("../../assets/icons/copy_json.svg");

/// Description placeholder mark: the `file-text` strokes without the file
/// outline. The first two strokes are full width; the third is half width.
const DESCRIPTION_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#000000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M8 9h8"/><path d="M8 13h8"/><path d="M8 17h4"/></svg>"##;

/// The note a copy control shows once it has copied, for
/// [`COPIED_HINT_WINDOW`].
fn copied_hint() -> AnyElement {
    div()
        .text_xs()
        .text_color(rgb(0xa3a3a3))
        .child("Copied")
        .into_any_element()
}

/// Small transparent relationship button: gray text with a gray hairline
/// outline, shared by the buttons in the relationships section.
fn relation_button(id: &'static str, label: &str) -> Button {
    Button::new(id)
        .ghost()
        .compact()
        .with_size(gpui_component::Size::Small)
        .border_1()
        .border_color(rgb(HAIRLINE))
        .text_color(rgb(0xa3a3a3))
        .cursor_pointer()
        .label(label)
}

fn field_label(label: &str) -> impl IntoElement {
    div()
        .text_xs()
        .font_semibold()
        .text_color(rgb(0xa3a3a3))
        .child(label.to_string())
}

fn field(label: &str, value: String) -> impl IntoElement {
    div()
        .v_flex()
        .gap_1()
        .child(field_label(label))
        .child(div().text_sm().text_color(rgb(0xe5e5e5)).child(value))
}

/// A coarse `3h ago` age, the way GitHub's issue header reads. The exact
/// minute is never what the row is for, so the unit widens with the span.
fn relative_age(now_secs: i64, at_secs: i64) -> String {
    let seconds = (now_secs - at_secs).max(0);
    match seconds {
        0..=59 => "just now".to_string(),
        60..=3_599 => format!("{}m ago", seconds / 60),
        3_600..=86_399 => format!("{}h ago", seconds / 3_600),
        86_400..=604_799 => format!("{}d ago", seconds / 86_400),
        604_800..=2_592_000 => format!("{}w ago", seconds / 604_800),
        2_592_001..=31_536_000 => format!("{}mo ago", seconds / 2_592_000),
        _ => format!("{}y ago", seconds / 31_536_000),
    }
}

/// GitHub's header shows the issue's latest transition, not both dates: a
/// closed issue reads `closed 3h ago`, an open one `opened 3h ago`. `None`
/// when the payload carried neither date.
fn issue_transition(
    state: &str,
    opened_at: Option<i64>,
    closed_at: Option<i64>,
    now_secs: i64,
) -> Option<String> {
    if state == "closed"
        && let Some(closed_at) = closed_at
    {
        return Some(format!("closed {}", relative_age(now_secs, closed_at)));
    }
    opened_at.map(|opened_at| format!("opened {}", relative_age(now_secs, opened_at)))
}

fn format_deadline(deadline: u64) -> String {
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let dl_secs = deadline as i64;
    let zone = jiff::tz::TimeZone::system();
    let dl_zoned = jiff::Timestamp::from_second(dl_secs).map(|t| t.to_zoned(zone.clone()));
    let time = dl_zoned
        .as_ref()
        .map(|t| t.strftime("%-I:%M %p").to_string())
        .unwrap_or_default();
    if dl_secs <= now_secs {
        if time.is_empty() {
            "overdue".to_string()
        } else {
            format!("overdue ({time})")
        }
    } else {
        // Calendar days, not 24h periods: Thursday evening to Saturday is
        // "in 2 days", never "tomorrow".
        let days = dl_zoned
            .ok()
            .and_then(|dl| {
                jiff::Timestamp::from_second(now_secs)
                    .ok()
                    .map(|now| now.to_zoned(zone).date())
                    .map(|today| {
                        dl.date()
                            .since(today)
                            .map(|span| span.get_days())
                            .unwrap_or(0)
                    })
            })
            .unwrap_or(0)
            .max(0);
        if days == 0 {
            format!("today, {time}")
        } else if days == 1 {
            format!("tomorrow, {time}")
        } else if days < 7 {
            format!("in {days} days")
        } else {
            format!("in {} weeks", days / 7)
        }
    }
}

impl EventEmitter<TaskDetailsEvent> for TaskDetails {}

/// A small muted chip, used for run metadata (recipe name, round, phase).
fn chip(label: &str) -> impl IntoElement {
    div()
        .text_size(px(10.))
        .px(px(5.))
        .py(px(1.))
        .rounded(px(3.))
        .bg(rgb(0x2a2a2a))
        .text_color(rgb(0xa3a3a3))
        .child(label.to_string())
}

impl TaskDetails {
    // ─── Coding workflow actions ────────────────────────────────────────────

    fn close_coding_notes(&mut self) {
        self.coding_notes_open = false;
        self.coding_notes_step = None;
        self.coding_notes_input = None;
        self._coding_notes_subscription = None;
    }

    fn close_coding_spec(&mut self) {
        self.coding_spec_open = false;
        self.coding_spec_input = None;
        self._coding_spec_subscription = None;
    }

    /// Run a coding action, then reload the run and surface any failure inline.
    /// Every phase action funnels through here so the stepper always reflects
    /// what the engine actually did (or why it refused).
    fn run_coding_action(
        &mut self,
        action: gpui::Task<anyhow::Result<()>>,
        cx: &mut Context<Self>,
    ) {
        let store = self.store.clone();
        let target = self.selected.as_ref().map(|task| task.id);
        // A subtask's Spec block acts on its parent's run, so the refresh has
        // to reload that run rather than the selected subtask's own (absent)
        // one.
        let root = self
            .subtask_parent_run
            .as_ref()
            .and_then(|view| view.run.root_task_id);
        self._coding_fetch = Some(cx.spawn(async move |this, cx| {
            let failure = action.await.err();
            let refused = refused_worktrees(failure.as_ref());
            let blocked = blocked_rebases(failure.as_ref());
            let error = if refused.is_some() || blocked.is_some() {
                None
            } else {
                failure.map(|error| error.to_string())
            };
            let view = match target {
                Some(task_id) => match store.coding_run_for_task(task_id, cx).await {
                    Ok(view) => view,
                    Err(fetch_error) => {
                        tracing::error!("Failed to reload coding run: {fetch_error}");
                        None
                    }
                },
                None => None,
            };
            let subtask_parent_run = match root {
                Some(root) => match store.coding_run_for_task(root, cx).await {
                    Ok(view) => view,
                    Err(fetch_error) => {
                        tracing::error!("Failed to reload the parent run: {fetch_error}");
                        None
                    }
                },
                None => None,
            };
            let reloaded = view.clone().or_else(|| subtask_parent_run.clone());
            let step_ids: Vec<u64> = reloaded
                .as_ref()
                .map(|view| view.steps.iter().map(|step| step.task.id).collect())
                .unwrap_or_default();
            let (step_subtasks, run_worktrees, run_pull_requests) = load_run_extras(
                &store,
                reloaded.as_ref().map(|view| view.run.id),
                step_ids,
                cx,
            )
            .await;
            let subtasks = match root.or(target) {
                Some(id) => match store.run_subtasks(id, cx).await {
                    Ok(subtasks) => subtasks,
                    Err(fetch_error) => {
                        tracing::error!("Failed to reload run subtasks: {fetch_error}");
                        Vec::new()
                    }
                },
                None => Vec::new(),
            };
            this.update(cx, |this, cx| {
                this.coding = view;
                this.coding_subtasks = subtasks;
                this.subtask_parent_run = subtask_parent_run;
                this.step_subtasks = step_subtasks;
                this.run_worktrees = run_worktrees;
                this.run_pull_requests = run_pull_requests;
                this.coding_dirty = refused.unwrap_or_default();
                this.coding_rebase_conflicts = blocked.unwrap_or_default();
                this.coding_error = error;
                this._coding_fetch = None;
                this.coding_rewind_confirm = false;
                this.close_coding_notes();
                this.close_coding_spec();
                this.close_subtask_spec();
                cx.emit(TaskDetailsEvent::CodingChanged);
                cx.notify();
            })
            .ok();
        }));
    }

    /// The layout's report of whether the current phase's agent turn is
    /// running (decision #27): the rewind is blocked until it stops.
    pub fn set_coding_phase_running(&mut self, running: bool, cx: &mut Context<Self>) {
        if self.coding_phase_running != running {
            self.coding_phase_running = running;
            cx.notify();
        }
    }

    /// Ask to rewind the run to its interview. The interview-only state has
    /// nothing to interrupt, so it rewinds directly; once a phase is open a
    /// confirm names what stops (decision #28).
    fn request_reopen_interview(&mut self, root_task_id: u64, cx: &mut Context<Self>) {
        let source = self.coding.as_ref().or(self.subtask_parent_run.as_ref());
        let at_interview = source
            .and_then(|view| current_step(&view.steps))
            .is_some_and(|step| step.node.id == "interview");
        if at_interview {
            self.confirm_reopen_interview(root_task_id, cx);
            return;
        }
        self.coding_rewind_confirm = true;
        cx.notify();
    }

    /// Perform the rewind: a real turn back to the interview, logged as a
    /// rejection so `Round N` advances (decisions #26/#29).
    fn confirm_reopen_interview(&mut self, root_task_id: u64, cx: &mut Context<Self>) {
        self.coding_rewind_confirm = false;
        let action = self.store.reopen_coding_interview(root_task_id, None, cx);
        self.run_coding_action(action, cx);
    }

    fn close_subtask_spec(&mut self) {
        self.subtask_spec_open = false;
        self.subtask_spec_input = None;
        self._subtask_spec_subscription = None;
    }

    /// Open (or close) the subtask's manual spec editor.
    fn open_subtask_spec(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.subtask_spec_open {
            self.close_subtask_spec();
            cx.notify();
            return;
        }
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_placeholder("What should this subtask do? Then Enter", window, cx);
            state
        });
        let subscription = cx.subscribe(&input, |this, _, event, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.commit_subtask_spec(cx);
            }
        });
        self.subtask_spec_open = true;
        self.subtask_spec_input = Some(input);
        self._subtask_spec_subscription = Some(subscription);
        cx.notify();
    }

    /// Save the hand-written subtask spec; it is exactly what the interview
    /// would have stored, so coverage accepts it (§9).
    fn commit_subtask_spec(&mut self, cx: &mut Context<Self>) {
        let Some(task_id) = self.selected.as_ref().map(|task| task.id) else {
            return;
        };
        let spec = self
            .subtask_spec_input
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default()
            .trim()
            .to_string();
        if spec.is_empty() {
            return;
        }
        let action = self.store.write_subtask_spec(task_id, spec, cx);
        self.run_coding_action(action, cx);
    }

    /// Give the subtask its own run (decision #16): the parent keeps counting
    /// it, as covered, and the work moves into the nested run.
    fn promote_subtask(&mut self, sub_task_id: u64, cx: &mut Context<Self>) {
        let store = self.store.clone();
        let action =
            cx.spawn(async move |_, cx| store.promote_subtask(sub_task_id, cx).await.map(|_| ()));
        self.run_coding_action(action, cx);
    }

    /// The workflow's first action: compose the interview prompt into the
    /// agent pane and open the run on this feature task. The prompt is
    /// composed from the task on screen right here on the click — title and
    /// description included — rather than once the run has loaded, so the
    /// click that opens the run is the click that fills the box. It is
    /// inserted, never sent, so the AI session runs nothing until the user
    /// sends it.
    fn start_coding_run(&mut self, task_id: u64, cx: &mut Context<Self>) {
        let Some(task) = self.selected.clone().filter(|task| task.id == task_id) else {
            return;
        };
        self.launch_phase(&task, None, "interview", cx);
        let store = self.store.clone();
        self._coding_fetch = Some(cx.spawn(async move |this, cx| {
            if let Err(error) = store.start_coding_run(task_id, cx).await {
                tracing::error!("Starting the coding run failed: {error}");
                this.update(cx, |this, cx| {
                    if this.selected.as_ref().map(|task| task.id) != Some(task_id) {
                        return;
                    }
                    this.coding_error = Some(error.to_string());
                    this._coding_fetch = None;
                    cx.notify();
                })
                .ok();
                return;
            }
            let view = store.coding_run_for_task(task_id, cx).await.ok().flatten();
            let Some(view) = view else {
                // The run exists but its view did not load: reload the panel
                // rather than compose a prompt against nothing.
                this.update(cx, |this, cx| {
                    this._coding_fetch = None;
                    this.refresh_coding(cx);
                })
                .ok();
                return;
            };
            let step_ids: Vec<u64> = view.steps.iter().map(|step| step.task.id).collect();
            let (step_subtasks, run_worktrees, run_pull_requests) =
                load_run_extras(&store, Some(view.run.id), step_ids, cx).await;
            let subtasks = match store.run_subtasks(task_id, cx).await {
                Ok(subtasks) => subtasks,
                Err(error) => {
                    tracing::error!("Failed to fetch run subtasks: {error}");
                    Vec::new()
                }
            };
            this.update(cx, |this, cx| {
                if this.selected.as_ref().map(|task| task.id) != Some(task_id) {
                    return;
                }
                this.coding = Some(view.clone());
                this.coding_subtasks = subtasks;
                this.step_subtasks = step_subtasks;
                this.run_worktrees = run_worktrees;
                this.run_pull_requests = run_pull_requests;
                this.coding_dirty = Vec::new();
                this.coding_rebase_conflicts = Vec::new();
                this._coding_fetch = None;
                this.coding_error = None;
                this.coding_directory_backed = true;
                // The steps are real rows now: the task list and the run cards
                // reload, and the agent pane follows the run's checkout. The
                // interview prompt is already in the pane: this same click
                // composed it, so nothing is pushed twice here.
                cx.emit(TaskDetailsEvent::CodingChanged);
                cx.notify();
            })
            .ok();
        }));
    }

    fn complete_coding_step(
        &mut self,
        step_id: u64,
        result: serde_json::Value,
        cx: &mut Context<Self>,
    ) {
        let action = self.store.complete_workflow_step(step_id, result, cx);
        self.run_coding_action(action, cx);
    }

    fn approve_coding_spec(&mut self, task_id: u64, cx: &mut Context<Self>) {
        let store = self.store.clone();
        let action =
            cx.spawn(async move |_, cx| store.approve_coding_spec(task_id, cx).await.map(|_| ()));
        self.run_coding_action(action, cx);
    }

    fn merge_coding_run(&mut self, run_id: u64, cx: &mut Context<Self>) {
        let action = self.store.merge_coding_branch(run_id, cx);
        self.run_coding_action(action, cx);
    }

    /// Push the run's branches and open (or adopt) a draft pull request per
    /// repo (§6.5). With `commit_dirty` set the worktrees' uncommitted work is
    /// committed first, which is what the refusal's "Commit and continue"
    /// button asks for (§6.7).
    fn open_pull_request_step(&mut self, run_id: u64, commit_dirty: bool, cx: &mut Context<Self>) {
        let store = self.store.clone();
        let action = cx.spawn(async move |_, cx| {
            store
                .open_pull_requests(run_id, commit_dirty, cx)
                .await
                .map(|_| ())
        });
        self.run_coding_action(action, cx);
    }

    /// Flip one draft pull request to ready for review.
    fn mark_pull_request_ready(&mut self, pull_request_id: u64, cx: &mut Context<Self>) {
        let action = self.store.mark_pull_request_ready(pull_request_id, cx);
        self.run_coding_action(action, cx);
    }

    /// Give up on the run's still-open pull requests so a multi-repo run can
    /// complete (decision 25).
    fn waive_remaining_pull_requests(&mut self, run_id: u64, cx: &mut Context<Self>) {
        let store = self.store.clone();
        let action = cx.spawn(async move |_, cx| {
            store
                .waive_remaining_pull_requests(run_id, cx)
                .await
                .map(|_| ())
        });
        self.run_coding_action(action, cx);
    }

    fn cancel_coding_run(&mut self, run_id: u64, cx: &mut Context<Self>) {
        let action = self.store.cancel_workflow_run(run_id, cx);
        self.run_coding_action(action, cx);
    }

    fn request_sub_task_interview(&mut self, sub_task_id: u64, cx: &mut Context<Self>) {
        let action = self.store.request_sub_task_interview(sub_task_id, cx);
        self.run_coding_action(action, cx);
    }

    /// Open the reject-notes box for the approval step `step_id`.
    fn open_coding_notes(&mut self, step_id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.coding_notes_open && self.coding_notes_step == Some(step_id) {
            self.close_coding_notes();
            cx.notify();
            return;
        }
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_placeholder("What needs to change?", window, cx);
            state
        });
        let subscription = cx.subscribe(&input, |this, _, event, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.commit_coding_reject(cx);
            }
        });
        self.coding_notes_open = true;
        self.coding_notes_step = Some(step_id);
        self.coding_notes_input = Some(input);
        self._coding_notes_subscription = Some(subscription);
        cx.notify();
    }

    /// Reject the gate the notes box belongs to, carrying the notes as the
    /// step result and into the run log.
    fn commit_coding_reject(&mut self, cx: &mut Context<Self>) {
        let Some(step_id) = self.coding_notes_step else {
            return;
        };
        let notes = self
            .coding_notes_input
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default();
        let notes = notes.trim().to_string();
        let result = serde_json::json!({ "approved": false, "notes": notes });
        self.complete_coding_step(step_id, result, cx);
    }

    /// Open the manual-spec box (the fallback when no interview agent is
    /// wired into the pane).
    fn open_coding_spec(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.coding_spec_open {
            self.close_coding_spec();
            cx.notify();
            return;
        }
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_placeholder("Paste or write the spec, then Enter", window, cx);
            state
        });
        let subscription = cx.subscribe(&input, |this, _, event, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.commit_coding_spec(cx);
            }
        });
        self.coding_spec_open = true;
        self.coding_spec_input = Some(input);
        self._coding_spec_subscription = Some(subscription);
        cx.notify();
    }

    /// Save the manual spec and let the engine advance the run to the spec
    /// gate.
    fn commit_coding_spec(&mut self, cx: &mut Context<Self>) {
        let Some(task_id) = self.selected.as_ref().map(|task| task.id) else {
            return;
        };
        let spec = self
            .coding_spec_input
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default()
            .trim()
            .to_string();
        if spec.is_empty() {
            return;
        }
        let action = self.store.save_coding_spec(task_id, spec, cx);
        self.run_coding_action(action, cx);
    }

    /// Compose a phase prompt and hand it to the layout, which inserts it into
    /// the agent pane and switches to it. `view` is the run's state the prompt
    /// draws on (round notes, branch); the interview is also composed before
    /// any run exists, which is the `None` case.
    fn launch_phase(
        &mut self,
        task: &TaskWithMeta,
        view: Option<&RunView>,
        phase: &str,
        cx: &mut Context<Self>,
    ) {
        let notes = view
            .map(|view| run_notes(&view.run.step_results.0))
            .unwrap_or_default();
        let prompt = phase_prompt(
            task,
            &notes,
            view.and_then(|view| view.run.branch.as_deref()),
            phase,
            &self.coding_subtasks,
        );
        cx.emit(TaskDetailsEvent::CodingLaunch {
            phase: phase.to_string(),
            prompt,
            task_id: task.id,
        });
    }

    // ─── Coding workflow rendering ─────────────────────────────────────────

    fn coding_section(
        &mut self,
        task: &TaskWithMeta,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(view) = self.coding.clone() else {
            // Only the feature task (a top-level task) gets a coding run; phase
            // steps and plain sub-tasks have nothing to start here.
            if task.node_id.is_some() || task.parent_id.is_some() || task.done {
                return div().into_any_element();
            }
            // Tasks outside a directory-backed project get no coding workflow
            // at all: there is nowhere to run the spec-implement cycle, so the
            // pane shows nothing rather than a start button. The directory
            // check is async, so while it is pending show nothing too.
            if !self.coding_directory_backed {
                return div().into_any_element();
            }
            // The run fetch is still in flight: a quiet row beats the
            // predicted steps flashing in and out.
            if self._coding_fetch.is_some() {
                return div()
                    .mt_2()
                    .ml_2()
                    .px_2()
                    .py(px(3.))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x737373))
                            .child("Loading the workflow…"),
                    )
                    .into_any_element();
            }
            // No run yet: the phases it would have are already on screen, and
            // the first one's action opens the run. Nothing is created or
            // pushed to the agent until that click.
            let mut predicted = div()
                .id(("coding-section", task.id))
                .v_flex()
                .gap_2()
                .mt_2()
                .child(div().text_xs().text_color(rgb(0xa3a3a3)).child("Workflow"));
            if let Some(error) = self.coding_error.clone() {
                predicted = predicted.child(div().text_xs().text_color(rgb(0xf87171)).child(error));
            }
            return predicted
                .child(self.coding_predicted_steps(task, cx))
                .into_any_element();
        };
        let run_id = view.run.id;
        let task_id = task.id;
        let notes = run_notes(&view.run.step_results.0);
        let round = round_number(&notes);
        let current = current_step(&view.steps).cloned();
        let mut section = div()
            .id(("coding-section", task_id))
            .v_flex()
            .gap_2()
            .mt_2();

        // The steps first: they are the run, and the next one carries its
        // action on its own row. The section is the run's Workflow — steps are
        // never subtasks (decisions #4/#25).
        section = section
            .child(div().text_xs().text_color(rgb(0xa3a3a3)).child("Workflow"))
            .child(self.coding_steps(task, &view, window, cx));

        let mut meta = div().h_flex().items_center().gap_2().flex_wrap();
        meta = meta.child(chip(&format!("Round {round}")));
        if let Some((clause, uncovered)) = coverage_clause(&self.coding_subtasks) {
            meta = meta.child(
                div()
                    .text_xs()
                    .text_color(rgb(if uncovered { 0xfbbf24 } else { 0xa3a3a3 }))
                    .child(clause),
            );
        }
        match view.run.branch.clone() {
            Some(branch) => {
                let status = view.run.branch_status.clone().unwrap_or_default();
                let detail = match view.run.base_branch.clone() {
                    Some(base) if !base.is_empty() => format!("{status} · from {base}"),
                    _ => status,
                };
                meta = meta
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0xa3a3a3))
                            .child(format!("branch {branch}")),
                    )
                    .child(chip(&detail));
            }
            None => {
                if view.run.status != "active" {
                    meta = meta.child(chip(&view.run.status));
                }
            }
        }
        if view.run.status == "active" {
            meta = meta.child(
                Button::new(format!("coding-cancel-{run_id}"))
                    .ghost()
                    .compact()
                    .label("Cancel run")
                    .tooltip("Cancel the run; its branch stays for cleanup")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.cancel_coding_run(run_id, cx);
                    })),
            );
        }
        section = section.child(meta);
        section =
            section.child(self.coding_secondary_actions(task, &view, current.as_ref(), window, cx));

        if let Some(error) = self.coding_error.clone() {
            section = section.child(div().text_xs().text_color(rgb(0xf87171)).child(error));
        }
        section = section.child(self.coding_round_log(&notes));
        section = section.child(self.coding_spec_artifact(task, &view, cx));
        section.into_any_element()
    }

    /// The phases a run would have, before it exists: one predicted row per
    /// coding phase, in run order, with the first phase's action on its own row.
    /// The rows read like the steps they stand in for, so the click that opens
    /// the run does not move anything.
    fn coding_predicted_steps(
        &mut self,
        task: &TaskWithMeta,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let task_id = task.id;
        static EDGES: LazyLock<Vec<RecipeEdge>> = LazyLock::new(|| {
            coding_recipes()
                .into_iter()
                .find(|(slug, _)| *slug == "coding-task")
                .and_then(|(_, recipe)| match parse_recipe(&recipe) {
                    Ok(recipe) => Some(recipe.edges),
                    Err(error) => {
                        tracing::error!(%error, "Failed to read the built-in coding workflow");
                        None
                    }
                })
                .unwrap_or_default()
        });
        let graph = StepGraph::new(&CODING_PHASES, &EDGES);
        let rows: Vec<AnyElement> = CODING_PHASES
            .iter()
            .enumerate()
            .map(|(index, phase)| {
                // The first phase is the one the run opens on, so it carries the
                // action and the active tone; the rest stay pending previews
                // until the phase before them completes.
                let starts = index == 0;
                let title = match *phase {
                    // The shortened form its real step row shows
                    // (`step_row_title`), so the row survives the click as it is.
                    "interview" => "Interview & spec",
                    other => phase_roadmap_title(other),
                };
                let mut row = div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py(px(3.))
                    .rounded_md()
                    .when(starts, |this| this.bg(rgb(PANEL_HOVER)))
                    .child(graph.anchor(index, if starts { rgb(0xd4d4d4) } else { rgb(0x737373) }))
                    .child(
                        div()
                            .text_xs()
                            .text_color(if starts { rgb(0xd4d4d4) } else { rgb(0x4f4f4f) })
                            .child(if starts { "◐" } else { "☐" }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .text_color(if starts { rgb(0xe5e5e5) } else { rgb(0x7a7a7a) })
                            .child(title),
                    );
                if starts {
                    row = row.child(
                        Button::new(format!("coding-start-{task_id}"))
                            .compact()
                            .with_size(gpui_component::Size::Small)
                            .border_1()
                            .border_color(rgb(HAIRLINE))
                            .label("Start")
                            .tooltip(
                                "Open the run and compose the interview prompt in the agent pane",
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.start_coding_run(task_id, cx);
                            })),
                    );
                }
                row.into_any_element()
            })
            .collect();
        graph.render(rows).into_any_element()
    }

    /// The run's phase steps, rendered as the sub-tasks they are: one row per
    /// phase in run order, the next pending one highlighted with the action
    /// that moves it, and the model's sub-tasks of that step nested below it.
    fn coding_steps(
        &mut self,
        task: &TaskWithMeta,
        view: &RunView,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let current_id = current_step(&view.steps).map(|step| step.task.id);
        let present: std::collections::HashSet<&str> = view
            .steps
            .iter()
            .map(|step| step.node.id.as_str())
            .collect();
        let pending: Vec<_> = view
            .recipe
            .nodes
            .iter()
            .filter(|node| {
                node.phase.is_some()
                    && node.role.as_deref() != Some("subtask")
                    && !present.contains(node.id.as_str())
            })
            .collect();
        let node_ids: Vec<_> = view
            .steps
            .iter()
            .map(|step| step.node.id.as_str())
            .chain(pending.iter().map(|node| node.id.as_str()))
            .collect();
        let graph = StepGraph::new(&node_ids, &view.recipe.edges);
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, step) in view.steps.iter().enumerate() {
            let step_id = step.task.id;
            let done = step.task.done;
            let is_current = Some(step_id) == current_id;
            let (glyph, color) = match phase_state(&view.steps, &step.node.id) {
                PhaseState::Done => ("☑", rgb(0x6b6b6b)),
                PhaseState::Active => ("◐", rgb(0xd4d4d4)),
                PhaseState::Pending => ("☐", rgb(0x737373)),
            };
            let mut row = div()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2()
                .py(px(3.))
                .rounded_md()
                .when(is_current, |this| this.bg(rgb(PANEL_HOVER)))
                .child(graph.anchor(index, color))
                .child(div().text_xs().text_color(color).child(glyph))
                .child(
                    div()
                        .id(("coding-step", step_id))
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .text_color(if done { rgb(0x666666) } else { rgb(0xe5e5e5) })
                        .child(step_row_title(step))
                        .on_click(cx.listener(move |_this, _, _, cx| {
                            cx.emit(TaskDetailsEvent::SelectTask { task_id: step_id });
                        })),
                );
            // Skipping the agent is the alternative to starting the interview,
            // so that affordance sits on the interview step's own row, with the
            // forward action closing the row as its CTA.
            if !done && step.node.id == "interview" {
                row = row.child(
                    Button::new(format!("coding-manual-spec-{step_id}"))
                        .secondary()
                        .compact()
                        .with_size(gpui_component::Size::Small)
                        .text_color(rgb(0xa3a3a3))
                        .label("Write manually")
                        .tooltip("Skip the agent and write the spec yourself")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_coding_spec(window, cx);
                        })),
                );
            }
            if done {
                row = row.child(div().text_xs().text_color(rgb(0x737373)).child("done"));
            } else if is_current && self.coding_phase_running {
                // The phase's agent turn is running: the row carries Stop, and
                // stopping is what unblocks the rewind (decision #27).
                row = row
                    .child(div().text_xs().text_color(rgb(0xd4d4d4)).child("running"))
                    .child(
                        Button::new(format!("coding-stop-{step_id}"))
                            .compact()
                            .with_size(gpui_component::Size::Small)
                            .label("Stop")
                            .tooltip("Stop this phase's agent turn; the branch keeps what it wrote")
                            .on_click(cx.listener(|_this, _, _, cx| {
                                cx.emit(TaskDetailsEvent::CodingStopPhase);
                            })),
                    );
            } else if is_current
                && let Some(action) = self.coding_primary_action(task, view, step, cx)
            {
                row = row.child(action);
            }
            rows.push(row.into_any_element());

            // The PR step's sub-items: one row per pull request the run opened
            // (decision 25).
            if step.node.id == "merge" && !self.run_pull_requests.is_empty() {
                rows.push(
                    div()
                        .pl(graph.width + px(8.))
                        .child(self.pull_request_rows(view.run.id, cx))
                        .into_any_element(),
                );
            }

            // The model can split a step further: those sub-tasks hang off the
            // step, so they nest under its row.
            if let Some(children) = self.step_subtasks.get(&step_id).cloned() {
                rows.push(
                    div()
                        .pl(graph.width + px(8.))
                        .child(self.coding_step_children(&children, cx))
                        .into_any_element(),
                );
            }
        }
        // The run's later phases do not exist as steps yet (they materialize
        // only when the previous one completes), so preview them as disabled
        // rows to show where the run is going.
        let pull_request_step = acts_as_pull_request_step(&self.run_worktrees, view.run.id);
        for (index, node) in pending.into_iter().enumerate() {
            // The preview says what the step will actually do: a run with a
            // GitHub remote opens a pull request instead of merging (§6.5).
            let title = match node.phase.as_deref() {
                Some("merge") if pull_request_step => "Open the pull request",
                Some(phase) if phase == node.id && CODING_PHASES.contains(&phase) => {
                    phase_roadmap_title(phase)
                }
                _ => &node.title,
            };
            rows.push(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py(px(3.))
                    .rounded_md()
                    .child(graph.anchor(view.steps.len() + index, rgb(0x737373)))
                    .child(div().text_xs().text_color(rgb(0x4f4f4f)).child("☐"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .text_color(rgb(0x7a7a7a))
                            .child(title.to_owned()),
                    )
                    .into_any_element(),
            );
        }
        graph.render(rows).into_any_element()
    }

    /// The run's open subtasks, with their titles: the merge gate lists them
    /// and the waiver is the way past it (decision #19). A subtask promoted to
    /// its own run stays open until that run finishes and marks it done
    /// (decision #32).
    fn open_coding_subtasks(&self) -> Vec<(u64, String)> {
        self.coding_subtasks
            .iter()
            .filter(|task| !task.done)
            .map(|task| (task.id, task.title.clone()))
            .collect()
    }

    /// Whether the merge step acts as the PR step for this run: one of its
    /// worktrees pushes to a github.com remote (§6.5). Remotes on other hosts
    /// never count, so a project with only a GitLab remote keeps the local
    /// merge (decisions 17 and 35).
    fn pull_request_step(&self, run_id: u64) -> bool {
        acts_as_pull_request_step(&self.run_worktrees, run_id)
    }

    /// The PR step's sub-items: one indented row per pull request the run
    /// opened, with its state, a link, and the draft → ready action (§6.5).
    fn pull_request_rows(&self, run_id: u64, cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<AnyElement> = self
            .run_pull_requests
            .iter()
            .filter(|pull_request| pull_request.run_id == run_id)
            .map(|pull_request| {
                let id = pull_request.id;
                let merged = pull_request.state == "merged";
                let draft = pull_request.draft && pull_request.state == "open";
                let mut row = div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py(px(2.))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(if merged { 0x6b6b6b } else { 0xd4d4d4 }))
                            .child(if merged { "☑" } else { "◐" }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .text_color(rgb(if merged { 0x666666 } else { 0xe5e5e5 }))
                            .child(format!(
                                "{}/{}#{}",
                                pull_request.owner, pull_request.repo, pull_request.number
                            )),
                    )
                    .child(chip(&pull_request.state));
                if draft {
                    row = row.child(chip("draft"));
                }
                let url = pull_request.url.clone();
                row = row.child(
                    Button::new(format!("coding-pr-open-{id}"))
                        .ghost()
                        .compact()
                        .label("Open")
                        .tooltip("Open this pull request on GitHub")
                        .on_click(move |_, _, _| crate::todoist_auth::open_browser(&url)),
                );
                if draft {
                    row = row.child(
                        Button::new(format!("coding-pr-ready-{id}"))
                            .ghost()
                            .compact()
                            .label("Mark ready")
                            .tooltip("Take this draft pull request out of draft")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.mark_pull_request_ready(id, cx);
                            })),
                    );
                }
                row.into_any_element()
            })
            .collect();
        div()
            .v_flex()
            .gap_1()
            .pl_4()
            .children(rows)
            .into_any_element()
    }

    /// The model's sub-tasks of one phase step, indented under its row.
    fn coding_step_children(
        &mut self,
        children: &[TaskWithMeta],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rows: Vec<AnyElement> = children
            .iter()
            .map(|child| {
                let child_id = child.id;
                let nested = child.workflow_run_id.is_some();
                let mut row = div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x8a8a8a))
                            .child(if child.done { "☑" } else { "☐" }),
                    )
                    .child(
                        div()
                            .id(("coding-step-child", child_id))
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .text_color(if child.done {
                                rgb(0x666666)
                            } else {
                                rgb(0xd4d4d4)
                            })
                            .child(child.title.clone())
                            .on_click(cx.listener(move |_this, _, _, cx| {
                                cx.emit(TaskDetailsEvent::SelectTask { task_id: child_id });
                            })),
                    );
                if nested {
                    row = row.child(chip("nested run"));
                } else if !child.done {
                    row = row.child(
                        Button::new(format!("coding-child-interview-{child_id}"))
                            .ghost()
                            .compact()
                            .label("Interview")
                            .tooltip("Start a sub-task interview run")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.request_sub_task_interview(child_id, cx);
                            })),
                    );
                }
                row.into_any_element()
            })
            .collect();
        div()
            .v_flex()
            .gap_1()
            .pl_4()
            .children(rows)
            .into_any_element()
    }

    /// The forward action for the current step, sitting on its row: the
    /// phase's start (compose its prompt) or the gate's approve/merge.
    fn coding_primary_action(
        &mut self,
        task: &TaskWithMeta,
        view: &RunView,
        step: &RunStepView,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let task_id = task.id;
        let step_id = step.task.id;
        let run_id = view.run.id;
        let node_id = step.node.id.clone();
        // A run whose repo has a github.com remote opens a pull request; the
        // local merge survives only where no such remote exists (decisions 17
        // and 35).
        let pull_request = self.pull_request_step(run_id);
        // The merge step refuses while subtasks are still open; the waiver in
        // the secondary row is the way past it (decision #19).
        if node_id == "merge" && !self.open_coding_subtasks().is_empty() {
            return None;
        }
        let label = match node_id.as_str() {
            "interview" => "Start",
            "spec" => "Approve spec",
            "implement" => "Start implementation",
            "review" => "Approve review",
            "merge" if pull_request => "Open pull request",
            "merge" => "Merge branch",
            _ => return None,
        };
        let tooltip = match node_id.as_str() {
            "interview" | "implement" => "Compose this phase's prompt in the agent pane",
            "spec" => "Cut the feature branch and start implementation",
            "review" => "Accept the implementation and queue the merge",
            "merge" if pull_request => "Push each branch and open a draft pull request per repo",
            _ => "Merge the feature branch into its base branch",
        };
        let task_for_prompt = task.clone();
        let view_for_prompt = view.clone();
        Some(
            // The row's CTA: the phase action keeps its own weight, with the
            // app's hairline border so it sits in the row like its neighbours.
            Button::new(format!("coding-primary-{step_id}"))
                .compact()
                .with_size(gpui_component::Size::Small)
                .border_1()
                .border_color(rgb(HAIRLINE))
                .label(label)
                .tooltip(tooltip)
                .on_click(cx.listener(move |this, _, _, cx| match node_id.as_str() {
                    "interview" => {
                        this.launch_phase(&task_for_prompt, Some(&view_for_prompt), "interview", cx)
                    }
                    "implement" => {
                        this.launch_phase(&task_for_prompt, Some(&view_for_prompt), "implement", cx)
                    }
                    "spec" => this.approve_coding_spec(task_id, cx),
                    "review" => this.complete_coding_step(
                        step_id,
                        serde_json::json!({ "approved": true }),
                        cx,
                    ),
                    "merge" if this.pull_request_step(run_id) => {
                        this.open_pull_request_step(run_id, false, cx)
                    }
                    "merge" => this.merge_coding_run(run_id, cx),
                    _ => {}
                }))
                .into_any_element(),
        )
    }

    /// The current step's secondary actions, below the step list, plus the
    /// reject and manual-spec boxes when they are open. The forward action
    /// sits on the step's own row instead.
    fn coding_secondary_actions(
        &mut self,
        task: &TaskWithMeta,
        view: &RunView,
        current: Option<&RunStepView>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let task_id = task.id;
        let mut actions = div().h_flex().items_center().gap_2().flex_wrap();
        match current.map(|step| step.node.id.as_str()) {
            Some("spec") => {
                let step_id = current.map(|step| step.task.id).unwrap_or_default();
                actions = actions.child(
                    Button::new(format!("coding-reject-spec-{task_id}"))
                        .ghost()
                        .compact()
                        .label("Reject…")
                        .tooltip("Send the run back to the interview with notes")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_coding_notes(step_id, window, cx);
                        })),
                );
            }
            Some("implement") => {
                let step_id = current.map(|step| step.task.id).unwrap_or_default();
                actions = actions.child(
                    Button::new(format!("coding-implement-done-{task_id}"))
                        .ghost()
                        .compact()
                        .label("Mark implemented")
                        .tooltip("Confirm the work is done and move to review")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.complete_coding_step(step_id, serde_json::json!({}), cx);
                        })),
                );
            }
            Some("merge") => {
                let step_id = current.map(|step| step.task.id).unwrap_or_default();
                let run_id = view.run.id;
                // The merge/PR action refuses while subtasks are still open:
                // name them and offer the waiver (decision #19). Unspecced
                // subtasks are a warning elsewhere, never a block (decision
                // #12), so only the open ones appear here.
                let open_subtasks = self.open_coding_subtasks();
                if !open_subtasks.is_empty() {
                    let listing: Vec<String> = open_subtasks
                        .iter()
                        .map(|(id, title)| format!("#{id} {title}"))
                        .collect();
                    // Unspecced subtasks are named as a warning in the same
                    // line but never block (decisions #12/#19).
                    let unspecced = self
                        .coding_subtasks
                        .iter()
                        .filter(|subtask| subtask_coverage(subtask) == SubtaskCoverage::Unspecced)
                        .count();
                    let warning = if unspecced == 0 {
                        String::new()
                    } else {
                        format!(" {unspecced} of them have no spec yet.")
                    };
                    actions = actions
                        .child(div().v_flex().gap_1().w_full().child(
                            div().text_xs().text_color(rgb(0xfbbf24)).child(format!(
                                "{} open subtasks — close them or waive: {}.{warning}",
                                open_subtasks.len(),
                                listing.join(", ")
                            )),
                        ))
                        .child(
                            Button::new(format!("coding-merge-waive-{step_id}"))
                                .compact()
                                .label("Waive the open subtasks")
                                .tooltip("Complete the run with the subtasks still open")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if this.pull_request_step(run_id) {
                                        this.open_pull_request_step(run_id, false, cx);
                                    } else {
                                        this.merge_coding_run(run_id, cx);
                                    }
                                })),
                        );
                }
                // The PR step refused over uncommitted work: list it and offer
                // to commit and continue (§6.7).
                if open_subtasks.is_empty() && !self.coding_dirty.is_empty() {
                    let mut block =
                        div()
                            .v_flex()
                            .gap_1()
                            .w_full()
                            .child(div().text_xs().text_color(rgb(0xfbbf24)).child(
                            "Commit the work in the run's worktrees before opening a pull request:",
                        ));
                    for (path, changed) in &self.coding_dirty {
                        block = block.child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x737373))
                                .child(format!("{path} — {}", changed.join(", "))),
                        );
                    }
                    actions = actions.child(block).child(
                        Button::new(format!("coding-pr-commit-{step_id}"))
                            .compact()
                            .label("Commit and continue")
                            .tooltip("Stage and commit everything, then open the pull requests")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_pull_request_step(run_id, true, cx);
                            })),
                    );
                }
                // The branch could not be brought up to date with its base:
                // name the clash, and leave settling it to the checkout the
                // agent pane is already pointed at.
                if open_subtasks.is_empty() && !self.coding_rebase_conflicts.is_empty() {
                    let mut block = div().v_flex().gap_1().w_full().child(
                        div().text_xs().text_color(rgb(0xfbbf24)).child(
                            "Resolve the branch's clash with its base in the agent pane, \
                             then open the pull request again:",
                        ),
                    );
                    for conflict in &self.coding_rebase_conflicts {
                        let clashed = if conflict.paths.is_empty() {
                            conflict.reason.clone()
                        } else {
                            conflict.paths.join(", ")
                        };
                        block =
                            block.child(div().text_xs().text_color(rgb(0x737373)).child(format!(
                                "{} onto {} — {clashed}",
                                conflict.worktree_path, conflict.base_branch
                            )));
                    }
                    actions = actions.child(block);
                }
                // A multi-repo run can give up on the repos still pending, so
                // one unwanted repo does not hold the run open (decision 25).
                let open = self
                    .run_pull_requests
                    .iter()
                    .filter(|pull_request| {
                        pull_request.run_id == run_id && pull_request.state == "open"
                    })
                    .count();
                if open_subtasks.is_empty() && open > 0 {
                    actions = actions.child(
                        Button::new(format!("coding-pr-waive-{step_id}"))
                            .ghost()
                            .compact()
                            .label("Waive the rest")
                            .tooltip("Give up on the pull requests still open and complete the run")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.waive_remaining_pull_requests(run_id, cx);
                            })),
                    );
                }
            }
            Some("review") => {
                let step_id = current.map(|step| step.task.id).unwrap_or_default();
                let task_for_prompt = task.clone();
                let view_for_prompt = view.clone();
                actions = actions
                    .child(
                        Button::new(format!("coding-review-brief-{task_id}"))
                            .ghost()
                            .compact()
                            .label("Ask for a summary")
                            .tooltip("Compose a summary request in the agent pane")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.launch_phase(
                                    &task_for_prompt,
                                    Some(&view_for_prompt),
                                    "review",
                                    cx,
                                );
                            })),
                    )
                    .child(
                        Button::new(format!("coding-review-reject-{task_id}"))
                            .ghost()
                            .compact()
                            .label("Reject…")
                            .tooltip("Send the run back to the interview with notes")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_coding_notes(step_id, window, cx);
                            })),
                    );
            }
            _ => {}
        }

        if self.coding_notes_open
            && let Some(input) = self.coding_notes_input.clone()
        {
            actions = actions.child(
                div()
                    .v_flex()
                    .gap_1()
                    .w_full()
                    .child(field_label("Why is this being sent back?"))
                    .child(
                        Input::new(&input)
                            .small()
                            .appearance(false)
                            .bg(rgb(APP_BG))
                            .border_1()
                            .border_color(rgb(HAIRLINE))
                            .rounded_md(),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .child(
                                Button::new(format!("coding-notes-cancel-{task_id}"))
                                    .ghost()
                                    .compact()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_coding_notes();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(format!("coding-notes-send-{task_id}"))
                                    .compact()
                                    .label("Reject with notes")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.commit_coding_reject(cx);
                                    })),
                            ),
                    ),
            );
        }
        if self.coding_spec_open
            && let Some(input) = self.coding_spec_input.clone()
        {
            actions = actions.child(
                div()
                    .v_flex()
                    .gap_1()
                    .w_full()
                    .child(field_label("Spec"))
                    .child(
                        Input::new(&input)
                            .small()
                            .appearance(false)
                            .bg(rgb(APP_BG))
                            .border_1()
                            .border_color(rgb(HAIRLINE))
                            .rounded_md(),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .child(
                                Button::new(format!("coding-spec-cancel-{task_id}"))
                                    .ghost()
                                    .compact()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_coding_spec();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(format!("coding-spec-save-{task_id}"))
                                    .compact()
                                    .label("Save spec")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.commit_coding_spec(cx);
                                    })),
                            ),
                    ),
            );
        }
        actions.into_any_element()
    }

    fn coding_round_log(&self, log: &[RunNote]) -> AnyElement {
        let notes = notes_by_round(log);
        if notes.is_empty() {
            return div().into_any_element();
        }
        let rounds = notes.iter().map(|(round, _)| *round).max().unwrap_or(1);
        let rows: Vec<AnyElement> = notes
            .iter()
            .map(|(round, note)| {
                let when = jiff::Timestamp::from_second(note.at as i64)
                    .map(|at| at.to_zoned(jiff::tz::TimeZone::system()))
                    .map(|at| at.strftime("%b %-d %-I:%M%p").to_string())
                    .unwrap_or_default();
                div()
                    .h_flex()
                    .items_start()
                    .gap_2()
                    .child(chip(&format!("Round {round}")))
                    .child(chip(&note.kind))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(rgb(0xa3a3a3))
                            .child(format!("{} · {when}", note.body)),
                    )
                    .into_any_element()
            })
            .collect();
        div()
            .v_flex()
            .gap_1()
            .child(field_label(&format!("Round log ({rounds} cycles)")))
            .children(rows)
            .into_any_element()
    }

    fn coding_spec_artifact(
        &self,
        task: &TaskWithMeta,
        view: &RunView,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(spec) = task.spec.clone().filter(|spec| !spec.is_empty()) else {
            return div().into_any_element();
        };
        let lines = spec.lines().count();
        let mut block = div()
            .v_flex()
            .gap_1()
            .child(
                div().h_flex().items_center().gap_2().child(
                    div()
                        .id("coding-spec-toggle")
                        .text_xs()
                        .text_color(rgb(0xa3a3a3))
                        .cursor_pointer()
                        .child(format!(
                            "{} Spec ({lines} lines)",
                            if self.coding_spec_expanded {
                                "▾"
                            } else {
                                "▸"
                            }
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.coding_spec_expanded = !this.coding_spec_expanded;
                            cx.notify();
                        })),
                ),
            )
            .when(self.coding_spec_expanded, |this| {
                this.child(
                    div()
                        .max_h(px(240.))
                        .overflow_y_scrollbar()
                        .p_2()
                        .rounded_md()
                        .bg(rgb(APP_BG))
                        .text_xs()
                        .text_color(rgb(0xd4d4d4))
                        .child(spec.clone()),
                )
            });
        // Then one collapsible row per subtask that holds its own spec
        // (decision #21): the umbrella stays first, the per-subtask specs nest
        // below it, labelled with the subtask's title and line count.
        let subtask_specs: Vec<(u64, String, String, usize)> = self
            .coding_subtasks
            .iter()
            .filter_map(|subtask| {
                let spec = subtask
                    .spec
                    .clone()
                    .filter(|spec| !spec.trim().is_empty())?;
                let lines = spec.lines().count();
                Some((subtask.id, subtask.title.clone(), spec, lines))
            })
            .collect();
        if !subtask_specs.is_empty() {
            let rows: Vec<AnyElement> = subtask_specs
                .into_iter()
                .map(|(subtask_id, title, subtask_spec, lines)| {
                    let expanded = self.coding_subtask_spec_expanded == Some(subtask_id);
                    div()
                        .v_flex()
                        .gap_1()
                        .pl_4()
                        .child(
                            div()
                                .id(("coding-subtask-spec-toggle", subtask_id))
                                .text_xs()
                                .text_color(rgb(0xa3a3a3))
                                .cursor_pointer()
                                .child(format!(
                                    "{} {title} ({lines} lines)",
                                    if expanded { "▾" } else { "▸" }
                                ))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.coding_subtask_spec_expanded =
                                        if this.coding_subtask_spec_expanded == Some(subtask_id) {
                                            None
                                        } else {
                                            Some(subtask_id)
                                        };
                                    cx.notify();
                                })),
                        )
                        .when(expanded, |this| {
                            this.child(
                                div()
                                    .max_h(px(200.))
                                    .overflow_y_scrollbar()
                                    .p_2()
                                    .rounded_md()
                                    .bg(rgb(APP_BG))
                                    .text_xs()
                                    .text_color(rgb(0xd4d4d4))
                                    .child(subtask_spec.clone()),
                            )
                        })
                        .into_any_element()
                })
                .collect();
            block = block.child(div().v_flex().gap_1().children(rows));
        }
        // Keep the run in the signature: the artifact is part of the run, and
        // callers pass it so the render order matches the other sections.
        let _ = view;
        block = block.w_full();
        block.into_any_element()
    }

    /// A real subtask's own Spec block (decision #22): how its coverage stands
    /// and the four ways to fix it. Rendered only for a non-step subtask of a
    /// feature task that has a run; a step stays invisible here by construction
    /// (decision #31).
    fn subtask_spec_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(task) = self.selected.clone() else {
            return div().into_any_element();
        };
        if task.parent_id.is_none() || task.role.as_deref() == Some("step") {
            return div().into_any_element();
        }
        let Some(parent_run) = self.subtask_parent_run.clone() else {
            return div().into_any_element();
        };
        let Some(root_task_id) = parent_run.run.root_task_id else {
            return div().into_any_element();
        };
        let task_id = task.id;
        let promoted = task.workflow_run_id.is_some();
        let (state, uncovered) = if promoted {
            ("Covered by its own run".to_string(), false)
        } else if let Some(spec) = task.spec.as_deref().filter(|spec| !spec.trim().is_empty()) {
            (format!("Specced · {} lines", spec.lines().count()), false)
        } else if task.spec_covered_at.is_some() {
            ("Covered by the feature spec".to_string(), false)
        } else {
            ("No spec yet".to_string(), true)
        };
        let mut block = div().v_flex().gap_1().child(field_label("Spec")).child(
            div()
                .text_sm()
                .text_color(rgb(if uncovered { 0xfbbf24 } else { 0xa3a3a3 }))
                .child(state),
        );
        let run_active = parent_run.run.status == "active";
        let current_phase = current_step(&parent_run.steps)
            .and_then(|step| step.node.phase.clone())
            .unwrap_or_default();
        let mut actions = div().h_flex().items_center().gap_2().flex_wrap();
        if run_active {
            // Available in any phase, but blocked while the phase's turn runs:
            // the tooltip names the Stop control that clears it (decision #27).
            let rewind = Button::new(format!("subtask-rewind-{task_id}"))
                .ghost()
                .compact()
                .label("Reopen the interview");
            actions = actions.child(if self.coding_phase_running {
                rewind.disabled(true).tooltip(if current_phase.is_empty() {
                    "Stop the running phase first".to_string()
                } else {
                    format!("Stop the {current_phase} phase first")
                })
            } else {
                rewind
                    .tooltip("Rewind the run to the interview and start a new round")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_reopen_interview(root_task_id, cx);
                    }))
            });
        }
        if !promoted {
            actions = actions.child(
                Button::new(format!("subtask-interview-{task_id}"))
                    .ghost()
                    .compact()
                    .label("Start a sub-interview")
                    .tooltip("Interview just this subtask and save its own spec")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_sub_task_interview(task_id, cx);
                    })),
            );
        }
        actions = actions.child(
            Button::new(format!("subtask-spec-{task_id}"))
                .ghost()
                .compact()
                .label("Write the spec")
                .tooltip("Write this subtask's spec yourself, no agent involved")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_subtask_spec(window, cx);
                })),
        );
        if !promoted {
            actions = actions.child(
                Button::new(format!("subtask-promote-{task_id}"))
                    .ghost()
                    .compact()
                    .label("Give it its own run")
                    .tooltip("Start a full coding run rooted at this subtask")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.promote_subtask(task_id, cx);
                    })),
            );
        }
        block = block.child(actions);
        if self.subtask_spec_open
            && let Some(input) = self.subtask_spec_input.clone()
        {
            block = block.child(
                div()
                    .v_flex()
                    .gap_1()
                    .w_full()
                    .child(
                        Input::new(&input)
                            .small()
                            .appearance(false)
                            .bg(rgb(APP_BG))
                            .border_1()
                            .border_color(rgb(HAIRLINE))
                            .rounded_md(),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .child(
                                Button::new(format!("subtask-spec-cancel-{task_id}"))
                                    .ghost()
                                    .compact()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_subtask_spec();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(format!("subtask-spec-save-{task_id}"))
                                    .compact()
                                    .label("Save spec")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.commit_subtask_spec(cx);
                                    })),
                            ),
                    ),
            );
        }
        if self.coding_rewind_confirm {
            let what = if current_phase.is_empty() {
                "the open phase".to_string()
            } else {
                format!("the {current_phase} phase")
            };
            block = block.child(
                div()
                    .v_flex()
                    .gap_1()
                    .w_full()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0xfbbf24))
                            .child(format!(
                                "Reopen the interview? This stops {what} and starts a new round. Commits stay on the branch."
                            )),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .child(
                                Button::new(format!("subtask-rewind-cancel-{task_id}"))
                                    .ghost()
                                    .compact()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.coding_rewind_confirm = false;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(format!("subtask-rewind-confirm-{task_id}"))
                                    .compact()
                                    .label("Reopen the interview")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.confirm_reopen_interview(root_task_id, cx);
                                    })),
                            ),
                    ),
            );
        }
        let _ = window;
        block.into_any_element()
    }

    /// The GitHub source of an issue-backed task: where it came from, the
    /// metadata GitHub owns (read-only here), and the one-way imported
    /// comments (spec §5.8). `None` for purely local tasks, so a task with no
    /// issue pays nothing for the section.
    fn github_row(&self, task: &TaskWithMeta, cx: &mut Context<Self>) -> Option<AnyElement> {
        let issue = self.issue.as_ref()?;
        // One row for everything GitHub owns: the reference, the state and
        // metadata, the link out, and the comment count. It sits directly
        // under the title, so the issue context is the first thing read rather
        // than a card further down the panel (§5.2).
        let comment_count = task
            .comments
            .as_ref()
            .map(|comments| comments.0.len())
            .unwrap_or(0);
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let transition = issue_transition(
            &issue.state.remote.state,
            issue.state.created_at,
            issue.state.closed_at,
            now_secs,
        );
        let mut row = div()
            .id("github-row")
            .h_flex()
            .items_center()
            .flex_wrap()
            .gap_2()
            .child(
                // The mark stands in for the word, in the same muted gray, so
                // the row starts on the reference itself.
                gpui_component::Icon::new(gpui_component_assets::IconName::Github)
                    .with_size(gpui_component::Size::XSmall)
                    .text_color(rgb(0x737373)),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(0xa3a3a3))
                    .child(issue.issue.repo.clone()),
            )
            .child(
                // GitHub's own header, so the row reads the way the issue does:
                // `#3 · nmrshll opened 3h ago`.
                div()
                    .h_flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(0x737373))
                            .child(format!("#{}", issue.issue.number)),
                    )
                    .when_some(issue.state.author.clone(), |this, author| {
                        this.child(div().text_sm().text_color(rgb(0x4f4f4f)).child("·"))
                            .child(div().text_sm().text_color(rgb(0xa3a3a3)).child(author))
                    })
                    .when_some(transition, |this, transition| {
                        this.child(div().text_sm().text_color(rgb(0x737373)).child(transition))
                    }),
            );
        if issue.state.tombstoned {
            row = row.child(metadata_chip(
                issue
                    .state
                    .tombstone_reason
                    .clone()
                    .unwrap_or_else(|| "Unavailable on GitHub".to_string()),
                0x737373,
            ));
        } else {
            row = row.child(metadata_chip(
                if issue.state.remote.state == "closed" {
                    "closed".to_string()
                } else {
                    "open".to_string()
                },
                0x737373,
            ));
        }
        for assignee in &issue.state.assignees {
            row = row.child(metadata_chip(format!("@{assignee}"), 0xa3a3a3));
        }
        if let Some(milestone) = &issue.state.milestone {
            row = row.child(metadata_chip(format!("milestone {milestone}"), 0xa3a3a3));
        }
        if comment_count > 0 {
            // The comments themselves are one-way imports (§5.2); the count
            // opens them under the row instead of expanding the panel with
            // every reply by default.
            row = row.child(
                div()
                    .id("github-comments-toggle")
                    .text_size(px(10.))
                    .px(px(5.))
                    .py(px(1.))
                    .rounded(px(3.))
                    .bg(rgb(0x2a2a2a))
                    .text_color(rgb(0xa3a3a3))
                    .cursor_pointer()
                    .hover(|this| this.bg(rgb(0x333333)))
                    .child(format!(
                        "{} {comment_count} comment{}",
                        if self.github_comments_expanded {
                            "▾"
                        } else {
                            "▸"
                        },
                        if comment_count == 1 { "" } else { "s" }
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.github_comments_expanded = !this.github_comments_expanded;
                        cx.notify();
                    })),
            );
        }
        if let Some(url) = issue.state.url.clone() {
            // A bare link icon: the issue number beside it already names what
            // opens, so a text label would only repeat the target. Its gray
            // matches the repo name, so the row reads as one reference.
            row = row.child(
                Button::new("github-open")
                    .ghost()
                    .compact()
                    .icon(IconName::ExternalLink)
                    .text_color(rgb(0xa3a3a3))
                    .tooltip("Open on GitHub")
                    .on_click(move |_, _, _| {
                        crate::todoist_auth::open_browser(&url);
                    }),
            );
        }
        Some(row.into_any_element())
    }

    /// The imported comments, shown directly under the GitHub row once its
    /// count is expanded. Bounded and scrollable, so a long thread cannot push
    /// the rest of the panel out of reach.
    fn github_comments(&self, task: &TaskWithMeta) -> Option<AnyElement> {
        if !self.github_comments_expanded {
            return None;
        }
        let comments = task
            .comments
            .as_ref()
            .map(|comments| comments.0.clone())
            .unwrap_or_default();
        if comments.is_empty() {
            return None;
        }
        let rows: Vec<AnyElement> = comments
            .iter()
            .take(20)
            .map(|comment| {
                div()
                    .v_flex()
                    .gap_0p5()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(HAIRLINE))
                    .px_2()
                    .py_1()
                    .child(
                        div().text_size(px(10.)).text_color(rgb(0x737373)).child(
                            comment
                                .author
                                .clone()
                                .unwrap_or_else(|| "someone".to_string()),
                        ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(0xa3a3a3))
                            .child(comment.text.clone()),
                    )
                    .into_any_element()
            })
            .collect();
        Some(
            div()
                .id("github-comments")
                .v_flex()
                .gap_1()
                .ml_2()
                .max_h(px(180.))
                .overflow_y_scrollbar()
                .children(rows)
                .into_any_element(),
        )
    }
}

/// Small read-only pill for the metadata GitHub owns (state, author,
/// assignee, milestone).
fn metadata_chip(label: String, text: u32) -> Div {
    div()
        .px(px(4.))
        .py(px(1.))
        .rounded(px(2.))
        .bg(rgb(0x2a2a2a))
        .text_size(px(10.))
        .text_color(rgb(text))
        .child(label)
}

/// One tag in the details pane's tags row. Directly-assigned tags draw
/// normally; tags that are only inferred (implied through the tag DAG, or
/// inherited from an ancestor task) draw grayed out. The editor never sees
/// the inferred ones — it edits direct tags only.
struct DetailsTagRow {
    label: String,
    is_project: bool,
    is_inferred: bool,
}

/// Direct tags first, then the inferred-only ones (sorted, so the grayed
/// tail does not reshuffle between reloads which return rows unordered).
fn details_tag_rows(
    direct_tags: &[String],
    inferred_tags: &[String],
    project_tags: &std::collections::HashSet<String>,
) -> Vec<DetailsTagRow> {
    let mut rows: Vec<DetailsTagRow> = direct_tags
        .iter()
        .map(|label| DetailsTagRow {
            label: label.clone(),
            is_project: project_tags.contains(label),
            is_inferred: false,
        })
        .collect();
    let mut inferred: Vec<&String> = inferred_tags
        .iter()
        .filter(|label| {
            !direct_tags
                .iter()
                .any(|direct| direct.eq_ignore_ascii_case(label))
        })
        .collect();
    inferred.sort();
    rows.extend(inferred.into_iter().map(|label| DetailsTagRow {
        label: label.clone(),
        is_project: project_tags.contains(label),
        is_inferred: true,
    }));
    rows
}

/// The task as the JSON the header's copy control takes: a title, a
/// description, a spec, and the context the pane puts around them.
///
/// `context.tags` is exactly the chips the pane shows — the direct tags in
/// their own order, then the inferred ones, sorted and never repeated — and
/// `context.folders` names the directory-backed tags among them, the ones
/// whose chip carries the folder icon. A description or spec the task does
/// not have stays a key with `null`: the shape is what a reader or a tool
/// parses, so it does not move with the task's contents.
fn task_json(task: &TaskWithMeta, project_tags: &std::collections::HashSet<String>) -> String {
    let rows = details_tag_rows(&task.direct_tags, &task.inferred_tags, project_tags);
    let tags: Vec<String> = rows.iter().map(|row| row.label.clone()).collect();
    let folders: Vec<String> = rows
        .iter()
        .filter(|row| row.is_project)
        .map(|row| row.label.clone())
        .collect();
    let json = serde_json::json!({
        "title": task.title,
        "description": task.description,
        "spec": task.spec,
        "context": { "tags": tags, "folders": folders },
    });
    match serde_json::to_string_pretty(&json) {
        Ok(pretty) => pretty,
        // A `Value` built from strings cannot fail to serialize; the compact
        // form is the same object, so the copy still says something true.
        Err(error) => {
            tracing::error!("Failed to format the task as JSON: {error}");
            json.to_string()
        }
    }
}

impl Render for TaskDetails {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.selected {
            None => div().flex_1().flex().items_center().justify_center().child(
                div()
                    .text_sm()
                    .text_color(rgb(0x737373))
                    .child("Select a task to see details"),
            ),
            Some(task) => {
                // Owned so the coding section (which needs `&mut self`) does not
                // conflict with the borrow of `self.selected`.
                let task = task.clone();
                let task_id = task.id;
                let done = task.done;
                let store = self.store.clone();
                let entity = cx.entity().clone();
                let blocked = self.computed_blocked();

                // The title renders at `text_xl`, whose default line height is
                // `phi` times the font size. Knowing one line's height up front
                // lets the checkbox sit on the title's first line instead of
                // drifting to the middle of a wrapped title.
                let title_line_height = phi().to_pixels(rems(1.25).into(), window.rem_size());
                let checkbox_top_offset = ((title_line_height - CHECKBOX_SIZE.into()) / 2.)
                    .max(px(0.))
                    + px(CHECKBOX_TOP_NUDGE);

                let mut details = div().v_flex().gap_3();
                let mut header = div().v_flex().gap_1();
                if self.editing_tags {
                    if self.needs_tag_input_clear {
                        self.reset_tag_input(window, cx);
                    }
                    let input = self.tags_input.clone();
                    let query = input
                        .clone()
                        .map(|input| input.read(cx).text().to_string())
                        .unwrap_or_default();
                    let suggestions = self.tag_suggestions_for(&query);
                    if suggestions.is_empty() {
                        self.tag_suggest_cursor = 0;
                    } else if self.tag_suggest_cursor >= suggestions.len() {
                        self.tag_suggest_cursor = suggestions.len() - 1;
                    }
                    let suggest_cursor = self.tag_suggest_cursor;
                    header = header.child(
                        div()
                            .relative()
                            .child(
                                div()
                                    .id(("details-tags-edit", task_id))
                                    .key_context(TAG_EDITOR_CONTEXT)
                                    .on_action(cx.listener(|this, _: &TagConfirmText, _, cx| {
                                        this.on_tag_text_action(cx);
                                    }))
                                    .on_action(cx.listener(|this, _: &TagSuggestPrev, _, cx| {
                                        this.move_tag_suggestion(-1, cx);
                                    }))
                                    .on_action(cx.listener(|this, _: &TagSuggestNext, _, cx| {
                                        this.move_tag_suggestion(1, cx);
                                    }))
                                    .flex_1()
                                    .min_w_0()
                                    .px(px(4.))
                                    .py(px(0.))
                                    .rounded_md()
                                    .border_1()
                                    .border_color(rgb(HAIRLINE))
                                    .bg(rgb(APP_BG))
                                    .when_some(input, |this, input| {
                                        this.h_flex()
                                            .items_center()
                                            .gap_1()
                                            .children(self.tag_draft.iter().enumerate().map(
                                                |(idx, tag)| {
                                                    let is_project =
                                                        self.project_tags.contains(tag);
                                                    tag_chip(tag, is_project)
                                                        .id(("tag-chip", idx))
                                                        .h_flex()
                                                        .items_center()
                                                        .gap_1()
                                                        .child(
                                                            div()
                                                                .id(("tag-chip-remove", idx))
                                                                .text_size(px(10.))
                                                                .text_color(rgb(0x737373))
                                                                .cursor_pointer()
                                                                .hover(|this| {
                                                                    this.text_color(rgb(0xe5e5e5))
                                                                })
                                                                .child("×")
                                                                .on_click(cx.listener(
                                                                    move |this, _, _, cx| {
                                                                        this.remove_tag_draft(
                                                                            idx, cx,
                                                                        );
                                                                    },
                                                                )),
                                                        )
                                                },
                                            ))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .child(Input::new(&input).appearance(false)),
                                            )
                                    }),
                            )
                            .when(
                                !suggestions.is_empty()
                                    && self.tag_confirm.is_none()
                                    && !self.confirming,
                                |this| {
                                    // Deferred paint: the card keeps its
                                    // in-place layout below the field but
                                    // draws after the rest of the pane, so it
                                    // floats over the content underneath.
                                    this.child(deferred(
                                        div()
                                            .absolute()
                                            .top(relative(1.))
                                            .left(px(0.))
                                            .mt(px(4.))
                                            .w_full()
                                            .max_w(px(540.))
                                            .px_2()
                                            .py_1()
                                            .rounded_md()
                                            .bg(rgb(CARD_BG))
                                            .border_1()
                                            .border_color(rgb(HAIRLINE))
                                            .children(suggestions.iter().take(6).enumerate().map(
                                                |(idx, label)| {
                                                    let label = label.clone();
                                                    div()
                                                        .id(("tag-suggest", idx))
                                                        .h_flex()
                                                        .items_center()
                                                        .w_full()
                                                        .px(px(4.))
                                                        .py(px(1.))
                                                        .rounded(px(2.))
                                                        .text_size(px(10.))
                                                        .text_color(rgb(0xa3a3a3))
                                                        .cursor_pointer()
                                                        .when(idx == suggest_cursor, |this| {
                                                            this.bg(rgb(0x333333))
                                                        })
                                                        .child(format!("#{label}"))
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.push_draft_label(&label);
                                                                this.tag_suggest_active = false;
                                                                this.needs_tag_input_clear = true;
                                                                cx.notify();
                                                            },
                                                        ))
                                                },
                                            )),
                                    ))
                                },
                            ),
                    );
                } else {
                    let rows = details_tag_rows(
                        &task.direct_tags,
                        &task.inferred_tags,
                        &self.project_tags,
                    );
                    let has_rows = !rows.is_empty();
                    header = header.child(
                        div()
                            .h_flex()
                            .gap_1()
                            .flex_wrap()
                            .items_center()
                            .children(rows.iter().enumerate().map(|(index, row)| {
                                tag_chip(&row.label, row.is_project)
                                    .when(row.is_inferred, |this| this.opacity(0.55))
                                    .id(("details-tag", index))
                                    .cursor_pointer()
                                    .hover(|this| this.bg(rgb(0x333333)))
                                    .on_click(cx.listener(|this, event, window, cx| {
                                        if matches!(event, ClickEvent::Mouse(m) if m.up.click_count == 2)
                                        {
                                            this.request_begin_field(
                                                EditedField::Tags,
                                                window,
                                                cx,
                                            );
                                        } else {
                                            this.maybe_switch_to(
                                                EditedField::Tags,
                                                window,
                                                cx,
                                            );
                                        }
                                    }))
                            }))
                            .child(
                                div()
                                    .id(("details-tag-add", task_id))
                                    .text_size(px(10.))
                                    .px(px(2.))
                                    .py(px(2.))
                                    .rounded(px(2.))
                                    .text_color(rgb(0xa3a3a3))
                                    .cursor_pointer()
                                    .hover(|this| this.bg(rgb(0x333333)))
                                    .child(if has_rows {
                                        "+"
                                    } else {
                                        "+ tags"
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.request_begin_field(
                                            EditedField::Tags,
                                            window,
                                            cx,
                                        );
                                    })),
                            ),
                    );
                }
                header = header.child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_3()
                        .child(
                            // Alignment has to live on a wrapper: `Checkbox`
                            // renders its own outer `div`, so styling applied to
                            // the checkbox itself lands on an inner element and
                            // the row's `items_center` still wins.
                            div()
                                .flex_shrink_0()
                                // While editing the title is a multiline
                                // field starting at one line, so the row's
                                // own centering is right; the offset only
                                // matters for the read-only title, which can
                                // wrap.
                                .when(self.title.is_none(), |this| {
                                    this.self_start().mt(checkbox_top_offset)
                                })
                                .child(
                                    Checkbox::new(("details-checkbox", task_id))
                                        .with_size(px(CHECKBOX_SIZE))
                                        .checked(done)
                                        .disabled(blocked && !done)
                                        .on_click(move |new_done, _window, cx| {
                                            let store = store.clone();
                                            let entity = entity.clone();
                                            let new_done = *new_done;
                                            cx.spawn(async move |cx| {
                                                if let Err(e) = store
                                                    .toggle_task_done(task_id, new_done, cx)
                                                    .await
                                                {
                                                    tracing::error!(?e, "Failed toggle_task_done");
                                                }
                                                entity.update(cx, |this, cx| {
                                                    if let Some(selected) = &mut this.selected {
                                                        selected.task.done = new_done;
                                                    }
                                                    cx.emit(TaskDetailsEvent::Toggled {
                                                        task_id,
                                                        done: new_done,
                                                    });
                                                    cx.notify();
                                                });
                                            })
                                            .detach();
                                        }),
                                ),
                        )
                        .child(if let Some(input) = self.text_input(EditedField::Title) {
                            div()
                                .id(("details-title-edit", task_id))
                                .flex_1()
                                .min_w_0()
                                .child(
                                    Textarea::new(&input)
                                        .appearance(false)
                                        .bg(rgb(APP_BG))
                                        .border_1()
                                        .border_color(rgb(HAIRLINE))
                                        .rounded_md(),
                                )
                        } else {
                            div()
                                .id(("details-title", task_id))
                                // `min_w_0` lets the flex item shrink below
                                // its content width, so a long title wraps
                                // inside the pane instead of pushing out
                                // past its right edge.
                                .flex_1()
                                .min_w_0()
                                .text_xl()
                                .font_bold()
                                .cursor_pointer()
                                .text_color(if done { rgb(0x666666) } else { rgb(0xe5e5e5) })
                                .when(done, |this| this.line_through())
                                .child(task.title.clone())
                                // A single click opens the editor, matching
                                // the description below it.
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.request_begin_field(EditedField::Title, window, cx);
                                }))
                        })
                        .child(self.json_copy_control(task_id, cx)),
                );
                details = details.child(header);
                // The GitHub issue's details sit on one row directly under the
                // title, with the comments it carries folding open beneath it.
                if let Some(row) = self.github_row(&task, cx) {
                    details = details.child(row);
                }
                if let Some(comments) = self.github_comments(&task) {
                    details = details.child(comments);
                }
                if let Some(parent) = self.parent.clone() {
                    let parent_id = parent.id;
                    details = details.child(
                        div().v_flex().gap_1().child(field_label("Parent")).child(
                            div()
                                .id(("parent-link", parent_id))
                                .text_sm()
                                .text_color(rgb(0x93c5fd))
                                .hover(|this| this.underline())
                                .child(parent.title.clone())
                                .on_click(cx.listener(move |_this, _, _, cx| {
                                    cx.emit(TaskDetailsEvent::SelectTask { task_id: parent_id });
                                })),
                        ),
                    );
                }
                if self.editing_description {
                    if let Some(input) = self.text_input(EditedField::Description) {
                        details = details.child(
                            div().id(("details-description-edit", task_id)).child(
                                Textarea::new(&input)
                                    .appearance(false)
                                    .bg(rgb(APP_BG))
                                    .border_1()
                                    .border_color(rgb(HAIRLINE))
                                    .rounded_md(),
                            ),
                        );
                    }
                } else if let Some(desc) = &task.description
                    && !desc.is_empty()
                {
                    details = details.child(
                        div()
                            .id(("details-description", task_id))
                            .group(DESCRIPTION_HOVER_GROUP)
                            .h_flex()
                            .items_start()
                            .gap_1()
                            .w_full()
                            .min_w_0()
                            .cursor_pointer()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_sm()
                                    .text_color(rgb(0xe5e5e5))
                                    .child(desc.clone()),
                            )
                            .child(self.description_copy_control(task_id, cx))
                            // A single click opens the editor here, as on the
                            // title: the description is the pane's main body of
                            // text, so reading it and editing it are the same
                            // gesture, matching the empty row.
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.request_begin_field(EditedField::Description, window, cx);
                            })),
                    );
                } else {
                    // No description yet: a grayed-out affordance row that
                    // opens the editor on click.
                    details = details.child(
                        div()
                            .id(("details-description-empty", task_id))
                            .w_full()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .text_color(rgb(0x737373))
                            .cursor_pointer()
                            .child(
                                div().flex_none().child(
                                    svg()
                                        .data(DESCRIPTION_ICON_SVG)
                                        .size(px(16.))
                                        .text_color(rgb(0x737373)),
                                ),
                            )
                            .child("Description")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.request_begin_field(EditedField::Description, window, cx);
                            })),
                    );
                }
                // Deadline and repeats sit together on one inline row: an
                // icon plus the value when set, a "+ …" button when not.
                details = details.child(self.deadline_repeat_row(window, cx));
                // Overdue time blocks show nowhere: same gate as `until_row`.
                let now_secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                if let Some(until) = task.blocked_until
                    && until > now_secs
                {
                    details = details.child(field("Blocked until", format_deadline(until)));
                }
                if let Some(branch) = &task.branch_name
                    && !branch.is_empty()
                {
                    details = details.child(self.branch_row(branch));
                }
                // A real subtask's own Spec block: its coverage state and the
                // fix actions (decisions #6/#20/#22).
                details = details.child(self.subtask_spec_section(window, cx));
                details = details.child(self.relationships_section(window, cx));
                // The coding steps are subtasks of the feature task, so they
                // close the panel, after the ordinary fields and links.
                details = details.child(self.coding_section(&task, window, cx));
                details
            }
        };

        div()
            .id("task-details")
            .relative()
            .size_full()
            .min_w_0()
            .v_flex()
            .p_4()
            .pr(px(0.))
            .gap_4()
            .bg(rgb(APP_BG))
            // Soft dark edge fully outside the left side so the pane reads
            // as floating above the task list. No border: the shadow alone
            // defines the edge, so there is a single surface, not nested
            // boxes. Fully outside (offset beyond blur) means nothing
            // bleeds back inside the pane.
            .shadow(vec![
                BoxShadow::new(px(-12.), px(0.), hsla(0., 0., 0., 0.12)).blur_radius(px(10.)),
            ])
            .on_click(cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
            }))
            .child(
                // Long details scroll inside a fixed-height body. The overlay
                // scrollbar paints in this wrapper's reserved right gutter, so
                // async-loaded sections change height without changing width.
                div()
                    .flex_1()
                    .min_h_0()
                    .pr(px(16.))
                    .overflow_y_scrollbar()
                    .child(body),
            )
            // Deselect the current task (closing the pane) from the top
            // right, next to the scrollbar gutter.
            .child(
                div().absolute().top(px(8.)).right(px(20.)).child(
                    Button::new("details-close")
                        .ghost()
                        .compact()
                        .cursor_pointer()
                        .label("×")
                        .tooltip("Close details")
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.emit(TaskDetailsEvent::Deselected);
                        })),
                ),
            )
            .when(self.confirming, |this| {
                this.child(
                    div()
                        .absolute()
                        .top(px(0.))
                        .left(px(0.))
                        .right(px(0.))
                        .bottom(px(0.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(gpui::rgba(0x000000cc))
                        .child(
                            div()
                                .v_flex()
                                .gap_3()
                                .min_w(px(260.))
                                .max_w(px(420.))
                                .p_4()
                                .rounded_md()
                                .bg(rgb(0x2a2a2a))
                                .border_1()
                                .border_color(rgb(HAIRLINE))
                                .child(
                                    div()
                                        .v_flex()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_semibold()
                                                .text_color(rgb(0xe5e5e5))
                                                .child("Unsaved changes?"),
                                        )
                                        .child(div().text_xs().text_color(rgb(0xa3a3a3)).child(
                                            format!(
                                                "Save or discard your {} edit?",
                                                self.top_edit()
                                                    .map(EditedField::name)
                                                    .unwrap_or("unsaved"),
                                            ),
                                        )),
                                )
                                .child(
                                    div()
                                        .h_flex()
                                        .justify_end()
                                        .gap_2()
                                        .child(
                                            Button::new("keep-editing")
                                                .ghost()
                                                .label("Keep editing")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.cancel_pending(window, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("discard-changes")
                                                .danger()
                                                .label("Discard")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.confirm_pending(window, cx);
                                                })),
                                        )
                                        .child(Button::new("save-changes").label("Save").on_click(
                                            cx.listener(|this, _, window, cx| {
                                                this.save_pending(window, cx);
                                            }),
                                        )),
                                ),
                        ),
                )
            })
            .when_some(self.tag_confirm.clone(), |this, confirm| {
                let suggestion = confirm.suggestion.clone();
                let typed = confirm.typed.clone();
                this.child(
                    div()
                        .absolute()
                        .top(px(0.))
                        .left(px(0.))
                        .right(px(0.))
                        .bottom(px(0.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(gpui::rgba(0x000000cc))
                        .child(
                            div()
                                .v_flex()
                                .gap_3()
                                .min_w(px(260.))
                                .max_w(px(420.))
                                .p_4()
                                .rounded_md()
                                .bg(rgb(0x2a2a2a))
                                .border_1()
                                .border_color(rgb(HAIRLINE))
                                .child(
                                    div()
                                        .v_flex()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_semibold()
                                                .text_color(rgb(0xe5e5e5))
                                                .child(format!("\"{typed}\" isn't a tag yet")),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(rgb(0xa3a3a3))
                                                .child(format!("Did you mean \"{suggestion}\"?")),
                                        ),
                                )
                                .child(
                                    div()
                                        .h_flex()
                                        .justify_end()
                                        .gap_2()
                                        .child(
                                            Button::new("tag-confirm-new")
                                                .ghost()
                                                .label(format!("Create \"{typed}\""))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.resolve_create_new(cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("tag-confirm-use")
                                                .label(format!("Use \"{suggestion}\""))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.resolve_use_existing(cx);
                                                })),
                                        ),
                                ),
                        ),
                )
            })
    }
}

#[cfg(test)]
mod tag_match_tests {
    use super::{edit_distance, rank_tag};

    #[test]
    fn edit_distance_counts_single_edits() {
        assert_eq!(edit_distance("work", "work"), 0);
        assert_eq!(edit_distance("wrok", "work"), 2);
        assert_eq!(edit_distance("wrk", "work"), 1);
        assert_eq!(edit_distance("wor", "work"), 1);
        assert_eq!(edit_distance("", "work"), 4);
    }

    #[test]
    fn rank_tag_prefers_prefix_then_subsequence() {
        assert!(rank_tag("work", "unrelated").is_none());
        let prefix = rank_tag("wo", "work").unwrap();
        let scattered = rank_tag("wk", "work").unwrap();
        assert!(prefix < scattered);
        assert!(rank_tag("", "work").is_some());
    }
}

#[cfg(test)]
mod tags_row_tests {
    use super::details_tag_rows;
    use std::collections::HashSet;

    fn labels(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    /// A task tagged with a subtag shows the subtag as a direct tag and its
    /// implied parent grayed out, after it.
    #[test]
    fn direct_tag_then_implied_parent() {
        let rows = details_tag_rows(
            &labels(&["bugs"]),
            &labels(&["taskstream", "bugs"]),
            &HashSet::new(),
        );
        let rendered: Vec<(String, bool)> = rows
            .iter()
            .map(|row| (row.label.clone(), row.is_inferred))
            .collect();
        assert_eq!(
            rendered,
            vec![
                ("bugs".to_string(), false),
                ("taskstream".to_string(), true),
            ]
        );
    }

    /// The inferred-only tail is sorted and matched case-insensitively
    /// against the direct tags, so a direct tag never shows twice.
    #[test]
    fn inferred_tail_is_sorted_and_deduplicated() {
        let rows = details_tag_rows(
            &labels(&["Bugs"]),
            &labels(&["taskstream", "bugs", "area"]),
            &HashSet::new(),
        );
        let rendered: Vec<(String, bool)> = rows
            .iter()
            .map(|row| (row.label.clone(), row.is_inferred))
            .collect();
        assert_eq!(
            rendered,
            vec![
                ("Bugs".to_string(), false),
                ("area".to_string(), true),
                ("taskstream".to_string(), true),
            ]
        );
    }

    /// A project tag keeps its folder icon wherever it appears.
    #[test]
    fn project_tags_marked() {
        let project_tags: HashSet<String> = ["about-me".to_string()].into_iter().collect();
        let rows = details_tag_rows(
            &labels(&["about-me"]),
            &labels(&["about-me"]),
            &project_tags,
        );
        assert_eq!(rows.len(), 1);
        assert!(rows[0].is_project);
        assert!(!rows[0].is_inferred);
    }
}

#[cfg(test)]
mod coding_tests {
    use super::*;
    use storage::prelude::RecipeNode;

    #[gpui::test]
    fn workflow_graph_routes_branches_and_joins_without_linking_adjacent_rows(
        cx: &mut gpui::TestAppContext,
    ) {
        let edge = |from: &str, to: &str| RecipeEdge {
            from: from.into(),
            to: to.into(),
            condition_type: "on_result".into(),
            condition_value: None,
        };
        let graph = StepGraph::new(
            &["start", "left", "right", "join", "unconnected"],
            &[
                edge("start", "left"),
                edge("start", "right"),
                edge("left", "join"),
                edge("right", "join"),
                edge("join", "hidden"),
            ],
        );
        assert_ne!(graph.node_lanes.get(1), graph.node_lanes.get(2));
        assert_eq!(
            graph
                .links
                .iter()
                .map(|link| (link.from, link.to))
                .collect::<Vec<_>>(),
            [(0, 1), (0, 2), (1, 3), (2, 3)]
        );
        let anchors = graph.anchors.clone();
        let rows = (0..graph.node_lanes.len())
            .map(|index| {
                div()
                    .h_flex()
                    .items_center()
                    .child(graph.anchor(index, rgb(0x737373)))
                    .child(div().h(px(28.)))
                    .into_any_element()
            })
            .collect();
        cx.add_empty_window()
            .draw(point(px(0.), px(0.)), size(px(250.), px(250.)), |_, _| {
                graph.render(rows)
            });
        let measured_rows = anchors
            .borrow()
            .iter()
            .flatten()
            .map(|(bounds, _)| *bounds)
            .collect::<Vec<_>>();
        assert_eq!(measured_rows.len(), 5);
        assert!(
            measured_rows
                .iter()
                .all(|bounds| bounds.size.height > px(0.))
        );
        assert!(
            measured_rows
                .array_windows()
                .all(|[previous, next]| previous.bottom() <= next.top())
        );
    }

    fn feature(title: &str, description: Option<&str>) -> TaskWithMeta {
        let mut meta = phase_step_task(1, "interview", false);
        meta.task.title = title.to_string();
        meta.task.description = description.map(str::to_owned);
        meta
    }

    fn phase_step_view(node_id: &str, phase: &str, done: bool) -> RunStepView {
        RunStepView {
            task: phase_step_task(2, node_id, done),
            node: RecipeNode {
                id: node_id.to_string(),
                kind: "action".to_string(),
                title: node_id.to_string(),
                description: None,
                ai: true,
                approval: false,
                retrigger_on_reject: false,
                phase: Some(phase.to_string()),
                subtask: false,
                role: Some("step".to_string()),
                retrigger_node: None,
            },
            outgoing: Vec::new(),
            incoming_event: None,
        }
    }

    fn phase_step_task(id: u64, node_id: &str, done: bool) -> TaskWithMeta {
        TaskWithMeta {
            task: storage::task::Task {
                id,
                title: node_id.to_string(),
                description: None,
                branch_name: None,
                labels: None,
                deadline: None,
                blocked_until: None,
                importance_factor: 1.0,
                urgency_factor: 1.0,
                done,
                completed_at: None,
                created_at: jiff::Timestamp::now(),
                updated_at: jiff::Timestamp::now(),
                parent_id: None,
                source_task_id: None,
                deleted_at: None,
                timezone: None,
                comments: None,
                workflow_run_id: None,
                node_id: Some(node_id.to_string()),
                role: None,
                spec_covered_at: None,
                subtasks: storage::prelude::Deferred::default(),
                parent: storage::prelude::Deferred::default(),
            },
            spec: None,
            direct_tags: Vec::new(),
            inherited_tags: Vec::new(),
            inferred_tags: Vec::new(),
            leaf_tags: Vec::new(),
            blocked: false,
            managed_by: None,
            managed_label: None,
            managed_mode: None,
            managed_editable: false,
            user_modified: false,
        }
    }

    fn note(kind: &str, body: &str) -> RunNote {
        RunNote::new(kind, "review", "review", body)
    }

    #[test]
    fn interview_prompt_is_a_full_prompt() {
        let task = feature("Add OAuth", Some("Sign in with Google."));
        let prompt = phase_prompt(&task, &[], None, "interview", &[]);
        assert!(
            !prompt.starts_with('/'),
            "a pre-filled prompt must not be an unknown slash command (opencode drops \
             unrecognised `/`-prefixed prompts silently): {prompt}"
        );
        assert!(
            prompt.starts_with("You are running an interview"),
            "the interview prompt is expanded in the app: {prompt}"
        );
        assert!(
            prompt.contains("Request to interview: Task #1: Add OAuth"),
            "the request names the task and its id: {prompt}"
        );
        assert!(prompt.contains("Sign in with Google."), "{prompt}");
    }

    #[test]
    fn reopened_interview_carries_the_rejection_notes() {
        let task = feature("Add OAuth", None);
        let notes = vec![note("reject", "Needs a migration test.")];
        let prompt = phase_prompt(&task, &notes, None, "interview", &[]);
        assert!(prompt.contains("round 2"), "{prompt}");
        assert!(prompt.contains("Needs a migration test."), "{prompt}");
    }

    #[test]
    fn implement_prompt_names_the_branch_and_the_feedback() {
        let mut task = feature("Add OAuth", None);
        task.spec = Some("Spec body".to_string());
        let notes = vec![note("annotation", "Guard the empty-input case.")];
        let prompt = phase_prompt(&task, &notes, Some("feature/7-add-oauth"), "implement", &[]);
        assert!(prompt.contains("feature/7-add-oauth"), "{prompt}");
        assert!(prompt.contains("Spec body"), "{prompt}");
        assert!(prompt.contains("Guard the empty-input case."), "{prompt}");
    }

    /// A subtask helper for the coverage prompts.
    fn subtask(id: u64, title: &str, done: bool) -> TaskWithMeta {
        let mut meta = phase_step_task(id, "subtask", done);
        meta.task.title = title.to_string();
        meta.task.node_id = None;
        meta
    }

    /// The interview prompt enumerates the open subtasks and states the
    /// coverage contract; done subtasks are omitted (decisions #5/#11), and a
    /// feature with no subtasks gets the plain prompt (decision #24).
    #[test]
    fn the_interview_prompt_enumerates_open_subtasks() {
        let task = feature("Add OAuth", None);
        let subtasks = vec![
            subtask(41, "Add token refresh", false),
            subtask(42, "Wire the callback URL", false),
            subtask(43, "Already done", true),
        ];
        let prompt = phase_prompt(&task, &[], None, "interview", &subtasks);
        assert!(
            prompt.contains("This feature has 2 open subtasks"),
            "{prompt}"
        );
        assert!(prompt.contains("- #41 Add token refresh"), "{prompt}");
        assert!(prompt.contains("- #42 Wire the callback URL"), "{prompt}");
        assert!(
            !prompt.contains("#43"),
            "a done subtask is not in scope: {prompt}"
        );

        let plain = phase_prompt(&task, &[], None, "interview", &[]);
        assert!(
            !plain.contains("Subtask") && !plain.contains("subtasks"),
            "a feature with no subtasks keeps today's prompt: {plain}"
        );
    }

    /// The implement prompt inlines the umbrella and every open subtask spec,
    /// and lists covered subtasks by title only (decision #18).
    #[test]
    fn the_implement_prompt_inlines_subtask_specs() {
        let mut task = feature("Add OAuth", None);
        task.spec = Some("Umbrella spec".to_string());
        let mut owned = subtask(41, "Add token refresh", false);
        owned.spec = Some("Refresh the token every hour".to_string());
        let mut covered = subtask(42, "Wire the callback URL", false);
        covered.task.spec_covered_at = Some(jiff::Timestamp::now());
        let mut bare = subtask(43, "Bump the changelog", false);
        bare.spec = Some("Add a changelog entry".to_string());

        let prompt = phase_prompt(
            &task,
            &[],
            Some("feature/7-add-oauth"),
            "implement",
            &[owned, covered, bare],
        );
        assert!(prompt.contains("Umbrella spec"), "{prompt}");
        assert!(
            prompt.contains("### Add token refresh (subtask #41)"),
            "{prompt}"
        );
        assert!(prompt.contains("Refresh the token every hour"), "{prompt}");
        assert!(
            prompt.contains("### Bump the changelog (subtask #43)"),
            "{prompt}"
        );
        // The covered one contributes its title only: its detail is the
        // umbrella's job.
        assert!(
            prompt.contains("- Wire the callback URL (subtask #42)"),
            "{prompt}"
        );
    }

    /// The GitHub row's age reads the way GitHub's header does, and widens its
    /// unit as the span grows.
    /// The transition line follows GitHub: the latest of the two dates, and
    /// the close date only once the issue is actually closed.
    #[test]
    fn the_issue_transition_prefers_the_close_date() {
        let now = 1_800_000_000i64;
        let hours_ago = |hours: i64| now - hours * 3_600;
        assert_eq!(
            issue_transition("open", Some(hours_ago(3)), None, now),
            Some("opened 3h ago".to_string())
        );
        assert_eq!(
            issue_transition("closed", Some(hours_ago(72)), Some(hours_ago(2)), now),
            Some("closed 2h ago".to_string())
        );
        // Closed without a close date (an older payload) falls back to the
        // open date rather than showing nothing.
        assert_eq!(
            issue_transition("closed", Some(hours_ago(72)), None, now),
            Some("opened 3d ago".to_string())
        );
        // Neither date known: no transition line at all.
        assert_eq!(issue_transition("open", None, None, now), None);
    }

    #[test]
    fn relative_ages_widen_with_the_span() {
        let now = 1_800_000_000i64;
        let at = |seconds_ago: i64| now - seconds_ago;
        assert_eq!(relative_age(now, at(0)), "just now");
        assert_eq!(relative_age(now, at(59)), "just now");
        assert_eq!(relative_age(now, at(3 * 60)), "3m ago");
        assert_eq!(relative_age(now, at(3 * 3_600)), "3h ago");
        assert_eq!(relative_age(now, at(3 * 86_400)), "3d ago");
        assert_eq!(relative_age(now, at(3 * 604_800)), "3w ago");
        assert_eq!(relative_age(now, at(100 * 86_400)), "3mo ago");
        assert_eq!(relative_age(now, at(800 * 86_400)), "2y ago");
        // A clock skew that puts the issue in the future never reads as
        // negative.
        assert_eq!(relative_age(now, at(-60)), "just now");
    }

    #[test]
    fn the_coverage_clause_counts_open_subtasks() {
        assert!(coverage_clause(&[]).is_none(), "no subtasks, no clause");
        let mut owned = subtask(41, "Add token refresh", false);
        owned.spec = Some("spec".to_string());
        let mut covered = subtask(42, "Wire the callback URL", false);
        covered.task.spec_covered_at = Some(jiff::Timestamp::now());
        let open = subtask(43, "Bump the changelog", false);
        let done = subtask(44, "Shipped", true);
        let (clause, uncovered) = coverage_clause(&[owned, covered, open, done]).expect("clause");
        assert_eq!(clause, "spec covers 2/3 subtasks");
        assert!(uncovered, "an unspecced subtask tints the count");
    }

    #[test]
    fn phase_state_prefers_the_open_step() {
        let steps = vec![
            phase_step_view("interview", "interview", true),
            phase_step_view("interview", "interview", false),
        ];
        assert_eq!(phase_state(&steps, "interview"), PhaseState::Active);
        assert_eq!(phase_state(&steps, "merge"), PhaseState::Pending);
        assert_eq!(phase_state(&steps[..1], "interview"), PhaseState::Done);
    }

    #[test]
    fn notes_group_by_cycle_newest_first() {
        let notes = vec![
            note("spec", "first spec"),
            note("reject", "needs work"),
            note("spec", "second spec"),
        ];
        let grouped = notes_by_round(&notes);
        assert_eq!(grouped.len(), 3);
        // Newest first, and the second cycle starts after the rejection.
        assert_eq!(grouped[0].0, 2);
        assert_eq!(grouped[0].1.body, "second spec");
        assert_eq!(grouped[1].0, 1);
        assert_eq!(grouped[1].1.kind, "reject");
        assert_eq!(grouped[2].0, 1);
    }

    #[test]
    fn round_number_counts_rejections() {
        assert_eq!(round_number(&[]), 1);
        let notes = vec![note("reject", "a"), note("spec", "b"), note("reject", "c")];
        assert_eq!(round_number(&notes), 3);
    }

    fn run_worktree(run_id: u64, remote: &str) -> storage::RunWorktree {
        storage::RunWorktree {
            id: run_id,
            run_id,
            repo_dir: format!("/tmp/repo-{run_id}"),
            worktree_path: format!("/tmp/repo-{run_id}/worktrees/branch"),
            branch: "feature/1-add-login".to_string(),
            base_branch: "main".to_string(),
            remote: remote.to_string(),
            created_at: jiff::Timestamp::now(),
            removed_at: None,
        }
    }

    /// A refusal reaches the panel as a typed error, so it is offered as
    /// "Commit and continue" with the changed paths listed; every other
    /// failure stays an inline reason (§6.7).
    #[test]
    fn a_dirty_refusal_is_a_state_and_other_failures_are_reasons() {
        let dirty = storage::DirtyWorktrees {
            worktrees: vec![(
                "/repo/worktrees/123-add-login".to_string(),
                vec!["src/main.rs".to_string()],
            )],
        };
        let failure: anyhow::Error = dirty.into();
        assert_eq!(
            refused_worktrees(Some(&failure)).map(|worktrees| worktrees[0].1.clone()),
            Some(vec!["src/main.rs".to_string()])
        );
        // A push failure (git's stderr) is not a refusal: it is shown inline.
        let failure = anyhow::anyhow!("failed to push some refs to 'github'");
        assert!(refused_worktrees(Some(&failure)).is_none());
        assert!(refused_worktrees(None).is_none());
    }

    /// A branch that could not be brought up to date is its own state: the
    /// panel names the clash and points at the agent pane instead of showing a
    /// bare error, and it is not mistaken for the dirty-worktree refusal.
    #[test]
    fn a_blocked_rebase_is_a_state_and_other_failures_are_reasons() {
        let blocked: anyhow::Error = storage::RebaseConflicts {
            worktrees: vec![storage::RebaseConflict {
                worktree_path: "/repo/worktrees/1-add-login".to_string(),
                base_branch: "main".to_string(),
                paths: vec!["src/store.rs".to_string()],
                reason: "CONFLICT (content): Merge conflict in src/store.rs".to_string(),
            }],
        }
        .into();

        let conflicts = blocked_rebases(Some(&blocked)).expect("a state");
        assert_eq!(conflicts[0].base_branch, "main");
        assert_eq!(conflicts[0].paths, vec!["src/store.rs".to_string()]);
        // It is not the dirty-worktree refusal, which offers a button; and it
        // is not a bare reason either.
        assert!(refused_worktrees(Some(&blocked)).is_none());
        assert!(blocked_rebases(None).is_none());
        assert!(
            blocked_rebases(Some(&anyhow::anyhow!("failed to push"))).is_none(),
            "a push failure stays an inline reason"
        );
    }

    /// The step picks the pull request action exactly when one of the run's
    /// worktrees resolved a github.com remote; a run with no worktree (or one
    /// whose remotes all failed to resolve) keeps the local merge (§6.5).
    #[test]
    fn the_merge_step_is_the_pr_step_only_with_a_github_remote() {
        assert!(acts_as_pull_request_step(&[run_worktree(4, "github")], 4));
        // Multi-repo: one GitHub remote is enough to make it the PR step.
        assert!(acts_as_pull_request_step(
            &[run_worktree(4, ""), run_worktree(4, "github")],
            4
        ));
        // No remote resolved (no remote at all, or only other hosts).
        assert!(!acts_as_pull_request_step(&[run_worktree(4, "")], 4));
        assert!(!acts_as_pull_request_step(&[], 4));
        // Another run's worktree says nothing about this one.
        assert!(!acts_as_pull_request_step(&[run_worktree(9, "github")], 4));
    }

    #[test]
    fn current_step_is_the_open_one() {
        let steps = vec![
            phase_step_view("interview", "interview", true),
            phase_step_view("spec", "spec", true),
            phase_step_view("review", "review", false),
        ];
        assert_eq!(
            current_step(&steps).map(|step| step.node.id.as_str()),
            Some("review")
        );
    }

    /// A place to record the pane's events from a test: the subscription lives
    /// in the entity, the log is read from the outside.
    struct PromptLog;

    /// The click that opens the run is the click that fills the agent pane's
    /// prompt box. It composes the interview prompt from the task on screen
    /// with no run state behind it, so the prompt carries that task's current
    /// title and description and does not wait on the run the click creates.
    #[gpui::test]
    fn the_interview_click_pushes_the_task_into_the_prompt(cx: &mut gpui::TestAppContext) {
        use std::cell::RefCell;
        use std::rc::Rc;

        // The pane's actions reach the store through Tokio, which the test
        // scheduler cannot pump off-thread: the store the pane is built with
        // comes from a runtime local to the test, and the phase prompt below
        // is composed without touching the store at all.
        let store = {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .build()
                .expect("the test's Tokio runtime");
            let config = storage::StorageConfig {
                db_uri: "turso::memory:".to_string(),
            };
            runtime.block_on(async {
                let store = storage::TodoStore::new(&config)
                    .await
                    .expect("the in-memory store");
                Store::new(store)
            })
        };

        let details = cx.update(|cx| cx.new(|cx| TaskDetails::new(store, cx)));
        let logged: Rc<RefCell<Vec<TaskDetailsEvent>>> = Rc::new(RefCell::new(Vec::new()));
        let log = logged.clone();
        // The entity is held for the test's length: releasing it would drop the
        // subscription with it.
        let _log = cx.update(|cx| {
            cx.new(|cx| {
                cx.subscribe(
                    &details,
                    move |_: &mut PromptLog, _: Entity<TaskDetails>, event, _| {
                        log.borrow_mut().push(event.clone());
                    },
                )
                .detach();
                PromptLog
            })
        });

        let task = feature("Add OAuth", Some("Sign in with Google."));
        details.update(cx, |details, cx| {
            details.launch_phase(&task, None, "interview", cx)
        });

        let launched = logged.borrow().iter().find_map(|event| match event {
            TaskDetailsEvent::CodingLaunch {
                phase,
                prompt,
                task_id,
            } => Some((phase.clone(), prompt.clone(), *task_id)),
            _ => None,
        });
        let (phase, prompt, launched_task) =
            launched.expect("the phase action pushes the interview prompt");
        assert_eq!(phase, "interview");
        assert_eq!(
            launched_task, task.id,
            "the launched session is bound to the task on screen"
        );
        assert!(
            prompt.contains("Request to interview: Task #1: Add OAuth"),
            "the prompt names the task and its id, so a tool call can mean it: {prompt}"
        );
        assert!(
            prompt.contains("Sign in with Google."),
            "the prompt carries the task's description: {prompt}"
        );
    }

    fn enter_keystroke(modifiers: gpui::Modifiers) -> gpui::Keystroke {
        gpui::Keystroke {
            key: "enter".to_string(),
            key_char: None,
            modifiers,
        }
    }

    /// Cmd-Enter saves the description. A plain Enter and Shift-Enter are
    /// left alone so the textarea keeps inserting a newline. Driven through
    /// the interceptor rather than a window keystroke so the shortcut can
    /// be asserted without depending on the keymap.
    #[gpui::test]
    fn cmd_enter_saves_the_description(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);

        // One runtime for the whole test: the store is opened on it, and the
        // write the pane spawns when it saves goes through it too — that write
        // reaches the store via `gpui_tokio`, which needs the global below.
        // Timers have to be on: opening the store arms one.
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("the test's Tokio runtime");
        let handle = runtime.handle().clone();
        cx.update(|cx| gpui_tokio::init_from_handle(cx, handle.clone()));
        let store = handle.block_on(async {
            let config = storage::StorageConfig {
                db_uri: "turso::memory:".to_string(),
            };
            let store = storage::TodoStore::new(&config)
                .await
                .expect("the in-memory store");
            Store::new(store)
        });

        let (details, cx) = cx.add_window_view(|_, cx| TaskDetails::new(store, cx));

        let edited = "Sign in with Google.\nAnd with GitHub.";
        cx.update(|window, cx| {
            details.update(cx, |details, cx| {
                details.selected = Some(feature("Add OAuth", Some("Sign in with Google.")));
                details.begin_description_edit(window, cx);
                let input = details
                    .text_input(EditedField::Description)
                    .expect("the description editor opens");
                input.update(cx, |state, cx| {
                    state.set_value(edited, window, cx);
                    state.focus(window, cx);
                });
            });
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));

        // A plain Enter belongs to the text: not taken, and the edit stays open.
        let handled = cx.update(|window, cx| {
            details.update(cx, |details, cx| {
                details.on_intercepted_key(&enter_keystroke(gpui::Modifiers::default()), window, cx)
            })
        });
        assert!(!handled, "a plain Enter stays with the textarea");
        cx.update(|_, cx| {
            assert!(
                details.read(cx).editing_description,
                "a plain Enter does not close the editor"
            );
        });

        // Shift-Enter belongs to the text too: not taken, edit stays open.
        let handled = cx.update(|window, cx| {
            details.update(cx, |details, cx| {
                details.on_intercepted_key(
                    &enter_keystroke(gpui::Modifiers {
                        shift: true,
                        ..Default::default()
                    }),
                    window,
                    cx,
                )
            })
        });
        assert!(!handled, "Shift-Enter stays with the textarea");
        cx.update(|_, cx| {
            assert!(
                details.read(cx).editing_description,
                "Shift-Enter does not close the editor"
            );
        });

        // Cmd-Enter (platform modifier) saves.
        let handled = cx.update(|window, cx| {
            details.update(cx, |details, cx| {
                details.on_intercepted_key(
                    &enter_keystroke(gpui::Modifiers {
                        platform: true,
                        ..Default::default()
                    }),
                    window,
                    cx,
                )
            })
        });
        assert!(handled, "Cmd-Enter is taken ahead of the keymap");
        cx.update(|_, cx| {
            let details = details.read(cx);
            assert!(!details.editing_description, "saving closes the editor");
            assert!(details.description.is_none(), "the editor is dropped");
            assert_eq!(
                details
                    .selected
                    .as_ref()
                    .and_then(|task| task.task.description.as_deref()),
                Some(edited),
                "what was typed is saved, newline and all"
            );
        });
    }

    /// Open the description editor with `typed` in it, on the window that is
    /// active, and draw one frame so the editor is laid out and focused.
    fn begin_description_edit_with(
        cx: &mut gpui::VisualTestContext,
        details: &gpui::Entity<TaskDetails>,
        task: TaskWithMeta,
        typed: &str,
    ) {
        cx.update(|window, cx| {
            details.update(cx, |details, cx| {
                details.selected = Some(task);
                details.begin_description_edit(window, cx);
                let input = details
                    .text_input(EditedField::Description)
                    .expect("the description editor opens");
                input.update(cx, |state, cx| {
                    state.set_value(typed, window, cx);
                    state.focus(window, cx);
                });
            });
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// Bring the test window to the front. A fresh test window starts
    /// inactive, so the "in front" cases have to say so explicitly.
    fn activate_window(cx: &mut gpui::VisualTestContext) {
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        cx.update(|window, _| {
            assert!(window.is_window_active(), "the window came to the front");
        });
    }

    /// Emit the blur GPUI raises when the window loses focus to another app,
    /// from the description input itself.
    fn blur_description_input(details: &gpui::Entity<TaskDetails>, cx: &mut gpui::App) {
        let input = details
            .read(cx)
            .text_input(EditedField::Description)
            .expect("the description editor is open");
        input.update(cx, |_, cx| cx.emit(InputEvent::Blur));
    }

    /// Switching to another app and back is not leaving the field: the
    /// deactivation blur lands while the window is inactive, so the editor
    /// stays open, text and all, and switching back resumes editing.
    #[gpui::test]
    fn switching_windows_keeps_the_description_editor_open(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (store, _runtime, task) = store_with_task(cx, Some("Sign in with Google."), None);
        let (details, mut cx) = cx.add_window_view(|_, cx| TaskDetails::new(store, cx));
        let typed = "Sign in with Google.\nAnd with GitHub.";
        activate_window(&mut cx);
        begin_description_edit_with(&mut cx, &details, task, typed);

        // ⌘-Tab away: the window is deactivated while the editor holds focus,
        // which the platform reports as a blur on that input.
        cx.deactivate_window();
        cx.update(|window, cx| {
            assert!(
                !window.is_window_active(),
                "the window is deactivated before the blur lands"
            );
            blur_description_input(&details, cx);
        });

        cx.update(|_, cx| {
            let details = details.read(cx);
            assert!(
                details.editing_description,
                "switching windows must not close the description editor"
            );
            let input = details
                .text_input(EditedField::Description)
                .expect("the editor is still open");
            assert_eq!(
                input.read(cx).text(),
                typed,
                "what was typed is still in the editor"
            );
        });
    }

    /// The converse: a blur with the window still in front is the user leaving
    /// the field, and it saves and closes as before.
    #[gpui::test]
    fn a_blur_in_front_still_saves_the_description(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (store, _runtime, task) = store_with_task(cx, Some("Sign in with Google."), None);
        let (details, mut cx) = cx.add_window_view(|_, cx| TaskDetails::new(store, cx));
        let typed = "Sign in with Google.\nAnd with GitHub.";
        activate_window(&mut cx);
        begin_description_edit_with(&mut cx, &details, task, typed);

        cx.update(|window, cx| {
            assert!(window.is_window_active(), "the window is in front");
            blur_description_input(&details, cx);
        });

        cx.update(|_, cx| {
            let details = details.read(cx);
            assert!(
                !details.editing_description,
                "leaving the field with the window in front still saves"
            );
            assert_eq!(
                details
                    .selected
                    .as_ref()
                    .and_then(|task| task.task.description.as_deref()),
                Some(typed),
                "what was typed is saved"
            );
        });
    }

    /// An in-memory store holding one task with the given description and
    /// spec, on a Tokio runtime the pane's own reads can reach. The runtime
    /// comes back with the store: the pane was handed its handle, so dropping
    /// it here would leave the copy's read with nothing to run on.
    fn store_with_task(
        cx: &mut gpui::TestAppContext,
        description: Option<&str>,
        spec: Option<&str>,
    ) -> (Store, tokio::runtime::Runtime, TaskWithMeta) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("the test's Tokio runtime");
        cx.update(|cx| gpui_tokio::init_from_handle(cx, runtime.handle().clone()));
        let (store, task) = runtime.block_on(async {
            let mut store = storage::TodoStore::new(&storage::StorageConfig {
                db_uri: "turso::memory:".to_string(),
            })
            .await
            .expect("the in-memory store");
            let task = store
                .create_task(
                    storage::task::TaskCreate::default()
                        .title("Add OAuth".to_string())
                        .description(description.map(str::to_owned)),
                )
                .await
                .expect("the task");
            if let Some(spec) = spec {
                store
                    .save_task_spec(task.id, Some(spec.to_string()))
                    .await
                    .expect("the spec");
            }
            let meta = store
                .get_task_with_meta(task.id)
                .await
                .expect("the task meta");
            (Store::new(store), meta)
        });
        (store, runtime, task)
    }

    /// The header's copy control puts the task on the clipboard as JSON, spec
    /// included. The spec is namespaced data the selection does not carry, so
    /// the copy reads it fresh; that read runs on Tokio and lands back on a
    /// GPUI task, so the test pumps in real time until it does.
    #[gpui::test]
    fn the_header_copy_control_copies_the_task_as_json(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let spec = "# Add OAuth\n\nSign in with Google.";
        let (store, _runtime, task) = store_with_task(cx, Some("Sign in with Google."), Some(spec));
        let (details, cx) = cx.add_window_view(|_, cx| TaskDetails::new(store, cx));
        cx.update(|_, cx| {
            details.update(cx, |details, cx| {
                details.selected = Some(task);
                cx.notify();
            });
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));

        let copy = cx
            .debug_bounds("details-copy-json")
            .expect("the header carries a copy control");
        cx.simulate_click(copy.center(), gpui::Modifiers::none());

        cx.executor().allow_parking();
        let mut copied = None;
        for _ in 0..400 {
            copied = cx.read_from_clipboard().and_then(|item| item.text());
            if copied.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
            cx.run_until_parked();
        }
        let json: serde_json::Value =
            serde_json::from_str(&copied.expect("the copy landed")).expect("the copy is JSON");
        assert_eq!(json["title"], "Add OAuth");
        assert_eq!(json["description"], "Sign in with Google.");
        assert_eq!(
            json["spec"], spec,
            "the spec is read from the store, not taken off the selection"
        );
        assert_eq!(json["context"]["tags"], serde_json::json!([]));
        assert_eq!(json["context"]["folders"], serde_json::json!([]));
        cx.update(|_, cx| {
            assert_eq!(
                details.read(cx).copied,
                Some(Copied::Task),
                "the pane says so beside the control that copied"
            );
        });
    }

    /// The description's copy control copies the description on its own. It
    /// stays hidden until the description is hovered, and it is found here by
    /// its selector, which needs no hover to be laid out; it must not open the
    /// editor the description itself opens on a click.
    #[gpui::test]
    fn the_description_copy_control_copies_the_description(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (store, _runtime, _task) = store_with_task(cx, Some("Sign in with Google."), None);
        let (details, cx) = cx.add_window_view(|_, cx| TaskDetails::new(store, cx));
        cx.update(|_, cx| {
            details.update(cx, |details, cx| {
                details.selected = Some(feature("Add OAuth", Some("Sign in with Google.")));
                cx.notify();
            });
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));

        let copy = cx
            .debug_bounds("details-copy-description")
            .expect("the description carries a copy control");
        cx.simulate_click(copy.center(), gpui::Modifiers::none());

        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some("Sign in with Google.".to_string()),
            "the description alone is copied"
        );
        cx.update(|_, cx| {
            let details = details.read(cx);
            assert_eq!(details.copied, Some(Copied::Description));
            assert!(
                !details.editing_description,
                "copying is not the click that opens the editor"
            );
        });

        // The note comes down on its own: a copy reads as done once, not as a
        // permanent state of the pane.
        cx.executor().allow_parking();
        cx.executor().advance_clock(COPIED_HINT_WINDOW);
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(details.read(cx).copied, None);
        });
    }

    /// The copy is the pane as data: what a reader sees, in the shape the
    /// four fields ask for. The tag list is the chips (direct tags in their
    /// own order, then the inferred ones, sorted and never repeated), and
    /// `folders` names the directory-backed tags among them, so the folder
    /// icon a chip carries has a counterpart in the data.
    #[test]
    fn the_copy_json_is_the_pane_read_as_data() {
        let mut task = feature("Add OAuth", Some("Sign in with Google."));
        task.spec = Some("# Add OAuth".to_string());
        task.direct_tags = vec!["about-me".to_string()];
        task.inferred_tags = vec!["taskstream".to_string(), "about-me".to_string()];
        let project_tags: std::collections::HashSet<String> =
            ["about-me".to_string()].into_iter().collect();

        let json: serde_json::Value =
            serde_json::from_str(&task_json(&task, &project_tags)).expect("the copy is JSON");
        assert_eq!(json["title"], "Add OAuth");
        assert_eq!(json["description"], "Sign in with Google.");
        assert_eq!(json["spec"], "# Add OAuth");
        assert_eq!(
            json["context"]["tags"],
            serde_json::json!(["about-me", "taskstream"])
        );
        assert_eq!(json["context"]["folders"], serde_json::json!(["about-me"]));
    }

    /// A task with no description and no spec keeps both keys, as `null`: the
    /// shape is what a reader or a tool parses, so it does not move with the
    /// task's contents.
    #[test]
    fn the_copy_json_keeps_the_keys_a_task_has_no_value_for() {
        let task = feature("Add OAuth", None);
        let json: serde_json::Value =
            serde_json::from_str(&task_json(&task, &std::collections::HashSet::new()))
                .expect("the copy is JSON");
        assert!(json["description"].is_null());
        assert!(json["spec"].is_null());
        assert_eq!(json["context"]["tags"], serde_json::json!([]));
        assert_eq!(json["context"]["folders"], serde_json::json!([]));
    }
}
