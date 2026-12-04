use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use agent_harness::settings::AgentSettings;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tauri::State;
use tokio::sync::Mutex;

use crate::bridge::{BridgeError, ShellState};
use crate::config_files::{backup_path, encode_json, read_optional, write_atomic};

pub use shep_terminal_renderer::DEFAULT_SCROLLBACK;
pub const DEFAULT_ATTACHMENT_BYTES: usize = 50_000_000;
const MAX_SCROLLBACK: u64 = 100_000;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PreviewService {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub port_variable: Option<String>,
}

pub(crate) fn preview_url_template(input: &str, port: u16) -> Option<tauri::Url> {
    if input.contains("${PORT}") {
        if input.matches("${PORT}").count() != 1 || !input.contains(":${PORT}") {
            return None;
        }
        let replaced = input.replace("${PORT}", &port.to_string());
        let url = shep_core::projects::parse_preview_url(&replaced)?;
        if url.port_or_known_default() != Some(port) {
            return None;
        }
        Some(url)
    } else {
        shep_core::projects::parse_preview_url(input)
    }
}

fn valid_preview_servers(value: &Value) -> bool {
    let Ok(servers) = serde_json::from_value::<Vec<PreviewService>>(value.clone()) else {
        return false;
    };
    let mut names = std::collections::BTreeSet::new();
    let mut ports = std::collections::BTreeSet::new();
    servers.len() <= 8
        && servers.iter().all(|server| {
            !server.name.trim().is_empty()
                && server.name.len() <= 128
                && names.insert(&server.name)
                && !server.command.trim().is_empty()
                && server.command.len() <= 65_536
                && !server.command.contains('\0')
                && server.port_variable.as_ref().is_none_or(|name| {
                    (name == "PORT" || name.ends_with("_PORT"))
                        && name.len() <= 64
                        && name.bytes().all(|byte| {
                            byte == b'_' || byte.is_ascii_uppercase() || byte.is_ascii_digit()
                        })
                        && ports.insert(name)
                })
        })
}

#[derive(Deserialize)]
struct ModelPreferences {
    model: Option<String>,
    effort: Option<String>,
    #[serde(default)]
    fallbacks: Vec<ModelFallback>,
}

#[derive(Deserialize)]
struct ModelFallback {
    agent: shep_core::Agent,
    model: String,
    effort: Option<String>,
}

fn valid_model_preferences(value: &Value) -> bool {
    let Ok(preferences) =
        serde_json::from_value::<BTreeMap<String, ModelPreferences>>(value.clone())
    else {
        return false;
    };
    fn valid_text(text: &str) -> bool {
        !text.trim().is_empty() && text.len() <= 512 && !text.contains('\0')
    }
    fn valid_model(agent: shep_core::Agent, model: &str) -> bool {
        valid_text(model)
            && (agent != shep_core::Agent::Pi
                || model.split_once('/').is_some_and(|(provider, id)| {
                    !provider.trim().is_empty() && !id.trim().is_empty()
                }))
    }
    preferences.iter().all(|(agent, preferences)| {
        let Some(agent) = shep_core::Agent::parse(agent) else {
            return false;
        };
        agent != shep_core::Agent::Freebuff
            && preferences
                .model
                .as_deref()
                .is_none_or(|model| valid_model(agent, model))
            && preferences
                .effort
                .as_deref()
                .is_none_or(|effort| agent == shep_core::Agent::Codex && valid_text(effort))
            && preferences.fallbacks.iter().all(|entry| {
                entry.agent != shep_core::Agent::Freebuff
                    && valid_model(entry.agent, &entry.model)
                    && entry.effort.as_deref().is_none_or(|effort| {
                        entry.agent == shep_core::Agent::Codex && valid_text(effort)
                    })
            })
    })
}

#[derive(Clone, Copy, Deserialize)]
pub enum SettingKey {
    #[serde(rename = "agents.priority")]
    AgentPriority,
    #[serde(rename = "agents.model_preferences")]
    AgentModelPreferences,
    #[serde(rename = "onboarding.completed")]
    OnboardingCompleted,
    #[serde(rename = "theme")]
    Theme,
    #[serde(rename = "appearance.density")]
    Density,
    #[serde(rename = "tasks.show_archived")]
    ShowArchived,
    #[serde(rename = "appearance.send_accent")]
    SendAccent,
    #[serde(rename = "notifications.enabled")]
    Notifications,
    #[serde(rename = "attachments.max_file_bytes")]
    AttachmentBytes,
    #[serde(rename = "terminal.scrollback_lines")]
    Scrollback,
    #[serde(rename = "files.show_dotfiles")]
    ShowDotfiles,
    #[serde(rename = "environment")]
    ProjectEnvironment,
    #[serde(rename = "worktree.setup")]
    WorktreeSetup,
    #[serde(rename = "preview.servers")]
    PreviewServers,
    #[serde(rename = "preview.url")]
    PreviewUrl,
    #[serde(rename = "preview.urls")]
    PreviewUrls,
}

