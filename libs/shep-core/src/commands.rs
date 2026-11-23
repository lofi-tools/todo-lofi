//! Commands a shell may send and the typed result of each one.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use shep_harness_core::{ApprovalId, Decision, PromptInput};

use crate::projects::ProjectId;
use crate::snapshots::{ProjectList, TaskList, TaskWorkspace};
use crate::tasks::{Agent, TaskId};

#[derive(Clone, Debug)]
pub enum Command {
    AddProject {
        path: PathBuf,
    },
    SetProjectPreviewUrl {
        project_id: ProjectId,
        url: String,
    },
    CreateDraft {
        project_id: ProjectId,
        title: String,
        agent: Agent,
    },
    StartTask {
        project_id: ProjectId,
        agent: Agent,
        input: PromptInput,
    },
    SetDraftAgent {
        task_id: TaskId,
        agent: Agent,
    },
    SwitchTaskAgent {
        task_id: TaskId,
        agent: Agent,
    },
    DiscardDraft {
        task_id: TaskId,
    },
    DeleteTask {
        task_id: TaskId,
        remove_worktree: bool,
    },
    SendPrompt {
        task_id: TaskId,
        input: PromptInput,
    },
    SetTaskOptions {
        task_id: TaskId,
        model: Option<String>,
        mode: Option<String>,
    },
    SetCodexModel {
        task_id: TaskId,
        options: shep_harness_core::CodexTurnOptions,
        label: String,
    },
    RetryTaskBranch {
        task_id: TaskId,
    },
    SetSessionMode {
        task_id: TaskId,
        mode: String,
    },
    ResolveApproval {
        task_id: TaskId,
        approval_id: ApprovalId,
        decision: Decision,
    },
    AnswerQuestion {
        task_id: TaskId,
        question_id: String,
        answer: String,
    },
    CancelTask {
        task_id: TaskId,
    },
    CompactTask {
        task_id: TaskId,
    },
    ReviewTask {
        task_id: TaskId,
        action: ReviewAction,
    },
    ArchiveReviewed {
        task_ids: Vec<TaskId>,
    },
    Quit {
        force: bool,
    },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ReviewAction {
    Approve,
    Archive,
    ArchiveConversation {
        #[serde(default, rename = "confirmationToken")]
        confirmation_token: Option<String>,
        #[serde(skip)]
        keep_worktree: bool,
    },
    Reopen,
    SendNote { text: String },
    SendQueuedNote,
    RemoveQueuedNote,
}

#[allow(
    clippy::large_enum_variant,
    reason = "command results carry workspace snapshots directly"
)]
#[derive(Clone, Debug)]
pub enum CommandResult {
    ProjectList(ProjectList),
    TaskList(TaskList),
    TaskWorkspace(TaskWorkspace),
    Quit(QuitSummary),
    Ack,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuitSummary {
    pub interrupted_tasks: usize,
    pub live_terminals: usize,
}
