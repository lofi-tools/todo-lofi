#![allow(clippy::too_many_lines)]

use std::sync::Arc;
use std::time::Duration;

use shep_harness_core::{DeltaKind, HarnessEvent, ItemId, SessionApproval};
use tokio::sync::mpsc;

use shep_core::harness::HarnessSession;
use shep_core::test_support::TestRepository;
use shep_core::{Agent, Core, CoreError, Event, Project, Task, TaskId};
use shep_store::test_support::LateHarness;

#[tokio::test]
async fn agent_event_wakeups_cover_multiple_sessions_and_buffered_events()
-> Result<(), Box<dyn std::error::Error>> {
    let mut core = Core::new();
    let mut senders = Vec::new();
    let mut ids = Vec::new();
    for index in 0..3 {
        let (sender, events) = mpsc::unbounded_channel();
        let id = TaskId::new(format!("task-{index}"));
        core.sessions.insert(
            id.clone(),
            HarnessSession::new(Box::new(LateHarness {
                events,
                approvals: Vec::new(),
                prompts: None,
                mode: None,
            })),
        );
        senders.push(sender);
        ids.push(id);
    }
    let [first, middle, last] = senders.as_slice() else {
        return Err("expected three senders".into());
    };
    let [first_id, middle_id, last_id] = ids.as_slice() else {
        return Err("expected three sessions".into());
    };
    let notify = Arc::new(tokio::sync::Notify::new());
    core.arm_agent_events(&notify);
    middle.send(HarnessEvent::Delta {
        item_id: ItemId::new("middle"),
        kind: DeltaKind::Message,
        text: "first".into(),
        stream_permit: None,
    })?;
    tokio::time::timeout(Duration::from_secs(1), notify.notified()).await?;
    let events = core
        .sessions
        .get_mut(middle_id)
        .ok_or("missing session")?
        .pump();
    assert_eq!(events.len(), 1);
    first.send(HarnessEvent::Delta {
        item_id: ItemId::new("first"),
        kind: DeltaKind::Message,
        text: "buffered".into(),
        stream_permit: None,
    })?;
    core.arm_agent_events(&notify);
    tokio::time::timeout(Duration::from_secs(1), notify.notified()).await?;
    assert_eq!(
        core.sessions
            .get_mut(first_id)
            .ok_or("missing session")?
            .pump()
            .len(),
        1
    );
    core.arm_agent_events(&notify);
    last.send(HarnessEvent::Delta {
        item_id: ItemId::new("last"),
        kind: DeltaKind::Message,
        text: "last".into(),
        stream_permit: None,
    })?;
    tokio::time::timeout(Duration::from_secs(1), notify.notified()).await?;
    assert_eq!(
        core.sessions
            .get_mut(last_id)
            .ok_or("missing session")?
            .pump()
            .len(),
        1
    );
    Ok(())
}

#[tokio::test]
async fn queued_stream_events_hold_their_capacity_until_folded()
-> Result<(), Box<dyn std::error::Error>> {
    let capacity = Arc::new(tokio::sync::Semaphore::new(1));
    let permit = capacity.clone().acquire_owned().await?;
    let (sender, events) = mpsc::unbounded_channel();
    let id = TaskId::new("capacity");
    let mut core = Core::new();
    core.sessions.insert(
        id.clone(),
        HarnessSession::new(Box::new(LateHarness {
            events,
            approvals: Vec::new(),
            prompts: None,
            mode: None,
        })),
    );
    sender.send(HarnessEvent::Delta {
        item_id: ItemId::new("held"),
        kind: DeltaKind::Message,
        text: "held".into(),
        stream_permit: Some(Arc::new(permit)),
    })?;
    assert_eq!(capacity.available_permits(), 0);
    let mut drained = core.sessions.get_mut(&id).ok_or("missing session")?.pump();
    assert_eq!(drained.len(), 1);
    assert_eq!(
        capacity.available_permits(),
        0,
        "a drained event must keep its capacity until it is folded"
    );
    drained.clear();
    assert_eq!(
        capacity.available_permits(),
        1,
        "folding an event must release its capacity"
    );
    Ok(())
}