impl SettingKey {
    const ALL: [Self; 16] = [
        Self::AgentPriority,
        Self::AgentModelPreferences,
        Self::OnboardingCompleted,
        Self::Theme,
        Self::Density,
        Self::ShowArchived,
        Self::SendAccent,
        Self::Notifications,
        Self::AttachmentBytes,
        Self::Scrollback,
        Self::ShowDotfiles,
        Self::ProjectEnvironment,
        Self::WorktreeSetup,
        Self::PreviewServers,
        Self::PreviewUrl,
        Self::PreviewUrls,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::AgentPriority => "agents.priority",
            Self::AgentModelPreferences => "agents.model_preferences",
            Self::OnboardingCompleted => "onboarding.completed",
            Self::Theme => "theme",
            Self::Density => "appearance.density",
            Self::ShowArchived => "tasks.show_archived",
            Self::SendAccent => "appearance.send_accent",
            Self::Notifications => "notifications.enabled",
            Self::AttachmentBytes => "attachments.max_file_bytes",
            Self::Scrollback => "terminal.scrollback_lines",
            Self::ShowDotfiles => "files.show_dotfiles",
            Self::ProjectEnvironment => "environment",
            Self::WorktreeSetup => "worktree.setup",
            Self::PreviewServers => "preview.servers",
            Self::PreviewUrl => "preview.url",
            Self::PreviewUrls => "preview.urls",
        }
    }

    fn default_value(self) -> Value {
        match self {
            Self::AgentModelPreferences => json!({}),
            Self::AgentPriority => json!(["codex", "opencode", "pi", "claude", "freebuff"]),
            Self::OnboardingCompleted => json!(false),
            Self::Theme => json!("system"),
            Self::Density => json!("compact"),
            Self::ShowArchived | Self::Notifications => json!(false),
            Self::ShowDotfiles => json!(true),
            Self::SendAccent => json!("Blue"),
            Self::AttachmentBytes => json!(DEFAULT_ATTACHMENT_BYTES),
            Self::Scrollback => json!(DEFAULT_SCROLLBACK),
            Self::ProjectEnvironment | Self::PreviewUrl | Self::WorktreeSetup => Value::Null,
            Self::PreviewServers | Self::PreviewUrls => json!([]),
        }
    }

    fn project_scoped(self) -> bool {
        matches!(
            self,
            Self::ShowArchived
                | Self::ProjectEnvironment
                | Self::WorktreeSetup
                | Self::PreviewServers
                | Self::PreviewUrl
                | Self::PreviewUrls
        )
    }

    fn validate(self, value: &Value) -> Result<(), String> {
        let reason = match self {
            Self::WorktreeSetup
                if !serde_json::from_value::<shep_core::worktree_environment::WorktreeSetup>(
                    value.clone(),
                )
                .is_ok_and(|setup| setup.validate()) =>
            {
                "Enter valid named setup commands and argument arrays."
            }
            Self::PreviewUrl
                if !value
                    .as_str()
                    .is_some_and(|url| preview_url_template(url, 65535).is_some()) =>
            {
                "Enter a loopback HTTP(S) URL, optionally using ${PORT} as its port."
            }
            Self::PreviewServers if !valid_preview_servers(value) => {
                "Enter valid server names, commands, and unique port variables."
            }
            Self::PreviewUrls
                if !value.as_array().is_some_and(|urls| {
                    urls.iter().all(|url| {
                        url.as_str()
                            .is_some_and(|url| shep_core::projects::parse_preview_url(url).is_some())
                    })
                }) =>
            {
                "Enter loopback HTTP(S) preview URLs."
            }
            Self::ProjectEnvironment
                if serde_json::from_value::<crate::project_environment::ProjectEnvironment>(
                    value.clone(),
                )
                .is_err() =>
            {
                "Enter a valid project environment."
            }
            Self::AgentModelPreferences if !valid_model_preferences(value) => {
                "Enter supported agents, model IDs, and effort levels for Codex."
            }
            Self::AgentPriority
                if !value.as_array().is_some_and(|agents| {
                    let mut seen = std::collections::BTreeSet::new();
                    agents.iter().all(|agent| {
                        agent.as_str().is_some_and(|name| {
                            matches!(
                                name,
                                "codex"
                                    | "opencode"
                                    | "pi"
                                    | "claude"
                                    | "freebuff"
                                    | "antigravity"
                                    | "kilocode"
                            ) && seen.insert(name)
                        })
                    })
                }) =>
            {
                "Enter a list of unique supported agents."
            }
            Self::Theme if !matches!(value.as_str(), Some("system" | "light" | "dark")) => {
                "Choose system, light, or dark."
            }
            Self::Density if !matches!(value.as_str(), Some("compact" | "comfortable")) => {
                "Choose compact or comfortable."
            }
            Self::ShowArchived
            | Self::Notifications
            | Self::ShowDotfiles
            | Self::OnboardingCompleted
                if !value.is_boolean() =>
            {
                "Enter true or false."
            }
            Self::SendAccent
                if !matches!(
                    value.as_str(),
                    Some("Blue" | "Violet" | "Teal" | "Amber" | "Neutral")
                ) =>
            {
                "Choose a supported accent."
            }
            Self::AttachmentBytes
                if !value.as_u64().is_some_and(|bytes| {
                    (1..=9_007_199_254_740_991).contains(&bytes) && usize::try_from(bytes).is_ok()
                }) =>
            {
                "Enter a positive whole number of bytes within the supported integer range."
            }
            Self::Scrollback if !value.as_u64().is_some_and(|lines| lines <= MAX_SCROLLBACK) => {
                "Enter a whole number from 0 to 100,000."
            }
            _ => return Ok(()),
        };
        Err(format!("Invalid {}. {reason}", self.name()))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PoolConfiguration {
    pub slots: Vec<ConfiguredPoolSlot>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConfiguredPoolSlot {
    pub id: shep_core::store::PoolSlotId,
    pub agent: shep_core::Agent,
    pub provider_id: String,
    pub provider_name: String,
    pub model_id: String,
    pub model_name: String,
    pub credential_ref: Option<String>,
    pub priority: i64,
    pub enabled: bool,
    #[serde(default)]
    pub manual_limits: Vec<ConfiguredPoolLimit>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConfiguredPoolLimit {
    pub window_key: Option<String>,
    pub limit: Option<u64>,
    pub limit_unit: Option<String>,
    pub reset_at: Option<u64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl ConfiguredPoolSlot {
    pub fn from_slot(slot: &shep_core::store::PoolSlot) -> Self {
        Self {
            id: slot.id.clone(),
            agent: slot.agent,
            provider_id: slot.provider_id.clone(),
            provider_name: slot.provider_name.clone(),
            model_id: slot.model_id.clone(),
            model_name: slot.model_name.clone(),
            credential_ref: slot.credential_ref.clone(),
            priority: slot.priority,
            enabled: slot.enabled,
            manual_limits: Vec::new(),
            extra: Map::new(),
        }
    }
}

#[derive(Clone, Default)]
pub struct Settings {
    path: Option<PathBuf>,
    cached: Arc<Mutex<CachedSettings>>,
}

#[derive(Default)]
struct CachedSettings {
    document: Value,
    warning: Option<String>,
    project_local: BTreeMap<String, Map<String, Value>>,
}

#[derive(Serialize)]
pub struct SettingsSnapshot {
    app: Map<String, Value>,
    projects: Map<String, Value>,
    #[serde(rename = "projectLocal")]
    project_local: BTreeMap<String, Map<String, Value>>,
    defaults: Map<String, Value>,
    warning: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsEdit {
    project_id: Option<String>,
    key: SettingKey,
    previous: Option<Value>,
    value: Option<Value>,
}

impl CachedSettings {
    fn snapshot(&self) -> SettingsSnapshot {
        fn preferences(scope: &Value, project: bool) -> Map<String, Value> {
            SettingKey::ALL
                .into_iter()
                .filter(|key| !project || key.project_scoped())
                .filter_map(|key| {
                    let value = scope.get(key.name()).filter(|value| !value.is_null())?;
                    Some((key.name().to_owned(), value.clone()))
                })
                .collect()
        }
        let mut projects: Map<String, Value> = self.document["projects"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(path, scope)| {
                let values = preferences(scope, true);
                (!values.is_empty()).then(|| (path.clone(), Value::Object(values)))
            })
            .collect();
        for (path, local) in &self.project_local {
            let scope = projects.entry(path.clone()).or_insert_with(|| json!({}));
            if let Some(scope) = scope.as_object_mut() {
                scope.extend(local.clone());
            }
        }
        SettingsSnapshot {
            app: preferences(&self.document["app"], false),
            projects,
            project_local: self.project_local.clone(),
            defaults: SettingKey::ALL
                .into_iter()
                .map(|key| (key.name().to_owned(), key.default_value()))
                .collect(),
            warning: self.warning.clone(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
enum DocumentError {
    #[error("This settings version is newer than Shepherd.")]
    FutureVersion,
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

fn parse_document(bytes: Option<&[u8]>) -> Result<(Value, bool), DocumentError> {
    let Some(bytes) = bytes else {
        return Ok((json!({"version": 1, "app": {}, "projects": {}}), false));
    };
    let mut document: Value = serde_json::from_slice(bytes)?;
    let shape = || {
        DocumentError::Invalid("Expected a settings object with app and projects objects.".into())
    };
    let root = document.as_object_mut().ok_or_else(shape)?;
    let version = match root.get("version") {
        None => 0,
        Some(version) => version.as_u64().ok_or_else(|| {
            DocumentError::Invalid("Expected an integer settings version.".into())
        })?,
    };
    if version > 1 {
        return Err(DocumentError::FutureVersion);
    }
    let app = root
        .entry("app")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(shape)?;
    let mut migrate = version == 0;
    migrate |= remove_obsolete_setup_approvals(app);
    validate_scope(app, false)?;
    let projects = root
        .entry("projects")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(shape)?;
    for (path, scope) in projects {
        if !Path::new(path).is_absolute() {
            return Err(DocumentError::Invalid(format!(
                "Expected an absolute project path for {path}."
            )));
        }
        let scope = scope.as_object_mut().ok_or_else(shape)?;
        migrate |= remove_obsolete_setup_approvals(scope);
        validate_scope(scope, true)?;
    }
    root.insert("version".into(), json!(1));
    Ok((document, migrate))
}

fn remove_obsolete_setup_approvals(scope: &mut Map<String, Value>) -> bool {
    let removed_setting = scope.remove("worktree.setup.approval").is_some();
    let removed_hash = scope
        .get_mut("environment")
        .and_then(Value::as_object_mut)
        .and_then(|environment| environment.remove("approvedSetupHash"))
        .is_some();
    removed_setting || removed_hash
}

fn validate_scope(scope: &Map<String, Value>, project: bool) -> Result<(), DocumentError> {
    for key in SettingKey::ALL {
        if (!project || key.project_scoped())
            && let Some(value) = scope.get(key.name()).filter(|value| !value.is_null())
        {
            key.validate(value).map_err(DocumentError::Invalid)?;
        }
    }
    Ok(())
}

impl Settings {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path: Some(path),
            ..Self::default()
        }
    }

    fn message(path: &Path, cause: impl std::fmt::Display) -> String {
        format!("Could not use {}. {cause}", path.display())
    }

    async fn replace(
        path: &Path,
        original: Option<&[u8]>,
        document: &Value,
    ) -> Result<(), BridgeError> {
        let error = |error| BridgeError::new("settings", Self::message(path, error));
        let bytes = encode_json(document)
            .map_err(io::Error::from)
            .map_err(error)?;
        if let Some(original) = original {
            write_atomic(&backup_path(path), original).map_err(error)?;
        }
        if read_optional(path).await.map_err(error)?.as_deref() != original {
            return Err(BridgeError::new(
                "settings_conflict",
                Self::message(
                    path,
                    "The file changed while saving. Reload configuration before retrying.",
                ),
            ));
        }
        write_atomic(path, &bytes).map_err(error)
    }

    pub async fn reload(&self) -> SettingsSnapshot {
        let mut cached = self.cached.lock().await;
        if let Some(path) = &self.path {
            let loaded = async {
                let original = read_optional(path)
                    .await
                    .map_err(|error| Self::message(path, error))?;
                match parse_document(original.as_deref()) {
                    Ok((document, migrate)) => {
                        if migrate {
                            Self::replace(path, original.as_deref(), &document)
                                .await
                                .map_err(|error| error.to_string())?;
                        }
                        Ok(document)
                    }
                    Err(error) => {
                        let mut message = Self::message(path, &error);
                        if !matches!(error, DocumentError::FutureVersion)
                            && let Some(bytes) = original
                        {
                            let backup = backup_path(path);
                            match write_atomic(&backup, &bytes) {
                                Ok(()) => message.push_str(&format!(
                                    " A copy was saved to {}.",
                                    backup.display()
                                )),
                                Err(error) => {
                                    message.push_str(&format!(" Could not save a backup. {error}"))
                                }
                            }
                        }
                        Err(message)
                    }
                }
            }
            .await;
            *cached = match loaded {
                Ok(document) => CachedSettings {
                    document,
                    warning: None,
                    project_local: BTreeMap::new(),
                },
                Err(warning) => CachedSettings {
                    document: Value::Null,
                    warning: Some(warning),
                    project_local: BTreeMap::new(),
                },
            };
        }
        cached.snapshot()
    }

    pub async fn load_project_preferences(&self, projects: &[PathBuf]) -> SettingsSnapshot {
        let mut local = BTreeMap::new();
        let mut warnings = Vec::new();
        for project in projects {
            let path = project.join(".config/shepherd/settings.json");
            let result = async {
                let Some(bytes) = read_optional(&path)
                    .await
                    .map_err(|error| error.to_string())?
                else {
                    return Ok(None);
                };
                let document: Value =
                    serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
                if document.get("version").and_then(Value::as_u64) != Some(1) {
                    return Err("Expected version 1.".to_string());
                }
                let scope = document
                    .get("settings")
                    .and_then(Value::as_object)
                    .ok_or_else(|| "Expected a settings object.".to_string())?;
                validate_scope(scope, true).map_err(|error| error.to_string())?;
                let mut values: Map<String, Value> = SettingKey::ALL
                    .into_iter()
                    .filter(|key| key.project_scoped())
                    .filter_map(|key| {
                        scope
                            .get(key.name())
                            .filter(|value| !value.is_null())
                            .map(|value| (key.name().to_string(), value.clone()))
                    })
                    .collect();
                remove_obsolete_setup_approvals(&mut values);
                Ok::<_, String>(Some(values))
            }
            .await;
            match result {
                Ok(Some(scope)) => {
                    local.insert(project.to_string_lossy().into_owned(), scope);
                }
                Ok(None) => {}
                Err(error) => warnings.push(Self::message(&path, error)),
            }
        }
        let mut cached = self.cached.lock().await;
        cached.project_local = local;
        if !warnings.is_empty() {
            let warning = warnings.join(" ");
            cached.warning = Some(match cached.warning.take() {
                Some(existing) => format!("{existing} {warning}"),
                None => warning,
            });
        }
        cached.snapshot()
    }

    pub async fn project_preview_overrides(&self) -> BTreeMap<String, String> {
        let cached = self.cached.lock().await;
        let mut values: BTreeMap<String, String> = cached.document["projects"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(path, scope)| {
                scope
                    .get("preview.url")
                    .and_then(Value::as_str)
                    .map(|value| (path.clone(), value.to_string()))
            })
            .collect();
        for (path, scope) in &cached.project_local {
            if let Some(value) = scope.get("preview.url").and_then(Value::as_str) {
                values.insert(path.clone(), value.to_string());
            }
        }
        values
    }

    pub(crate) fn has_path(&self) -> bool {
        self.path.is_some()
    }

    pub(crate) async fn pool_configuration(
        &self,
    ) -> Result<Option<PoolConfiguration>, BridgeError> {
        if self.path.is_none() {
            return Ok(None);
        }
        let cached = self.cached.lock().await;
        if cached.document.is_null() {
            return Err(BridgeError::new(
                "settings",
                cached
                    .warning
                    .clone()
                    .unwrap_or_else(|| "Settings are unavailable.".into()),
            ));
        }
        cached.document["app"]
            .get("agent_pool")
            .filter(|value| !value.is_null())
            .map(|value| {
                serde_json::from_value(value.clone()).map_err(|error| {
                    BridgeError::new(
                        "settings",
                        format!("Invalid agent_pool configuration: {error}"),
                    )
                })
            })
            .transpose()
    }

    pub(crate) async fn write_pool_configuration(
        &self,
        config: &PoolConfiguration,
    ) -> Result<(), BridgeError> {
        let path = self
            .path
            .as_deref()
            .ok_or_else(|| BridgeError::new("settings", "No settings file is configured."))?;
        let mut cached = self.cached.lock().await;
        let original = read_optional(path)
            .await
            .map_err(|error| BridgeError::new("settings", Self::message(path, error)))?;
        let (mut document, _) = parse_document(original.as_deref())
            .map_err(|error| BridgeError::new("settings", Self::message(path, error)))?;
        if document["app"].get("agent_pool") != cached.document["app"].get("agent_pool") {
            return Err(BridgeError::new(
                "settings_conflict",
                "Agent pool configuration changed on disk. Reload settings before editing.",
            ));
        }
        document["app"]["agent_pool"] = serde_json::to_value(config)
            .map_err(|error| BridgeError::new("settings", error.to_string()))?;
        Self::replace(path, original.as_deref(), &document).await?;
        cached.document = document;
        Ok(())
    }

    pub async fn agent_settings(&self) -> AgentSettings {
        let cached = self.cached.lock().await;
        if cached.document.is_null() {
            return AgentSettings::default();
        }
        match serde_json::from_value(cached.document.clone()) {
            Ok(settings) => settings,
            Err(error) => {
                tracing::warn!(%error, "Could not load agent settings");
                AgentSettings::default()
            }
        }
    }

    pub async fn value(&self, project: Option<&Path>, key: SettingKey) -> Value {
        let cached = self.cached.lock().await;
        project
            .filter(|_| key.project_scoped())
            .and_then(Path::to_str)
            .and_then(|path| {
                cached
                    .project_local
                    .get(path)
                    .and_then(|scope| scope.get(key.name()))
                    .or_else(|| cached.document["projects"][path].get(key.name()))
            })
            .filter(|value| !value.is_null())
            .or_else(|| {
                (!matches!(key, SettingKey::WorktreeSetup))
                    .then(|| cached.document["app"].get(key.name()))
                    .flatten()
                    .filter(|value| !value.is_null())
            })
            .cloned()
            .unwrap_or_else(|| key.default_value())
    }

    pub(crate) async fn terminal_scrollback(&self) -> usize {
        self.value(None, SettingKey::Scrollback)
            .await
            .as_u64()
            .and_then(|lines| usize::try_from(lines).ok())
            .unwrap_or(DEFAULT_SCROLLBACK)
    }

    pub(crate) async fn worktree_setup(
        &self,
        project: &Path,
    ) -> Result<Option<shep_core::worktree_environment::WorktreeSetup>, BridgeError> {
        let value = self.value(Some(project), SettingKey::WorktreeSetup).await;
        if value.is_null() {
            return Ok(None);
        }
        let setup: shep_core::worktree_environment::WorktreeSetup =
            serde_json::from_value(value)
                .map_err(|error| BridgeError::new("settings", error.to_string()))?;
        Ok(Some(setup))
    }

    pub(crate) async fn project_environment(
        &self,
        project: &Path,
    ) -> Result<
        (
            Option<crate::project_environment::ProjectEnvironment>,
            Option<crate::project_environment::ProjectEnvironment>,
            Option<String>,
        ),
        BridgeError,
    > {
        let mut value = self
            .value(Some(project), SettingKey::ProjectEnvironment)
            .await;
        let (source, warning) = match crate::project_environment::read(project) {
            Ok(source) => (source, None),
            Err(error) if !value.is_null() => (None, Some(error)),
            Err(error) => return Err(BridgeError::new("project_environment", error)),
        };
        if value.is_null()
            && self.has_path()
            && let Some(environment) = &source
        {
            value = serde_json::to_value(environment)
                .map_err(|error| BridgeError::new("project_environment", error.to_string()))?;
            self.edit(
                Some(project),
                SettingsEdit {
                    project_id: None,
                    key: SettingKey::ProjectEnvironment,
                    previous: None,
                    value: Some(value.clone()),
                },
            )
            .await?;
        }
        let imported = if value.is_null() {
            None
        } else {
            Some(serde_json::from_value(value).map_err(|error| {
                BridgeError::new(
                    "project_environment",
                    format!("Invalid project environment: {error}"),
                )
            })?)
        };
        Ok((imported, source, warning))
    }

    pub(crate) async fn save_project_environment(
        &self,
        project: &Path,
        previous: Option<crate::project_environment::ProjectEnvironment>,
        environment: crate::project_environment::ProjectEnvironment,
    ) -> Result<(), BridgeError> {
        if !environment.source_hash.is_empty()
            && previous.as_ref().map(|value| value.source_hash.as_str())
                != Some(environment.source_hash.as_str())
        {
            let source = crate::project_environment::read(project)
                .map_err(|error| BridgeError::new("project_environment", error))?;
            if source.as_ref().map(|value| value.source_hash.as_str())
                != Some(environment.source_hash.as_str())
            {
                return Err(BridgeError::new(
                    "settings_conflict",
                    "The Codex environment changed again. Reload it before updating.",
                ));
            }
        }
        let previous = previous
            .map(serde_json::to_value)
            .transpose()
            .map_err(|error| BridgeError::new("project_environment", error.to_string()))?;
        let value = serde_json::to_value(environment)
            .map_err(|error| BridgeError::new("project_environment", error.to_string()))?;
        self.edit(
            Some(project),
            SettingsEdit {
                project_id: None,
                key: SettingKey::ProjectEnvironment,
                previous,
                value: Some(value),
            },
        )
        .await?;
        Ok(())
    }

    async fn edit(
        &self,
        project: Option<&Path>,
        edit: SettingsEdit,
    ) -> Result<SettingsSnapshot, BridgeError> {
        let path = self
            .path
            .as_deref()
            .ok_or_else(|| BridgeError::new("settings", "No settings file is configured."))?;
        let mut cached = self.cached.lock().await;
        let original = read_optional(path)
            .await
            .map_err(|error| BridgeError::new("settings", Self::message(path, error)))?;
        let (mut document, migrate) = parse_document(original.as_deref())
            .map_err(|error| BridgeError::new("settings", Self::message(path, error)))?;
        let project = project
            .map(|project| {
                if !edit.key.project_scoped() {
                    return Err(BridgeError::new(
                        "settings",
                        "This setting only applies to the app.",
                    ));
                }
                project.to_str().ok_or_else(|| {
                    BridgeError::new("settings", "Project settings require a UTF-8 path.")
                })
            })
            .transpose()?;
        if project.is_some_and(|project| {
            cached
                .project_local
                .get(project)
                .is_some_and(|scope| scope.contains_key(edit.key.name()))
        }) {
            return Err(BridgeError::new(
                "settings",
                "This value is set in the project's .config/shepherd/settings.json. Edit that file to change it.",
            ));
        }
        if let Some(value) = &edit.value {
            edit.key
                .validate(value)
                .map_err(|error| BridgeError::new("settings", error))?;
        }
        let name = edit.key.name();
        let scope = match project {
            Some(project) => &document["projects"][project],
            None => &document["app"],
        };
        let current = scope.get(name).filter(|value| !value.is_null());
        if current != edit.value.as_ref() {
            if current != edit.previous.as_ref() {
                return Err(BridgeError::new(
                    "settings_conflict",
                    Self::message(
                        path,
                        format!("{name} changed on disk. Reload configuration before retrying."),
                    ),
                ));
            }
            let scope = match project {
                Some(project) => &mut document["projects"][project],
                None => &mut document["app"],
            };
            if let Some(value) = edit.value {
                scope[name] = value;
            } else if let Some(scope) = scope.as_object_mut() {
                scope.remove(name);
            }
            Self::replace(path, original.as_deref(), &document).await?;
        } else if migrate {
            Self::replace(path, original.as_deref(), &document).await?;
        }
        cached.document = document;
        cached.warning = None;
        Ok(cached.snapshot())
    }
}

#[tauri::command]
pub async fn reload_settings(
    state: State<'_, ShellState>,
) -> Result<SettingsSnapshot, BridgeError> {
    state.preferences.reload().await;
    let projects = state
        .project_list()
        .await
        .projects
        .into_iter()
        .filter(|project| !project.missing)
        .map(|project| PathBuf::from(project.path))
        .collect::<Vec<_>>();
    let snapshot = state.preferences.load_project_preferences(&projects).await;
    state.refresh_project_preview_overrides().await?;
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_setting(
    state: State<'_, ShellState>,
    edit: SettingsEdit,
) -> Result<SettingsSnapshot, BridgeError> {
    let project = match &edit.project_id {
        Some(id) => Some(state.settings_project_path(id).await?),
        None => None,
    };
    #[cfg(target_os = "macos")]
    if matches!(edit.key, SettingKey::Notifications)
        && edit.value.as_ref().and_then(Value::as_bool) == Some(true)
        && project.is_none()
    {
        crate::attention::authorize_notifications().await?;
    }
    let refresh_preview = matches!(edit.key, SettingKey::PreviewUrl);
    let forget_preview_wrapper = matches!(edit.key, SettingKey::PreviewUrls);
    let clear_preview = refresh_preview && edit.value.is_none();
    let project_id = edit.project_id.clone();
    let snapshot = state.preferences.edit(project.as_deref(), edit).await?;
    if refresh_preview {
        state.refresh_project_preview_overrides().await?;
    }
    if forget_preview_wrapper && let Some(project_id) = project_id.as_deref() {
        state.forget_preview_wrapper(project_id).await;
    }
    if clear_preview && let Some(project_id) = project_id {
        state
            .set_project_preview_url(project_id, String::new())
            .await?;
    }
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_server_configuration_validates_ports_and_loopback_urls() {
        assert!(valid_preview_servers(&json!([
            {"name": "API", "command": "api", "portVariable": "API_PORT"},
            {"name": "Web", "command": "web", "portVariable": "PORT"}
        ])));
        assert!(!valid_preview_servers(&json!([
            {"name": "API", "command": "api", "portVariable": "PORT"},
            {"name": "Web", "command": "web", "portVariable": "PORT"}
        ])));
        assert!(preview_url_template("http://127.0.0.1:${PORT}/", 32123).is_some());
        assert!(preview_url_template("http://example.com:${PORT}/", 32123).is_none());
        assert!(preview_url_template("http://localhost:3000/${PORT}", 32123).is_none());
    }

    #[tokio::test]
    async fn removes_obsolete_setup_approvals_without_changing_commands()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let project = directory.path().join("project");
        let path = directory.path().join("settings.json");
        let document = json!({
            "version": 1,
            "projects": {
                (project.to_string_lossy().as_ref()): {
                    "worktree.setup": { "launchWrapper": ["direnv", "exec", "."] },
                    "worktree.setup.approval": "obsolete",
                    "environment": {
                        "sourceHash": "",
                        "setup": "prepare",
                        "approvedSetupHash": "obsolete",
                        "actions": []
                    }
                }
            }
        });
        std::fs::write(&path, serde_json::to_vec(&document)?)?;
        let settings = Settings::new(path.clone());
        let snapshot = settings.reload().await;
        assert!(snapshot.warning.is_none());
        let setup = settings
            .worktree_setup(&project)
            .await?
            .ok_or("setup missing")?;
        assert_eq!(setup.launch_wrapper, ["direnv", "exec", "."]);
        let (current, _, _) = settings.project_environment(&project).await?;
        assert_eq!(current.ok_or("environment missing")?.setup, "prepare");
        let migrated: Value = serde_json::from_slice(&std::fs::read(path)?)?;
        let scope = &migrated["projects"][project.to_string_lossy().as_ref()];
        assert!(scope.get("worktree.setup.approval").is_none());
        assert!(scope["environment"].get("approvedSetupHash").is_none());
        Ok(())
    }

    #[tokio::test]
    async fn codex_environment_import_keeps_edits_when_source_changes()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let project = directory.path().join("project");
        let source = project.join(".codex/environments/environment.toml");
        std::fs::create_dir_all(source.parent().ok_or("missing parent")?)?;
        std::fs::write(&source, "version = 1\n[setup]\nscript = 'first'\n")?;
        let settings = Settings::new(directory.path().join("settings.json"));
        settings.reload().await;
        let (current, _, _) = settings.project_environment(&project).await?;
        let current = current.ok_or("missing import")?;
        let mut edited = current.clone();
        edited.setup = "user edit".into();
        settings
            .save_project_environment(&project, Some(current.clone()), edited.clone())
            .await?;
        std::fs::write(&source, "version = 1\n[setup]\nscript = 'second'\n")?;
        let (current, updated, _) = settings.project_environment(&project).await?;
        let current = current.ok_or("missing saved environment")?;
        let updated = updated.ok_or("missing updated source")?;
        assert_eq!(current.setup, "user edit");
        assert_ne!(current.source_hash, updated.source_hash);
        assert!(
            settings
                .save_project_environment(&project, Some(current.clone()), updated.clone())
                .await
                .is_ok()
        );
        assert_eq!(
            settings
                .project_environment(&project)
                .await?
                .0
                .ok_or("missing update")?
                .setup,
            "second"
        );
        assert!(
            settings
                .save_project_environment(&project, Some(current), edited)
                .await
                .is_err()
        );
        std::fs::write(&source, "version = 2")?;
        let (current, source, warning) = settings.project_environment(&project).await?;
        assert_eq!(current.ok_or("missing saved environment")?.setup, "second");
        assert!(source.is_none());
        assert!(warning.is_some());
        Ok(())
    }

    fn edit(key: SettingKey, previous: Option<Value>, value: Option<Value>) -> SettingsEdit {
        SettingsEdit {
            project_id: None,
            key,
            previous,
            value,
        }
    }

    #[tokio::test]
    async fn dotfiles_default_on_and_persist_globally() -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("settings.json");
        let settings = Settings::new(path.clone());
        settings.reload().await;
        assert_eq!(
            settings.value(None, SettingKey::ShowDotfiles).await,
            json!(true)
        );
        settings
            .edit(
                None,
                edit(SettingKey::ShowDotfiles, None, Some(json!(false))),
            )
            .await?;
        let reopened = Settings::new(path);
        reopened.reload().await;
        assert_eq!(
            reopened.value(None, SettingKey::ShowDotfiles).await,
            json!(false)
        );
        assert_eq!(
            reopened
                .value(Some(Path::new("/other")), SettingKey::ShowDotfiles)
                .await,
            json!(false)
        );
        assert!(
            reopened
                .edit(
                    Some(Path::new("/other")),
                    edit(SettingKey::ShowDotfiles, None, Some(json!(true)))
                )
                .await
                .is_err()
        );
        Ok(())
    }

    #[tokio::test]
    async fn local_project_preferences_override_saved_values_except_app_limits()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let project = directory.path().join("project");
        std::fs::create_dir_all(&project)?;
        let settings_path = directory.path().join("settings.json");
        let project_path = project.to_str().ok_or("project path")?;
        let global = json!({"version": 1, "app": {"terminal.scrollback_lines": 30, "attachments.max_file_bytes": 300}, "projects": {(project_path): {"terminal.scrollback_lines": 40, "attachments.max_file_bytes": 400}}});
        write_atomic(&settings_path, &encode_json(&global)?)?;
        let local_path = project.join(".config/shepherd/settings.json");
        let local = json!({"version": 1, "settings": {"terminal.scrollback_lines": 50, "attachments.max_file_bytes": 500, "preview.servers": [{"name": "Web", "command": "pnpm dev", "portVariable": "PORT"}]}});
        write_atomic(&local_path, &encode_json(&local)?)?;
        let settings = Settings::new(settings_path);
        settings.reload().await;
        let snapshot = settings
            .load_project_preferences(std::slice::from_ref(&project))
            .await;
        assert!(snapshot.warning.is_none());
        assert_eq!(
            settings
                .value(Some(&project), SettingKey::PreviewServers)
                .await,
            local["settings"]["preview.servers"]
        );
        assert_eq!(
            snapshot.project_local[project.to_str().ok_or("project path")?]["preview.servers"],
            local["settings"]["preview.servers"]
        );
        assert_eq!(settings.terminal_scrollback().await, 30);
        assert_eq!(
            settings.value(Some(&project), SettingKey::Scrollback).await,
            json!(30)
        );
        assert_eq!(
            settings
                .value(Some(&project), SettingKey::AttachmentBytes)
                .await,
            json!(300)
        );
        for key in [SettingKey::Scrollback, SettingKey::AttachmentBytes] {
            assert!(snapshot.projects[project_path].get(key.name()).is_none());
            assert!(!snapshot.project_local[project_path].contains_key(key.name()));
            assert!(
                settings
                    .edit(Some(&project), edit(key, None, Some(json!(60))))
                    .await
                    .is_err()
            );
        }
        assert_eq!(std::fs::read(&local_path)?, encode_json(&local)?);
        Ok(())
    }

    #[tokio::test]
    async fn migrates_legacy_settings_and_preserves_inactive_project_limits()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("settings.json");
        let old = json!({
            "app": {"tasks.show_archived": true, "attachments.max_file_bytes": 30, "agents.opencode.executable": "/existing/bin/opencode", "agents.codex.executable": "/existing/bin/codex"},
            "projects": {"/one": {"attachments.max_file_bytes": 10, "future": ["preserve"]}, "/two": {"terminal.scrollback_lines": 20}},
            "future": {"preserve": true}
        });
        let original = encode_json(&old)?;
        write_atomic(&path, &original)?;
        let settings = Settings::new(path.clone());
        let snapshot = settings.reload().await;
        assert!(snapshot.warning.is_none());
        assert!(snapshot.app.get("agents.opencode.executable").is_none());
        assert_eq!(
            settings
                .agent_settings()
                .await
                .executable("agents.opencode.executable")?,
            Some("/existing/bin/opencode".into())
        );
        assert_eq!(
            settings
                .agent_settings()
                .await
                .executable("agents.codex.executable")?,
            Some("/existing/bin/codex".into())
        );
        assert_eq!(
            settings
                .value(Some(Path::new("/one")), SettingKey::AttachmentBytes)
                .await,
            json!(30)
        );
        assert_eq!(
            settings
                .value(Some(Path::new("/one")), SettingKey::ShowArchived)
                .await,
            json!(true)
        );
        assert_eq!(
            settings
                .value(Some(Path::new("/one")), SettingKey::Scrollback)
                .await,
            json!(DEFAULT_SCROLLBACK)
        );
        assert_eq!(
            settings
                .value(Some(Path::new("/two")), SettingKey::AttachmentBytes)
                .await,
            json!(30)
        );
        assert_eq!(
            settings
                .value(Some(Path::new("/two")), SettingKey::Scrollback)
                .await,
            json!(DEFAULT_SCROLLBACK)
        );
        assert_eq!(std::fs::read(backup_path(&path))?, original);
        let migrated: Value = serde_json::from_slice(&std::fs::read(&path)?)?;
        assert_eq!(migrated["version"], 1);
        assert_eq!(migrated["future"], old["future"]);
        assert_eq!(migrated["projects"], old["projects"]);
        assert_eq!(
            migrated["projects"]["/one"]["future"],
            old["projects"]["/one"]["future"]
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path)?.permissions().mode() & 0o077, 0);
        }
        Ok(())
    }

    #[tokio::test]
    async fn settings_edits_replay_unrelated_changes_and_keep_same_path_conflicts()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("settings.json");
        let settings = Settings::new(path.clone());
        let project = Some(Path::new("/project"));
        assert!(settings.reload().await.warning.is_none());
        assert_eq!(settings.value(None, SettingKey::Notifications).await, false);
        let external = json!({
            "version": 1, "app": {"attachments.max_file_bytes": 100, "agents.opencode.executable": "/existing/bin/opencode"}
        });
        write_atomic(&path, &encode_json(&external)?)?;
        settings
            .edit(
                None,
                edit(
                    SettingKey::AttachmentBytes,
                    Some(json!(100)),
                    Some(json!(20)),
                ),
            )
            .await?;
        assert_eq!(
            settings.value(project, SettingKey::AttachmentBytes).await,
            20
        );
        assert_eq!(settings.value(None, SettingKey::AttachmentBytes).await, 20);
        let mut external: Value = serde_json::from_slice(&std::fs::read(&path)?)?;
        assert_eq!(
            external["app"]["agents.opencode.executable"],
            "/existing/bin/opencode"
        );
        external["app"]["attachments.max_file_bytes"] = json!(40);
        let updated = encode_json(&external)?;
        write_atomic(&path, &updated)?;
        let result = settings
            .edit(
                None,
                edit(
                    SettingKey::AttachmentBytes,
                    Some(json!(20)),
                    Some(json!(10)),
                ),
            )
            .await;
        assert!(
            result
                .err()
                .is_some_and(|error| error.to_string().contains("changed on disk"))
        );
        assert_eq!(std::fs::read(&path)?, updated);
        assert_eq!(
            settings.value(project, SettingKey::AttachmentBytes).await,
            20
        );
        settings.reload().await;
        settings
            .edit(
                None,
                edit(SettingKey::AttachmentBytes, Some(json!(40)), None),
            )
            .await?;
        assert_eq!(
            settings.value(project, SettingKey::AttachmentBytes).await,
            DEFAULT_ATTACHMENT_BYTES
        );
        assert!(
            settings
                .edit(
                    None,
                    edit(SettingKey::Scrollback, None, Some(json!(100_001)))
                )
                .await
                .is_err()
        );
        assert!(
            settings
                .edit(
                    project,
                    edit(SettingKey::Notifications, None, Some(json!(true)))
                )
                .await
                .is_err()
        );
        settings
            .edit(
                None,
                edit(SettingKey::Notifications, None, Some(json!(true))),
            )
            .await?;
        assert_eq!(
            settings.value(project, SettingKey::Notifications).await,
            true
        );
        Ok(())
    }

    #[tokio::test]
    async fn malformed_settings_keep_defaults_and_backup_the_exact_bytes()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("settings.json");
        let settings = Settings::new(path.clone());
        let invalid = b"{broken";
        write_atomic(&path, invalid)?;
        let snapshot = settings.reload().await;
        assert!(
            snapshot
                .warning
                .is_some_and(|warning| warning.contains("settings.json.bak"))
        );
        assert_eq!(snapshot.defaults["appearance.send_accent"], "Blue");
        assert_eq!(
            settings.value(None, SettingKey::AttachmentBytes).await,
            DEFAULT_ATTACHMENT_BYTES as u64
        );
        assert_eq!(std::fs::read(backup_path(&path))?, invalid);
        assert_eq!(std::fs::read(&path)?, invalid);

        let newer = encode_json(&json!({"version": 2, "app": {"appearance.send_accent": "Teal"}}))?;
        write_atomic(&path, &newer)?;
        assert!(
            settings
                .reload()
                .await
                .warning
                .is_some_and(|warning| warning.contains("newer"))
        );
        assert!(
            settings
                .edit(
                    None,
                    edit(SettingKey::SendAccent, None, Some(json!("Amber")))
                )
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(&path)?, newer);
        assert_eq!(std::fs::read(backup_path(&path))?, invalid);
        Ok(())
    }
}
