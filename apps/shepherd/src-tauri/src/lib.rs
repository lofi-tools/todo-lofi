//! Shepherd's desktop shell.
//!
//! This crate owns the Tauri window, the invoke commands and the event channel.
//! Task behaviour lives in `shep-core`; the shell never holds a second copy
//! of the state model.

mod attachments;
mod attention;
mod bridge;
mod codex_harness;
mod config_files;
#[cfg(any(test, debug_assertions))]
mod dev_harness;
mod diagnostics;
mod file_actions;
mod file_watch;
mod harness_discovery;
mod keybindings;
mod orphan_process;
mod preview_annotations;
mod preview_server;
mod project_environment;
mod pty_terminal;
mod settings;
#[cfg(unix)]
mod shell_integration;
#[cfg(unix)]
pub mod setup_terminal;
mod skills;
pub use shep_terminal_renderer as terminal_screen;

use std::path::PathBuf;

use agent_harness::codex::CodexTier;
use agent_harness::settings::AgentSettings;
use shep_core::harness::HarnessFactory;
use tauri::Manager;

#[cfg(target_os = "macos")]
fn align_window_controls(window: &tauri::WebviewWindow) -> Result<(), Box<dyn std::error::Error>> {
    use objc2_app_kit::{NSView, NSWindow, NSWindowButton};
    use objc2_foundation::NSPoint;

    let native_window = std::ptr::NonNull::new(window.ns_window()?.cast::<NSWindow>())
        .ok_or("missing native window")?;
    let content_view = std::ptr::NonNull::new(window.ns_view()?.cast::<NSView>())
        .ok_or("missing native content view")?;
    // The CSS workspace header is 42 points high; convert its centre into each
    // button's superview because AppKit and the webview use different origins.
    unsafe {
        let native_window = native_window.as_ref();
        let content_view = content_view.as_ref();
        let content_bounds = content_view.convertRect_toView(content_view.bounds(), None);
        let header_center = content_bounds.origin.y + content_bounds.size.height - 21.0;
        let close = native_window
            .standardWindowButton(NSWindowButton::CloseButton)
            .ok_or("missing native close button")?;
        let minimize = native_window
            .standardWindowButton(NSWindowButton::MiniaturizeButton)
            .ok_or("missing native minimize button")?;
        let zoom = native_window
            .standardWindowButton(NSWindowButton::ZoomButton)
            .ok_or("missing native zoom button")?;
        let spacing = minimize.frame().origin.x - close.frame().origin.x;
        if spacing <= 0.0 {
            return Err("invalid native window button spacing".into());
        }
        let mut largest_offset = 0.0_f64;
        for (index, button) in [close, minimize, zoom].iter().enumerate() {
            let parent = button.superview().ok_or("window button has no superview")?;
            let position = parent.convertPoint_fromView(NSPoint::new(0.0, header_center), None);
            let frame = button.frame();
            button.setFrameOrigin(NSPoint::new(
                14.0 + spacing * index as f64,
                position.y - frame.size.height / 2.0,
            ));
            let placed = button.convertRect_toView(button.bounds(), None);
            let center = placed.origin.y + placed.size.height / 2.0;
            largest_offset = largest_offset.max((center - header_center).abs());
        }
        if largest_offset > 0.5 {
            return Err(format!(
                "native window controls are {largest_offset:.1} points from the header centre"
            )
            .into());
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn schedule_window_control_alignment(window: &tauri::WebviewWindow) {
    let target = window.clone();
    if let Err(error) = window.run_on_main_thread(move || {
        if let Err(error) = align_window_controls(&target) {
            tracing::warn!(%error, "could not align native window controls");
        }
    }) {
        tracing::warn!(%error, "could not schedule native window control alignment");
    }
}

fn codex_factory(
    data_directory: &std::path::Path,
    configured: Option<&std::path::Path>,
) -> (Box<dyn HarnessFactory>, Option<PathBuf>, bool) {
    let probe_directory = std::env::current_dir().unwrap_or_else(|_| data_directory.to_path_buf());
    let detection =
        tauri::async_runtime::block_on(agent_harness::codex::detect(configured, &probe_directory));
    match &detection.install {
        Some(install) => {
            tracing::info!("{}", detection.summary());
            let program =
                (install.probe.tier == CodexTier::AppServer).then(|| install.program.clone());
            (
                Box::new(codex_harness::CodexHarnessFactory::new(install)),
                program,
                true,
            )
        }
        None => {
            tracing::warn!("{}", detection.summary());
            (
                Box::new(codex_harness::MissingCodexFactory::new(
                    detection.summary(),
                    detection.failure_kind(),
                )),
                None,
                false,
            )
        }
    }
}

/// Build and run the window. A startup failure is returned so `main` can report
/// it and exit with a non-zero status.
pub fn run() -> Result<(), tauri::Error> {
    let builder = tauri::Builder::default().plugin(
        tauri::plugin::Builder::<_, ()>::new("preview-annotation")
            .js_init_script_on_all_frames(include_str!("../../ui/src/preview-annotation.js"))
            .build(),
    );
    #[cfg(target_os = "macos")]
    let builder = {
        use tauri::menu::{Menu, MenuItem, MenuItemKind};

        const QUIT_MENU_ITEM: &str = "shepherd-quit";
        const CLOSE_FILE_MENU_ITEM: &str = "shepherd-close-file";
        const CLOSE_WINDOW_MENU_ITEM: &str = "shepherd-close-window";

        builder
            .menu(|app| {
                let menu = Menu::default(app)?;
                let mut items = menu.items()?.into_iter();
                let Some(MenuItemKind::Submenu(application)) = items.next() else {
                    return Err(std::io::Error::other("missing macOS application menu").into());
                };
                let Some(MenuItemKind::Predefined(quit)) = application.items()?.pop() else {
                    return Err(std::io::Error::other("missing macOS quit menu item").into());
                };

                // AppKit's Quit role terminates before the window can confirm and shut down.
                let guarded_quit =
                    MenuItem::with_id(app, QUIT_MENU_ITEM, quit.text()?, true, Some("Cmd+Q"))?;
                application.remove(&quit)?;
                application.append(&guarded_quit)?;

                // AppKit would consume Command+W before the terminal shortcut reached the webview.
                for item in items {
                    let MenuItemKind::Submenu(submenu) = item else {
                        continue;
                    };
                    let id = match submenu.text()?.as_str() {
                        "File" => CLOSE_FILE_MENU_ITEM,
                        "Window" => CLOSE_WINDOW_MENU_ITEM,
                        _ => continue,
                    };
                    let Some(MenuItemKind::Predefined(close)) = submenu.items()?.pop() else {
                        return Err(std::io::Error::other("missing macOS close menu item").into());
                    };
                    let guarded_close =
                        MenuItem::with_id(app, id, close.text()?, true, None::<&str>)?;
                    submenu.remove(&close)?;
                    submenu.append(&guarded_close)?;
                }
                Ok(menu)
            })
            .on_menu_event(|app, event| {
                if (event.id() == QUIT_MENU_ITEM
                    || event.id() == CLOSE_FILE_MENU_ITEM
                    || event.id() == CLOSE_WINDOW_MENU_ITEM)
                    && let Some(window) = app.get_webview_window("main")
                    && let Err(error) = window.close()
                {
                    tracing::error!(%error, "could not request window close from the Quit menu");
                }
            })
    };

    let builder = builder
        .on_page_load(|_webview, _payload| {
            #[cfg(target_os = "macos")]
            if _webview.label() == "main"
                && _payload.event() == tauri::webview::PageLoadEvent::Finished
            {
                if let Some(window) = _webview.get_webview_window("main") {
                    schedule_window_control_alignment(&window);
                }
            }
        })
        .on_window_event(|_window, _event| {
            #[cfg(target_os = "macos")]
            if _window.label() == "main"
                && matches!(
                    _event,
                    tauri::WindowEvent::Resized(_)
                        | tauri::WindowEvent::Focused(true)
                        | tauri::WindowEvent::ScaleFactorChanged { .. }
                )
            {
                if let Some(window) = _window.get_webview_window("main") {
                    schedule_window_control_alignment(&window);
                }
            }
        })
        .setup(|app| {
            #[cfg(target_os = "macos")]
            if let Some(window) = app.get_webview_window("main") {
                schedule_window_control_alignment(&window);
            }
            let override_directory = cfg!(debug_assertions)
                .then(|| std::env::var_os("SHEPHERD_DEV_DATA_DIR"))
                .flatten()
                .filter(|path| !path.is_empty());
            #[cfg(debug_assertions)]
            let dev_factory =
                dev_harness::factory(app, override_directory.as_deref().map(std::path::Path::new))?;
            #[cfg(not(debug_assertions))]
            let dev_factory: Option<Box<dyn HarnessFactory>> = None;
            let data_directory = match &override_directory {
                Some(path) => PathBuf::from(path),
                None => app.path().app_data_dir()?,
            };
            app.manage(diagnostics::DiagnosticLog::new(
                data_directory.join("logs/errors.jsonl"),
            ));
            let config_directory = app.path().app_config_dir()?;
            let preference_directory = if override_directory.is_some() {
                &data_directory
            } else {
                &config_directory
            };
            let preferences = settings::Settings::new(preference_directory.join("settings.json"));
            tauri::async_runtime::block_on(preferences.reload());
            let terminals = bridge::TerminalHost::new(preferences.clone());
            let agents = if override_directory.is_some() {
                AgentSettings::read(&config_directory.join("settings.json"))
            } else {
                Ok(tauri::async_runtime::block_on(preferences.agent_settings()))
            };
            if let Err(error) = &agents {
                tracing::warn!(%error, "could not load Shepherd configuration");
            }
            let (
                harness_factory,
                codex_program,
                codex_detected,
                opencode_launch,
                pi_configured,
                claude_configured,
                antigravity_launch,
                freebuff_configured,
                freebuff_reason,
            ): (Box<dyn HarnessFactory>, _, _, _, _, _, _, _, _) = match dev_factory {
                Some(factory) => (factory, None, false, None, false, false, None, false, None),
                None => {
                    let codex_path =
                        agents
                            .as_ref()
                            .map_err(ToString::to_string)
                            .and_then(|settings| {
                                settings
                                    .executable("agents.codex.executable")
                                    .map_err(|error| error.to_string())
                            });
                    if let Err(error) = &codex_path {
                        tracing::warn!(%error, "could not load Codex configuration");
                    }
                    let (codex, codex_program, codex_detected) = codex_factory(
                        &data_directory,
                        codex_path.as_ref().ok().and_then(Option::as_deref),
                    );
                    let (opencode, pi, claude) = match &agents {
                        Ok(settings) => (
                            agent_harness::opencode::configured_launch(settings),
                            settings.command("agents.pi"),
                            settings.command("agents.claude"),
                        ),
                        Err(error) => {
                            let report = error.to_string();
                            (
                                Err(agent_harness::HarnessError::Protocol(report.clone())),
                                Err(agent_harness::HarnessError::Protocol(report.clone())),
                                Err(agent_harness::HarnessError::Protocol(report)),
                            )
                        }
                    };
                    if let Err(error) = &opencode {
                        tracing::warn!(%error, "could not load OpenCode configuration");
                    }
                    if let Err(error) = &pi {
                        tracing::warn!(%error, "could not load Pi configuration");
                    }
                    if let Err(error) = &claude {
                        tracing::warn!(%error, "could not load Claude Code configuration");
                    }
                    let antigravity = match &agents {
                        Ok(settings) => agent_harness::acp::discover_antigravity(
                            settings,
                            std::env::var_os("PATH")
                                .as_deref()
                                .unwrap_or_else(|| std::ffi::OsStr::new("")),
                            std::env::var_os("HOME")
                                .as_deref()
                                .map(std::path::Path::new),
                            std::env::var_os("USER").as_deref(),
                        ),
                        Err(error) => Err(agent_harness::HarnessError::Protocol(error.to_string())),
                    };
                    if let Err(error) = &antigravity {
                        tracing::warn!(%error, "could not load Antigravity configuration");
                    }
                    let antigravity_launch = antigravity.as_ref().ok().cloned().flatten();
                    let (freebuff, freebuff_configured, freebuff_reason) = match &agents {
                        Ok(settings) => match agent_harness::freebuff::discover_from_settings(
                            settings,
                            std::env::var_os("PATH")
                                .as_deref()
                                .unwrap_or_else(|| std::ffi::OsStr::new("")),
                        ) {
                            Ok(discovery) => {
                                let configured = discovery.install.is_some();
                                let reason = if configured {
                                    None
                                } else {
                                    Some(discovery.summary())
                                };
                                (
                                    Ok(discovery.install.map(|install| install.executable)),
                                    configured,
                                    reason,
                                )
                            }
                            Err(error) => {
                                let reason = error.to_string();
                                (Err(error), false, Some(reason))
                            }
                        },
                        Err(error) => {
                            let reason = error.to_string();
                            (
                                Err(agent_harness::HarnessError::Protocol(reason.clone())),
                                false,
                                Some(reason),
                            )
                        }
                    };
                    if let Err(error) = &freebuff {
                        tracing::warn!(%error, "could not load Freebuff configuration");
                    }
                    let opencode_launch = opencode.as_ref().ok().cloned().flatten();
                    let pi_configured = matches!(&pi, Ok(Some(_)));
                    let claude_configured = matches!(&claude, Ok(Some(_)));
                    (
                        Box::new(codex_harness::DesktopHarnessFactory {
                            codex,
                            opencode,
                            pi,
                            claude,
                            antigravity,
                            freebuff,
                            settings: agents.as_ref().cloned().map_err(ToString::to_string),
                            terminals: std::sync::Arc::new(terminals.clone()),
                        }),
                        codex_program,
                        codex_detected,
                        opencode_launch,
                        pi_configured,
                        claude_configured,
                        antigravity_launch,
                        freebuff_configured,
                        freebuff_reason,
                    )
                }
            };
            let mut state = tauri::async_runtime::block_on(bridge::ShellState::load(
                &data_directory,
                harness_factory,
                terminals,
            ))?;
            state.codex_program = codex_program;
            state.codex_detected = codex_detected;
            state.opencode_launch = opencode_launch;
            state.pi_configured = pi_configured;
            state.claude_configured = claude_configured;
            state.antigravity_launch = antigravity_launch;
            state.freebuff_configured = freebuff_configured;
            state.freebuff_reason = freebuff_reason;
            state.start_event_pump();
            app.manage(state);
            app.manage(harness_discovery::HarnessDiscovery::load(
                data_directory.join("harness-discovery.json"),
            ));
            app.manage(keybindings::KeybindingSettings::new(
                preference_directory.join("keymap.json"),
            ));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            diagnostics::record_diagnostic,
            diagnostics::diagnostic_history,
            keybindings::command_registry,
            keybindings::set_keybinding,
            bridge::commands::agent_availability,
            bridge::commands::detected_harnesses,
            bridge::commands::cached_harness_discovery,
            bridge::commands::refresh_harness_discovery,
            bridge::commands::agent_skills,
            bridge::commands::add_project,
            bridge::commands::set_project_preview_url,
            bridge::commands::project_environment,
            bridge::commands::save_project_environment,
            bridge::commands::open_project_preview,
            bridge::commands::discover_preview_urls,
            bridge::commands::start_preview_servers,
            bridge::commands::stop_project_terminals,
            bridge::commands::open_project_annotation_wrapper,
            bridge::commands::validate_preview_annotations,
            bridge::commands::attachment_limit,
            bridge::commands::save_preview_screenshot,
            bridge::commands::save_prompt_file,
            bridge::commands::create_draft,
            bridge::commands::start_task,
            bridge::commands::set_draft_agent,
            bridge::commands::switch_task_agent,
            bridge::commands::opencode_configured,
            bridge::commands::pi_configured,
            bridge::commands::claude_configured,
            bridge::commands::freebuff_availability,
            bridge::commands::delete_task,
            bridge::commands::send_prompt,
            bridge::commands::set_task_options,
            bridge::commands::set_codex_model,
            bridge::commands::retry_task_branch,
            bridge::commands::set_session_mode,
            bridge::commands::resolve_approval,
            bridge::commands::answer_question,
            bridge::commands::project_approvals,
            bridge::commands::reset_approval_grant,
            bridge::commands::cancel_task,
            bridge::commands::compact_task,
            bridge::commands::quit,
            bridge::commands::project_list,
            bridge::commands::reorder_projects,
            bridge::commands::project_remote,
            bridge::commands::sidebar_checkout,
            bridge::commands::project_scan,
            bridge::commands::local_codex_available,
            bridge::commands::local_codex_projects,
            bridge::commands::codex_project_models,
            bridge::commands::opencode_project_modes,
            bridge::commands::opencode_project_models,
            bridge::commands::antigravity_project_options,
            bridge::commands::task_list,
            bridge::commands::pool_status,
            bridge::commands::pool_reorder_slots,
            bridge::commands::pool_set_slot_enabled,
            bridge::commands::pool_correct_quota,
            bridge::commands::pool_clear_cooldown,
            bridge::commands::pool_force_slot,
            bridge::commands::pool_clear_force,
            bridge::commands::pool_apply_catalog,
            bridge::commands::pool_generated_catalog,
            bridge::commands::pool_add_slot,
            bridge::commands::task_workspace,
            bridge::commands::reserve_task_search,
            bridge::commands::search_tasks,
            bridge::commands::cancel_task_search,
            bridge::commands::save_workspace_layout,
            bridge::commands::review_file_diff,
            bridge::commands::review_snapshot,
            bridge::commands::review_task,
            bridge::commands::review_task_lists,
            bridge::commands::archive_reviewed,
            settings::reload_settings,
            settings::set_setting,
            bridge::commands::set_terminal_appearance,
            attention::notify_task_needs_input,
            bridge::commands::git_file_diff,
            bridge::commands::git_snapshot,
            bridge::commands::list_files,
            bridge::commands::read_workspace_file,
            bridge::commands::act_on_workspace_file,
            bridge::commands::watch_workspace_files,
            bridge::commands::unwatch_workspace_files,
            bridge::commands::reserve_file_search,
            bridge::commands::search_workspace_files,
            bridge::commands::cancel_file_search,
            bridge::commands::mutate_git,
            bridge::commands::sync_git,
            bridge::commands::terminal_layout,
            bridge::commands::save_terminal_layout,
            bridge::commands::save_inspector_tab,
            bridge::commands::terminal_list,
            bridge::commands::promote_terminal,
            bridge::commands::inspect_previous_processes,
            bridge::commands::stop_previous_process,
            bridge::commands::archived_worktree_issues,
            bridge::commands::start_terminal,
            bridge::commands::terminal_command_states,
            bridge::commands::setup_runs,
            bridge::commands::agent_launches,
            bridge::commands::open_setup_terminal,
            bridge::commands::start_freebuff_terminal,
            bridge::commands::restart_terminal,
            bridge::commands::search_terminal,
            bridge::commands::terminal_scroll,
            bridge::commands::terminal_follow_output,
            bridge::commands::terminal_write,
            bridge::commands::open_terminal_link,
            bridge::commands::terminal_resize,
            bridge::commands::close_terminal,
            bridge::commands::acknowledge_terminal_frame,
            bridge::commands::unsubscribe_terminal,
            bridge::commands::subscribe_terminal,
            bridge::commands::subscribe,
            #[cfg(all(debug_assertions, feature = "desktop-codex-smoke"))]
            dev_harness::finish_codex_smoke,
            #[cfg(all(debug_assertions, feature = "desktop-codex-smoke"))]
            dev_harness::trigger_codex_smoke_exit,
        ]);

    let context = tauri::generate_context!();
    #[cfg(all(target_os = "macos", debug_assertions))]
    if std::env::var("SHEPHERD_DEV_BACKGROUND_SMOKE").as_deref() == Ok("1") {
        if !std::env::var_os("SHEPHERD_DEV_DATA_DIR").is_some_and(|path| !path.is_empty()) {
            return Err(std::io::Error::other("Background smoke requires isolated data").into());
        }
        if context
            .config()
            .app
            .windows
            .iter()
            .any(|window| window.visible || window.focus || window.focusable)
        {
            return Err(std::io::Error::other("Background smoke requires hidden windows").into());
        }
        let mut app = builder.build(context)?;
        // Tao activates regular apps before Tauri runs setup.
        app.set_activation_policy(tauri::ActivationPolicy::Prohibited);
        app.run(|_, _| {});
        return Ok(());
    }
    builder.run(context)
}