#[tokio::test]
async fn background_batches_are_fair_and_preserve_all_agent_events()
-> Result<(), Box<dyn std::error::Error>> {
    let mut core = Core::new();
    let (busy_sender, busy_events) = mpsc::unbounded_channel();
    let (other_sender, other_events) = mpsc::unbounded_channel();
    let busy = TaskId::new("busy");
    let other = TaskId::new("other");
    for (id, events) in [(busy.clone(), busy_events), (other.clone(), other_events)] {
        core.sessions.insert(
            id,
            HarnessSession::new(Box::new(LateHarness {
                events,
                approvals: Vec::new(),
                prompts: None,
                mode: None,
            })),
        );
    }
    let count = shep_core::harness::MAX_EVENTS_PER_PUMP * 2 + 1;
    for index in 0..count {
        busy_sender.send(HarnessEvent::Delta {
            item_id: ItemId::new("busy"),
            kind: DeltaKind::Message,
            text: format!("{index},"),
            stream_permit: None,
        })?;
    }
    other_sender.send(HarnessEvent::Delta {
        item_id: ItemId::new("other"),
        kind: DeltaKind::Message,
        text: "other".into(),
        stream_permit: None,
    })?;
    let notify = Arc::new(tokio::sync::Notify::new());
    core.arm_agent_events(&notify);
    tokio::time::timeout(Duration::from_secs(1), notify.notified()).await?;
    let first = core
        .sessions
        .get_mut(&busy)
        .ok_or("missing busy session")?
        .pump();
    assert_eq!(first.len(), shep_core::harness::MAX_EVENTS_PER_PUMP);
    assert_eq!(
        core.sessions
            .get_mut(&other)
            .ok_or("missing other session")?
            .pump()
            .len(),
        1
    );
    let mut received = first;
    loop {
        core.arm_agent_events(&notify);
        if received.len() == count {
            break;
        }
        tokio::time::timeout(Duration::from_secs(1), notify.notified()).await?;
        received.extend(
            core.sessions
                .get_mut(&busy)
                .ok_or("missing busy session")?
                .pump(),
        );
    }
    let chunks: Vec<_> = received
        .into_iter()
        .filter_map(|event| match event {
            HarnessEvent::Delta { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(
        chunks,
        (0..count)
            .map(|index| format!("{index},"))
            .collect::<Vec<_>>()
    );
    Ok(())
}

#[tokio::test]
async fn live_grants_are_listed_and_reset_by_project_and_task()
-> Result<(), Box<dyn std::error::Error>> {
    let directory = TestRepository::new()?;
    let project = Project::new(directory.path().join("project"));
    let other_project = Project::new(directory.path().join("other"));
    let mut core = Core::new();
    core.projects.insert(project.id.clone(), project.clone());
    core.projects
        .insert(other_project.id.clone(), other_project.clone());
    let approval = SessionApproval {
        id: "grant".into(),
        title: "Run tests".into(),
        arguments: serde_json::json!({"command": "cargo test"}),
        paths: Vec::new(),
    };
    let mut launch = |project: &Project, title: &str| {
        let mut task = Task::draft(project.id.clone(), title, &project.path);
        task.agent = Agent::Claude;
        let task_id = task.id.clone();
        let (sender, events) = mpsc::unbounded_channel();
        core.tasks.insert(task_id.clone(), task);
        core.sessions.insert(
            task_id.clone(),
            HarnessSession::new(Box::new(LateHarness {
                events,
                approvals: vec![approval.clone()],
                prompts: None,
                mode: None,
            })),
        );
        (task_id, sender)
    };
    let (first, _first_events) = launch(&project, "First chat");
    let (second, second_events) = launch(&project, "Second chat");
    let (other, _other_events) = launch(&other_project, "Other project chat");

    let grants = core.project_approvals(&project.id).await?;
    assert_eq!(grants.sessions.len(), 2);
    assert!(
        grants
            .sessions
            .iter()
            .any(|grant| grant.task_id == first.as_str() && grant.task_title == "First chat")
    );
    assert!(matches!(
        core.reset_approval_grant(&project.id, "grant", Some(&other))
            .await,
        Err(CoreError::TaskNotFound { .. })
    ));
    core.reset_approval_grant(&project.id, "grant", Some(&first))
        .await?;
    let grants = core.project_approvals(&project.id).await?;
    assert_eq!(
        grants.sessions.first().map(|grant| grant.task_id.as_str()),
        Some(second.as_str())
    );
    assert_eq!(grants.sessions.len(), 1);
    assert_eq!(
        core.project_approvals(&other_project.id)
            .await?
            .sessions
            .len(),
        1
    );
    core.drain_events();

    second_events.send(HarnessEvent::Exited {
        code: Some(0),
        stderr: String::new(),
    })?;
    core.pump().await?;
    assert!(
        core.project_approvals(&project.id)
            .await?
            .sessions
            .is_empty()
    );
    assert!(core.drain_events().iter().any(|event| matches!(
        event, Event::ProjectApprovalsChanged { project_id } if *project_id == project.id
    )));
    Ok(())
}
