import { Channel, invoke as nativeInvoke, type InvokeArgs, type InvokeOptions } from '@tauri-apps/api/core'
import { reportError } from './diagnostics'

async function invoke<T>(command: string, args?: InvokeArgs, options?: InvokeOptions): Promise<T> {
  try {
    return await nativeInvoke<T>(command, args, options)
  } catch (failure) {
    const code = (failure as BridgeError | null)?.code
    if (code !== 'setup_terminal_required' && code !== 'archive_confirmation_required') reportError(command, failure)
    throw failure
  }
}

/**
 * The IPC contract. These types mirror the core's snapshots exactly; the
 * frontend never derives its own task state.
 */

export type TaskState =
  | 'draft'
  | 'starting'
  | 'ready'
  | 'working'
  | 'waiting'
  | 'queued'
  | 'review'
  | 'done'
  | 'failed'
  | 'cancelled'
  | 'interrupted'

export type AgentTier = 'native' | 'acp' | 'terminal-wrapper' | 'plain-pane'
export type Agent = 'codex' | 'opencode' | 'pi' | 'claude' | 'freebuff' | 'antigravity'
export type PoolAgent = Agent | 'kilocode'
export const AGENT_LABELS: Record<PoolAgent, string> = { codex: 'Codex', opencode: 'OpenCode', pi: 'Pi', claude: 'Claude Code', freebuff: 'Freebuff', antigravity: 'Antigravity', kilocode: 'Kilo Code' }
export function harnessLabel(agent: PoolAgent, paths: string[]): string {
  if (agent === 'antigravity' && paths.length) {
    const sources = [...new Set(paths.map((path) => path.endsWith('.app') ? 'app' : 'CLI'))]
    return `Antigravity · ${sources.join(', ')}`
  }
  if (agent !== 'codex' || paths.length === 0) return AGENT_LABELS[agent]
  const sources = [...new Set(paths.map((path) => path.includes('/ChatGPT.app/') ? 'ChatGPT app' : path.includes('/Codex.app/') ? 'Codex app' : 'standalone CLI'))]
  return `Codex · ${sources.join(', ')}`
}

export type ShutdownState = 'running' | 'draining' | 'terminating' | 'closed'

export interface ArchivedWorktreeIssue {
  taskId: string
  title: string
  path: string
  reason: string
}

export interface AgentSkill { id: string; name: string; description: string; path: string }

export function agentSkills(projectId: string, taskId: string | null, agent: Agent): Promise<AgentSkill[]> {
  return invoke('agent_skills', { projectId, taskId, agent })
}

export function archivedWorktreeIssues(): Promise<ArchivedWorktreeIssue[]> {
  return invoke('archived_worktree_issues')
}

export type Decision = 'allow' | 'allowSession' | 'allowProject' | 'deny'

export type ShortcutScope = 'window' | 'composer' | 'workspaceTerminal' | 'commitForm'
export type CommandCondition = 'idle' | 'projects' | 'project' | 'tasks' | 'task' | 'prompt' | 'cancel'
  | 'worktree' | 'terminalReady' | 'terminalPane' | 'terminalMultiple' | 'terminalFour' | 'focusedTerminal'
  | 'gitWritable' | 'diagnostics'

export interface CommandBinding {
  id: string
  label: string
  category: string
  chord: string | null
  defaultChord: string | null
  overridden: boolean
  scope: ShortcutScope
  requirements: { condition: CommandCondition; reason: string }[]
}

export interface CommandRegistry {
  commands: CommandBinding[]
  chords: Record<ShortcutScope, Record<string, string>>
  warning: string | null
}

export type KeyPlatform = 'mac' | 'linux'

export interface KeybindingEdit {
  command: string
  previous: string | null
  chord: string | null
}

export function commandRegistry(platform: KeyPlatform): Promise<CommandRegistry> {
  return invoke('command_registry', { platform })
}

export function setKeybinding(platform: KeyPlatform, edit: KeybindingEdit): Promise<CommandRegistry> {
  return invoke('set_keybinding', { platform, edit })
}

export type HarnessIssue = 'missing' | 'notExecutable' | 'checkFailed' | 'versionFailed' | 'versionTimedOut' | 'configuration'
export type DetectedHarness = {
  agent: PoolAgent
  path: string
  version?: string | null
  issue?: HarnessIssue | null
  found: boolean
  wasAvailable: boolean
  lastVerifiedAt?: number | null
}

export interface HarnessDiscoverySnapshot {
  checkedAt: number
  harnesses: DetectedHarness[]
  errors: Partial<Record<PoolAgent, string>>
}

export function cachedHarnessDiscovery(): Promise<HarnessDiscoverySnapshot> {
  return invoke('cached_harness_discovery')
}

export function refreshHarnessDiscovery(force: boolean): Promise<HarnessDiscoverySnapshot> {
  return invoke('refresh_harness_discovery', { force })
}
export const HARNESS_BASELINE: Record<PoolAgent, string> = { codex: '0.169.0', opencode: '1.19.5', pi: '1.5.2', claude: '2.1.325', freebuff: '0.2.36', antigravity: '1.5.9', kilocode: '7.8.27' }

export function harnessVersionStatus(agent: PoolAgent, version?: string | null, path?: string): string {
  const actual = version?.match(/(\d+)\.(\d+)\.(\d+)(-[\w.-]+)?/)
  if (!actual) return 'Version unknown'
  const minimum = agent === 'antigravity' && path?.endsWith('.app') ? '2.32.1' : HARNESS_BASELINE[agent]
  const baseline = minimum.split('.').map(Number)
  const parts = actual.slice(1, 4).map(Number)
  const difference = parts.findIndex((part, index) => part !== baseline[index])
  const outdated = difference < 0 ? !!actual[4] : parts[difference] < baseline[difference]
  return outdated ? `${actual[0]} · Update recommended (baseline ${minimum})` : `Version ${actual[0]}`
}

export function detectedHarnesses(): Promise<DetectedHarness[]> {
  return invoke('detected_harnesses')
}

export function agentAvailability(): Promise<Record<Agent, boolean>> {
  return invoke('agent_availability')
}

export interface AntigravityProjectOptions { modes: AgentModes | null; models: AgentModels | null }
export function antigravityProjectOptions(projectId: string): Promise<AntigravityProjectOptions> {
  return invoke('antigravity_project_options', { projectId })
}

export type PoolAvailabilityState = 'available' | 'exhausted' | 'cooling-down' | 'disabled' | 'unhealthy' | 'unknown'
export type PoolQuotaSource = 'catalog' | 'provider' | 'user'

export interface PoolQuotaEntry {
  id: string
  slotId: string
  observedAt: number
  source: PoolQuotaSource
  used: number | null
  limit: number | null
  limitUnit: string | null
  resetAt: number | null
  cooldownUntil: number | null
  error: string | null
  windowKey?: string | null
}

export interface PoolSlot {
  id: string
  agent: Agent
  providerId: string
  providerName: string
  modelId: string
  modelName: string
  credentialRef: string | null
  priority: number
  enabled: boolean
  used: number | null
  limit: number | null
  limitUnit: string | null
  resetAt: number | null
  cooldownUntil: number | null
  lastUsedAt: number | null
  lastError: string | null
  createdAt: number
  updatedAt: number
}

export interface PoolResetWindow {
  key: string
  label: string
  resetAt: number | null
  used?: number | null
  limit?: number | null
  limitUnit?: string | null
  remaining?: number | null
}

export interface PoolSlotStatus {
  slot: PoolSlot
  availability: { state: PoolAvailabilityState; reason: string }
  latestQuota: PoolQuotaEntry | null
  currentRequest: string | null
  resetWindows: PoolResetWindow[]
}

export interface PoolStatus {
  generatedAt: number
  slots: PoolSlotStatus[]
  forcedSlot: string | null
}

export interface PoolReorderOutcome {
  slots: PoolSlot[]
  reason: string
}

export interface PoolSlotEnabledOutcome {
  slot: PoolSlot
  reason: string
}

export interface PoolQuotaCorrectionOutcome {
  slot: PoolSlot
  latestQuota: PoolQuotaEntry | null
  availability: { state: PoolAvailabilityState; reason: string }
  applied: boolean
  reason: string
}

export function poolStatus(): Promise<PoolStatus> {
  return invoke('pool_status')
}

export function reorderPoolSlots(slotIds: string[]): Promise<PoolReorderOutcome> {
  return invoke('pool_reorder_slots', { slotIds })
}

export function setPoolSlotEnabled(slotId: string, enabled: boolean): Promise<PoolSlotEnabledOutcome> {
  return invoke('pool_set_slot_enabled', { slotId, enabled })
}

export function correctPoolQuota(
  slotId: string,
  limit: number | null,
  limitUnit: string | null,
  resetAt: number | null,
  windowKey: string | null = null,
): Promise<PoolQuotaCorrectionOutcome> {
  return invoke('pool_correct_quota', { slotId, limit, limitUnit, resetAt, windowKey })
}

export function clearPoolSlotCooldown(slotId: string): Promise<PoolQuotaCorrectionOutcome> {
  return invoke('pool_clear_cooldown', { slotId })
}

export interface PoolForceOutcome {
  forcedSlot: string | null
  applied: boolean
  reason: string
}

export function forcePoolSlot(slotId: string): Promise<PoolForceOutcome> {
  return invoke('pool_force_slot', { slotId })
}

export function clearPoolForce(): Promise<PoolForceOutcome> {
  return invoke('pool_clear_force')
}

export interface PoolCatalogSeed {
  slotId: string
  applied: boolean
  reason: string
}

export interface PoolCatalogOutcome {
  snapshotId: string
  seeds: PoolCatalogSeed[]
  applied: number
  skipped: number
}

export function applyPoolCatalog(snapshot: string): Promise<PoolCatalogOutcome> {
  return invoke('pool_apply_catalog', { snapshot })
}

export function generatedPoolCatalog(): Promise<string | null> {
  return invoke('pool_generated_catalog')
}

export function addPoolSlot(
  agent: Agent,
  providerId: string,
  providerName: string,
  modelId: string,
  modelName: string,
): Promise<PoolSlot> {
  return invoke('pool_add_slot', { agent, providerId, providerName, modelId, modelName })
}

export interface ProjectSnapshot {
  id: string
  path: string
  name: string
  missing: boolean
  isGitRepository: boolean
  lastTaskId: string | null
  previewUrl: string | null
  unfinishedTaskCount: number
  reviewTaskCount: number
  runningTaskCount: number
  waitingTaskCount: number
}

export interface ProjectList {
  projects: ProjectSnapshot[]
}

export interface TaskSearchHit {
  projectId: string
  taskId: string
  entryId: string
  projectName: string
  taskTitle: string
  snippet: { before: string; matched: string; after: string; field: 'entry' | 'task' | 'project' }
}

export function reserveTaskSearch(): Promise<string> {
  return invoke<string>('reserve_task_search')
}

export function searchTasks(searchId: string, query: string): Promise<TaskSearchHit[]> {
  return nativeInvoke<TaskSearchHit[]>('search_tasks', { searchId, query })
}

export function cancelTaskSearch(searchId: string): Promise<void> {
  return invoke<void>('cancel_task_search', { searchId })
}

export interface ProjectRemote {
  label: string
  forge: 'github' | 'gitlab' | 'huggingface' | null
}

/** One row in the project picker: a repository, a directory leading to one, or
 * a synthetic group holding the entries a level could not show. A group has an
 * empty path. */
export interface ProjectNode {
  name: string
  path: string
  repository: boolean
  children: ProjectNode[]
}

export interface ProjectScan {
  root: string
  repositories: number
  tree: ProjectNode[]
}

export interface LocalCodexProject {
  name: string
  path: string
}

export interface TaskSummary {
  id: string
  projectId: string
  title: string
  state: TaskState
  archiveUnmerged?: boolean
  agent: Agent
  tier: AgentTier
  branch: string | null
  worktreePath: string | null
  error: string | null
  createdAt: number
}

export interface TaskList {
  projectId: string
  tasks: TaskSummary[]
}

export interface TaskDetail {
  id: string
  projectId: string
  title: string
  state: TaskState
  archiveUnmerged?: boolean
  agent: Agent
  tier: AgentTier
  proposedBranch: string
  proposedWorktreePath: string
  branch: string | null
  worktreePath: string | null
  baseBranch: string | null
  model: string | null
  modelEffort?: string | null
  mode: string | null
  branchError: string | null
  error: string | null
  createdAt: number
  updatedAt: number
}

export interface FileDiff {
  path: string
  oldText: string | null
  newText: string
}

export interface PlanRow {
  text: string
  status: string
}

export interface ToolCallEntry {
  toolCallId: string
  title: string
  kind: string
  status: 'pending' | 'running' | 'completed' | 'failed' | 'stopped'
  output: string | null
  diffs: FileDiff[]
  terminalId: string | null
}

export interface PermissionEntry {
  approvalId: string
  toolCallId: string
  title: string
  arguments: unknown
  paths: string[]
  patch: FileDiff | null
  decision: Decision | null
  choices?: Decision[]
  source?: 'user' | 'agent' | 'sessionGrant' | 'projectGrant'
  withdrawn: boolean
}

export type FailureKind =
  | 'missingBinary'
  | 'unsupportedVersion'
  | 'authRequired'
  | 'agentRejected'
  | 'protocol'
  | 'midTurnExit'

export type EntryKind =
  | { type: 'userMessage'; data: { text: string } }
  | { type: 'agentText'; data: { text: string } }
  | { type: 'thought'; data: { text: string } }
  | { type: 'question'; data: { questionId: string; text: string; answer: string | null } }
  | { type: 'toolCall'; data: ToolCallEntry }
  | { type: 'plan'; data: { rows: PlanRow[] } }
  | { type: 'permission'; data: PermissionEntry }
  | { type: 'notice'; data: { text: string; isError: boolean } }
  | { type: 'failure'; data: { kind: FailureKind; text: string; detail: string | null; context?: string | null; model?: string | null; protocol?: string | null } }
  | { type: 'usage'; data: { used: number; size: number; cost: number | null } }

export interface Entry {
  id: string
  sequence: number
  kind: EntryKind
  attachments?: Array<{ id: string; relativePath: string; mime: string; bytes: number }>
  sourceId?: string | null
}

export interface AgentDiagnostics {
  command: string
  protocol: string
  fallbackReason?: string
  model?: string
  reasoningEffort?: string
  stderrTail: string
}

export interface AgentCapabilities {
  streaming: boolean
  thoughts: boolean
  toolCalls: boolean
  approvals: boolean
  unreviewedTools: boolean
  resume: boolean
  cancel: boolean
  modelPicker: boolean
  modePicker: boolean
  images: boolean
  resourceLinks: boolean
  usage: boolean
  agentTerminals: boolean
  patchesInApprovals: boolean
  compact: boolean
  compactThreshold: number | null
}

export interface AgentModes {
  current: string | null
  options: Array<{ id: string; name: string; description: string | null }>
}

export interface AgentModel {
  id: string
  name: string
  description: string | null
}

export interface AgentModels {
  current: string | null
  options: AgentModel[]
}

export interface WorkspaceLayout {
  inspectorWidth: number | null
}

export interface TaskWorkspace {
  cancelling: boolean
  queuedReviewNote?: string
  project: ProjectSnapshot
  task: TaskDetail
  layout: WorkspaceLayout
  transcript: Entry[]
  agentTerminals: AgentTerminal[]
  diagnostics: AgentDiagnostics | null
  adapterTier: AgentTier | null
  capabilities: AgentCapabilities | null
  modes?: AgentModes
  defaultMode?: string
  models?: AgentModels
}

export interface AgentTerminal {
  id: string
  title: string
  live: boolean
  exitCode: number | null
}

export interface QuitSummary {
  interruptedTasks: number
  liveTerminals: number
}

export interface QuitConfirmation {
  liveTasks: number
  liveTerminals: number
}

export type TerminalCommandState = 'ready' | 'running' | 'failed'

export function terminalCommandStates(terminalIds: string[]): Promise<Partial<Record<string, TerminalCommandState>>> {
  return invoke('terminal_command_states', { terminalIds })
}

export interface TerminalSnapshot {
  id: string
  projectId: string
  taskId: string | null
  scope: 'project' | 'task' | 'freebuff'
  title: string
  cwd: string
  command: string
  createdAt: number
  endedAt: number | null
  exitCode: number | null
}

export interface TerminalList {
  projectId: string
  revision: number
  terminals: TerminalSnapshot[]
  layout?: TerminalLayout
}

export interface FrameCell {
  text: string
  width: number
  foreground: number
  background: number
  bold: boolean
  italic: boolean
  linked: boolean
  wraps: boolean
  underline: boolean
  strikeout: boolean
}

export interface TerminalFrame {
  revision: number
  columns: number
  rows: number
  cursorColumn: number
  cursorRow: number
  cursorVisible: boolean
  cursorStyle: number
  displayOffset: number
  modes: number
  cells: FrameCell[]
  searchHighlight: { id: number; start: number; end: number } | null
}

export type Event =
  | { type: 'resyncRequired' }
  | { type: 'projectListChanged'; data: ProjectList }
  | { type: 'projectApprovalsChanged'; data: { projectId: string } }
  | { type: 'terminalBell'; data: { projectId: string; taskId: string | null; terminalId: string } }
  | { type: 'terminalListChanged'; data: TerminalList }
  | { type: 'taskListChanged'; data: TaskList }
  | { type: 'taskChanged'; data: TaskSummary }
  | { type: 'taskNeedsInput'; data: { taskId: string } }
  | { type: 'taskWorkspaceChanged'; data: TaskWorkspace }
  | { type: 'shutdownStateChanged'; data: ShutdownState }
  | { type: 'error'; data: { taskId: string | null; message: string } }

export interface BridgeError {
  taskId?: string
  code: string
  message: string
  quitConfirmation?: QuitConfirmation
  archiveToken?: string
}

export function addProject(path: string): Promise<ProjectList> {
  return invoke<ProjectList>('add_project', { path })
}

export function setProjectPreviewUrl(projectId: string, url: string): Promise<ProjectList> {
  return invoke<ProjectList>('set_project_preview_url', { projectId, url })
}

export function discoverPreviewUrls(projectId: string): Promise<string[]> {
  return invoke<string[]>('discover_preview_urls', { projectId })
}

export function openProjectPreview(projectId: string, taskId: string | undefined, url: string): Promise<void> {
  return invoke<void>('open_project_preview', { projectId, taskId: taskId ?? null, url })
}

export function startPreviewServers(projectId: string, taskId: string): Promise<{ url: string; terminalIds: string[] }> {
  return invoke('start_preview_servers', { projectId, taskId })
}

export function openProjectAnnotationWrapper(projectId: string, taskId: string | null, url: string): Promise<string> {
  return invoke<string>('open_project_annotation_wrapper', { projectId, taskId, url })
}

export interface PreviewBounds {
  x: number
  y: number
  width: number
  height: number
}

export interface PreviewAnnotationSource {
  framework?: string
  component?: string
  file?: string
  line?: number
  column?: number
}

export interface PreviewAnnotationTarget {
  selector?: string
  excerpt?: string
  bounds?: PreviewBounds
  computedStyles?: Record<string, string>
  source?: PreviewAnnotationSource
  screenshot?: PreviewBounds & { path?: string }
}

export interface PreviewAnnotationBatch {
  projectId: string
  taskId: string
  pageUrl: string
  framing?: string
  annotations: Array<{ id: string; note: string; targets: PreviewAnnotationTarget[] }>
}

export function validatePreviewAnnotations(batch: PreviewAnnotationBatch): Promise<PreviewAnnotationBatch> {
  return invoke<PreviewAnnotationBatch>('validate_preview_annotations', { batch })
}

export interface AttachmentLimit {
  bytes: number
  label: string
}

export function attachmentLimit(): Promise<AttachmentLimit> {
  return invoke<AttachmentLimit>('attachment_limit')
}

export async function savePreviewScreenshot(taskId: string, file: File): Promise<string> {
  return invoke<string>('save_preview_screenshot', await file.arrayBuffer(), {
    headers: { 'X-Shepherd-Task': taskId },
  })
}

export function createDraft(projectId: string, title: string, agent: Agent = 'codex'): Promise<TaskWorkspace> {
  return invoke<TaskWorkspace>('create_draft', { projectId, title, agent })
}

export function startTask(projectId: string, text: string, codex: CodexTurnOptions | undefined, mode: string | undefined, model: string | undefined, agent: Agent, onCreated?: (taskId: string) => void, codexModelLabel?: string): Promise<TaskWorkspace> {
  const created = new Channel<string>(onCreated)
  return invoke<TaskWorkspace>('start_task', { projectId, text, codex, codexModelLabel, mode, model, agent, created })
}

export function setDraftAgent(taskId: string, agent: Agent): Promise<TaskWorkspace> {
  return invoke<TaskWorkspace>('set_draft_agent', { taskId, agent })
}

export function switchTaskAgent(taskId: string, agent: Agent): Promise<TaskWorkspace> {
  return invoke<TaskWorkspace>('switch_task_agent', { taskId, agent })
}

export function opencodeConfigured(): Promise<boolean> {
  return invoke<boolean>('opencode_configured')
}

export function piConfigured(): Promise<boolean> {
  return invoke<boolean>('pi_configured')
}

export function claudeConfigured(): Promise<boolean> {
  return invoke<boolean>('claude_configured')
}

export interface FreebuffAvailability {
  available: boolean
  reason: string | null
}

export function freebuffAvailability(): Promise<FreebuffAvailability> {
  return invoke<FreebuffAvailability>('freebuff_availability')
}

export function deleteTask(taskId: string, removeWorktree: boolean): Promise<void> {
  return invoke<void>('delete_task', { taskId, removeWorktree })
}

export interface CodexTurnOptions {
  model?: string
  effort?: string
}

export function sendPrompt(taskId: string, text: string, attachmentIds: string[] = [], codex?: CodexTurnOptions, mode?: string, model?: string): Promise<TaskWorkspace> {
  return invoke<TaskWorkspace>('send_prompt', { taskId, text, attachmentIds, codex, mode, model })
}

export function setCodexModel(taskId: string, options: CodexTurnOptions, label: string): Promise<TaskWorkspace> {
  return invoke('set_codex_model', { taskId, options, label })
}

export function setTaskOptions(taskId: string, model: string | null, mode: string | null): Promise<TaskWorkspace> {
  return invoke<TaskWorkspace>('set_task_options', { taskId, model, mode })
}

export function retryTaskBranch(taskId: string): Promise<TaskWorkspace> {
  return invoke<TaskWorkspace>('retry_task_branch', { taskId })
}

export function opencodeProjectModes(projectId: string): Promise<AgentModes['options']> {
  return invoke('opencode_project_modes', { projectId })
}

export function opencodeProjectModels(projectId: string): Promise<AgentModels> {
  return invoke('opencode_project_models', { projectId })
}

export function setSessionMode(taskId: string, mode: string): Promise<TaskWorkspace> {
  return invoke('set_session_mode', { taskId, mode })
}

export async function savePromptFile(taskId: string, file: File): Promise<string> {
  return invoke<string>('save_prompt_file', await file.arrayBuffer(), {
    headers: { 'X-Shepherd-Task': taskId, 'X-Shepherd-Filename': encodeURIComponent(file.name) },
  })
}

export function resolveApproval(
  taskId: string,
  approvalId: string,
  decision: Decision,
): Promise<TaskWorkspace> {
  return invoke<TaskWorkspace>('resolve_approval', { taskId, approvalId, decision })
}

export function answerQuestion(taskId: string, questionId: string, answer: string): Promise<TaskWorkspace> {
  return invoke<TaskWorkspace>('answer_question', { taskId, questionId, answer })
}

export interface ProjectApproval {
  id: string
  agent: Agent
  title: string
  arguments: unknown
  paths: string[]
}

export interface SessionApproval extends ProjectApproval {
  taskId: string
  taskTitle: string
}

export interface ProjectApprovalsSnapshot {
  saved: ProjectApproval[]
  sessions: SessionApproval[]
}

export function projectApprovals(projectId: string) {
  return invoke<ProjectApprovalsSnapshot>('project_approvals', { projectId })
}

export function resetApprovalGrant(projectId: string, approvalId: string, taskId?: string) {
  return invoke<void>('reset_approval_grant', { projectId, approvalId, taskId })
}

export function cancelTask(taskId: string): Promise<TaskWorkspace> {
  return invoke<TaskWorkspace>('cancel_task', { taskId })
}

export function compactTask(taskId: string): Promise<TaskWorkspace> {
  return invoke<TaskWorkspace>('compact_task', { taskId })
}

export function quit(force: boolean): Promise<QuitSummary> {
  return invoke<QuitSummary>('quit', { force })
}

export function projectList(): Promise<ProjectList> {
  return invoke<ProjectList>('project_list')
}

export function reorderProjects(order: string[]): Promise<ProjectList> {
  return invoke<ProjectList>('reorder_projects', { order })
}

export function projectRemote(projectId: string): Promise<ProjectRemote | null> {
  return invoke('project_remote', { projectId })
}

export function sidebarCheckout(projectId: string, taskId: string | null): Promise<{ branch: string | null; linkedWorktree: boolean }> {
  return invoke('sidebar_checkout', { projectId, taskId })
}

export interface CodexModel {
  model: string
  displayName: string
  supportedReasoningEfforts: Array<{ reasoningEffort: string; description: string }>
  defaultReasoningEffort: string | null
}

export interface CodexProjectModels {
  model: string | null
  effort: string | null
  models: CodexModel[]
}

export function codexProjectModels(projectId: string): Promise<CodexProjectModels> {
  return invoke('codex_project_models', { projectId })
}

export function scanProjects(rescan: boolean): Promise<ProjectScan> {
  return invoke<ProjectScan>('project_scan', { rescan })
}

export function localCodexProjects(): Promise<LocalCodexProject[]> {
  return invoke('local_codex_projects')
}

export function localCodexAvailable(): Promise<boolean> {
  return invoke('local_codex_available')
}

export function taskList(projectId: string): Promise<TaskList> {
  return invoke<TaskList>('task_list', { projectId })
}

export function taskWorkspace(taskId: string): Promise<TaskWorkspace> {
  return invoke<TaskWorkspace>('task_workspace', { taskId })
}

export function saveWorkspaceLayout(taskId: string, layout: WorkspaceLayout): Promise<WorkspaceLayout> {
  return invoke('save_workspace_layout', { taskId, layout })
}

export type SplitAxis = 'horizontal' | 'vertical'
export type InspectorTab = 'terminals' | 'preview' | 'review' | 'git' | 'files'
export type TerminalSplit =
  | { type: 'pane'; terminalId: string }
  | { type: 'split'; axis: SplitAxis; ratio: number; first: TerminalSplit; second: TerminalSplit }
export interface TerminalLayout {
  revision: number
  root: TerminalSplit | null
  inspectorTab: InspectorTab
}

export function terminalLayout(projectId: string): Promise<TerminalLayout> {
  return invoke('terminal_layout', { projectId })
}

export async function saveTerminalLayout(projectId: string, layout: TerminalLayout): Promise<TerminalLayout> {
  try { return await nativeInvoke('save_terminal_layout', { projectId, layout }) }
  catch (failure) {
    const code = (failure as BridgeError | null)?.code
    if (code !== 'terminal_layout_changed' && code !== 'invalid_terminal_layout') reportError('save_terminal_layout', failure)
    throw failure
  }
}

export function saveInspectorTab(projectId: string, tab: InspectorTab): Promise<void> {
  return invoke('save_inspector_tab', { projectId, tab })
}

export function terminalList(projectId: string): Promise<TerminalList> {
  return invoke('terminal_list', { projectId })
}

export function promoteTerminal(terminalId: string): Promise<TerminalList> {
  return invoke('promote_terminal', { terminalId })
}

export function startTerminal(
  projectId: string,
  taskId: string | null,
  columns: number,
  rows: number,
): Promise<TerminalList> {
  return invoke('start_terminal', { projectId, taskId, columns, rows })
}

export interface SetupRun {
  id: string
  name: string
  command: string[]
  cwd: string
  status: string
  output: string
}

export interface AgentLaunch {
  agent?: Agent
  setupTitle?: string
  id: string
  command: string
  cwd: string
  live: boolean
}

export function setupRuns(taskId: string): Promise<SetupRun[]> {
  return invoke('setup_runs', { taskId })
}

export function agentLaunches(taskId: string): Promise<AgentLaunch[]> {
  return invoke('agent_launches', { taskId })
}

export interface WorktreeSetup {
  afterCheckout?: Array<{ name: string; command: string[]; required?: boolean }>
  readinessCheck?: { name: string; command: string[] }
  launchWrapper?: string[]
  setupTerminal?: { command?: string[]; instructions?: string }
  useImportedSetup?: boolean
}

export function openSetupTerminal(taskId: string): Promise<{ terminalId: string; list: TerminalList }> {
  return invoke('open_setup_terminal', { taskId })
}

export function restartTerminal(terminalId: string, columns: number, rows: number): Promise<TerminalList> {
  return invoke('restart_terminal', { terminalId, columns, rows })
}

export function startFreebuffTerminal(projectId: string): Promise<TerminalList> {
  return invoke('start_freebuff_terminal', { projectId })
}

export type SearchDirection = 'previous' | 'next'

export function searchTerminal(terminalId: string, query: string, anchor: number | null, direction: SearchDirection): Promise<number | null> {
  return invoke('search_terminal', { terminalId, query, anchor, direction })
}

export function terminalScroll(terminalId: string, lines: number): Promise<void> {
  return invoke('terminal_scroll', { terminalId, lines })
}

export function terminalFollowOutput(terminalId: string): Promise<void> {
  return invoke('terminal_follow_output', { terminalId })
}

export function terminalWrite(terminalId: string, data: string | number[], followOutput = true): Promise<void> {
  return invoke<void>('terminal_write', { terminalId, data, followOutput })
}

export function openTerminalLink(terminalId: string, row: number, column: number, revision: number): Promise<void> {
  return invoke('open_terminal_link', { terminalId, row, column, revision })
}

export function terminalResize(
  terminalId: string,
  columns: number,
  rows: number,
): Promise<void> {
  return invoke<void>('terminal_resize', { terminalId, columns, rows })
}

export function closeTerminal(terminalId: string): Promise<void> {
  return invoke<void>('close_terminal', { terminalId })
}

export function stopProjectTerminals(projectId: string, taskId?: string): Promise<void> {
  return invoke<void>('stop_project_terminals', { projectId, taskId: taskId ?? null })
}

function decodeTerminalFrame(buffer: ArrayBuffer, previous: TerminalFrame | undefined) {
  const payloadLength = buffer.byteLength - 8
  if (payloadLength < 20) throw new Error('Truncated terminal frame')
  const trailer = new DataView(buffer, payloadLength)
  const revision = trailer.getUint32(0, true)
  const sequence = trailer.getUint32(4, true)
  const view = new DataView(buffer, 0, payloadLength)
  let offset = 0
  const byte = () => view.getUint8(offset++)
  const short = () => { const value = view.getUint16(offset, true); offset += 2; return value }
  const integer = () => { const value = view.getUint32(offset, true); offset += 4; return value }

  if (byte() !== 1) throw new Error('Unsupported terminal frame version')
  const flags = byte()
  const columns = short()
  const rows = short()
  const cursorColumn = short()
  const cursorRow = short()
  const displayOffset = integer()
  const modes = integer()
  const rowCount = short()
  const full = Boolean(flags & 2)
  if (columns < 2 || columns > 512 || !rows || rows > 256 || rowCount > rows || cursorRow >= rows || cursorColumn >= columns) {
    throw new Error('Invalid terminal frame dimensions')
  }
  if (full ? rowCount !== rows : previous?.columns !== columns || previous.rows !== rows || previous.displayOffset !== displayOffset) {
    throw new Error('Terminal frame is missing its base')
  }

  const decoder = new TextDecoder()
  const cells = full ? new Array<FrameCell>(columns * rows) : previous!.cells.slice()
  const changedRows: number[] = []
  let previousRow = -1
  for (let row = 0; row < rowCount; row++) {
    const rowIndex = short()
    const runCount = short()
    if (rowIndex <= previousRow || rowIndex >= rows) throw new Error('Invalid terminal row order')
    changedRows.push(rowIndex)
    previousRow = rowIndex
    let column = 0
    for (let run = 0; run < runCount; run++) {
      const length = short()
      const attributes = byte()
      const foreground = integer()
      const background = integer()
      const textLength = integer()
      if (!length || column + length > columns) throw new Error('Invalid terminal cell run')
      const cell = {
        text: decoder.decode(new Uint8Array(buffer, offset, textLength)),
        width: attributes & 3,
        foreground,
        background,
        bold: Boolean(attributes & 4),
        italic: Boolean(attributes & 8),
        linked: Boolean(attributes & 16),
        wraps: Boolean(attributes & 32),
        underline: Boolean(attributes & 64),
        strikeout: Boolean(attributes & 128),
      }
      offset += textLength
      cells.fill(cell, rowIndex * columns + column, rowIndex * columns + column + length)
      column += length
    }
    if (column !== columns) throw new Error('Incomplete terminal row')
  }
  const searchHighlight = (flags & 16) ? { id: integer(), start: integer(), end: integer() } : null
  if (searchHighlight && (searchHighlight.start > searchHighlight.end || searchHighlight.end >= cells.length)) {
    throw new Error('Invalid terminal search highlight')
  }
  if (offset !== payloadLength) throw new Error('Invalid terminal frame length')
  const frame: TerminalFrame = { revision, columns, rows, cursorColumn, cursorRow, cursorVisible: Boolean(flags & 1), cursorStyle: (flags >> 2) & 3, displayOffset, modes, cells, searchHighlight }
  return { frame, sequence, changedRows: full ? null : changedRows }
}

export async function subscribeTerminal(
  terminalId: string,
  handler: (frame: TerminalFrame, changedRows: number[] | null) => void,
  onError: (failure: unknown) => void,
): Promise<() => Promise<void>> {
  let closed = false
  let connection = 0
  let canReconnect = true
  let subscription: Promise<string>
  async function dispose() {
    if (closed) return
    closed = true
    await invoke<void>('unsubscribe_terminal', { subscriptionId: await subscription })
  }
  function failed(failure: unknown) {
    if (closed) return
    onError(failure)
    void dispose().catch(console.error)
  }
  function connect() {
    const generation = ++connection
    const isCurrent = () => !closed && connection === generation
    let previous: TerminalFrame | undefined
    const channel = new Channel<ArrayBuffer>((buffer) => {
      if (!isCurrent()) return
      try {
        const update = decodeTerminalFrame(buffer, previous)
        previous = update.frame
        handler(update.frame, update.changedRows)
        void Promise.resolve().then(async () => {
          const subscriptionId = await id
          if (!isCurrent()) return
          await nativeInvoke<void>('acknowledge_terminal_frame', { subscriptionId, sequence: update.sequence })
          if (isCurrent()) canReconnect = true
        }).catch((failure: unknown) => {
          if (!isCurrent()) return
          if (canReconnect && typeof failure === 'object' && failure !== null
            && 'code' in failure && failure.code === 'terminal_subscription_ended') {
            // A suspended webview may wake after the server discarded its unacknowledged frame.
            canReconnect = false
            subscription = connect()
            void subscription.catch(failed)
          } else {
            failed(failure)
          }
        })
      } catch (failure) {
        queueMicrotask(() => { if (isCurrent()) failed(failure) })
      }
    })
    const id = invoke<string>('subscribe_terminal', { terminalId, channel })
    return id
  }
  subscription = connect()
  await subscription
  return dispose
}

/** Subscribe the window to the core's single event stream. */
export async function subscribeToEvents(handler: (event: Event) => void): Promise<Channel<Event>> {
  const channel = new Channel<Event>()
  channel.onmessage = handler
  await invoke('subscribe', { channel })
  return channel
}

export interface GitFile {
  path: string
  originalPath: string | null
  actionable: boolean
  index: string
  worktree: string
}

export interface ReviewSnapshot {
  files: GitFile[]
}

export function reviewFileDiff(taskId: string, file: string): Promise<string> {
  return invoke('review_file_diff', { taskId, file })
}

export function reviewSnapshot(taskId: string): Promise<ReviewSnapshot> {
  return invoke('review_snapshot', { taskId })
}

export interface GitSyncStatus {
  remote: string
  target: string
  ahead: number
  behind: number
  tracked: boolean
  remoteTip: string | null
  localTip: string
}

export type GitSyncAction = 'fetch' | 'pull' | 'push' | 'forcePush'

export function syncGit(taskId: string, action: GitSyncAction, status: GitSyncStatus): Promise<GitSnapshot> {
  const { remote, target, remoteTip, localTip } = status
  return invoke('sync_git', { taskId, request: { action, remote, target, remoteTip, localTip } })
}

export interface GitSnapshot {
  branch: string | null
  sync?: GitSyncStatus | null
  tracking: string | null
  projectRoot: { branch: string | null; tracking: string | null; files: GitFile[] } | null
  branches: string[]
  history: { id: string; author: string; time: string; subject: string }[]
  files: GitFile[]
  lineStats: Array<{ path: string; added: number | null; removed: number | null }>
  stagedRevision: string
  mergeBlocked: string | null
  stagedDiff: string
  unstagedDiff: string
}

export function gitSnapshot(taskId: string): Promise<GitSnapshot> {
  return invoke('git_snapshot', { taskId })
}

export interface GitFileDiff {
  staged: string
  unstaged: string
  revision: string
  canDiscard: boolean
}

export function gitFileDiff(taskId: string, file: string): Promise<GitFileDiff> {
  return invoke('git_file_diff', { taskId, file })
}

export interface WorkspaceFileEntry {
  name: string
  path: string
  directory: boolean
  ignored: boolean
}

export interface DirectoryListing {
  entries: WorkspaceFileEntry[]
  incomplete: boolean
}

export interface FileChange {
  path: string
  kind: 'added' | 'modified' | 'deleted' | 'renamed'
  originalPath: string | null
}

export interface WorkspaceGitStatus {
  branch: string | null
  commit: string | null
  changeCount: number
}

export type FileWatchUpdate = { type: 'changes'; files: FileChange[]; git: WorkspaceGitStatus | null } | { type: 'error'; message: string }

interface WorkspaceFileWatch {
  listeners: Set<(update: FileWatchUpdate) => void>
  ready: Promise<string>
  latest?: FileWatchUpdate
}

const workspaceFileWatches = new Map<string, WorkspaceFileWatch>()

export async function watchWorkspaceFiles(projectId: string, taskId: string | null, onUpdate: (update: FileWatchUpdate, replayed: boolean) => void): Promise<() => Promise<void>> {
  const key = JSON.stringify([projectId, taskId])
  let watch = workspaceFileWatches.get(key)
  if (!watch) {
    const subscription: WorkspaceFileWatch = {
      listeners: new Set(),
      ready: Promise.resolve().then(() => {
        const channel = new Channel<FileWatchUpdate>((update) => {
          subscription.latest = update
          for (const listener of subscription.listeners) listener(update)
        })
        return invoke<string>('watch_workspace_files', { projectId, taskId, channel })
      }),
    }
    workspaceFileWatches.set(key, subscription)
    watch = subscription
  }
  const listener = (update: FileWatchUpdate) => onUpdate(update, false)
  watch.listeners.add(listener)
  if (watch.latest) onUpdate(watch.latest, true)
  try {
    const watchId = await watch.ready
    return async () => {
      if (!watch.listeners.delete(listener) || watch.listeners.size) return
      workspaceFileWatches.delete(key)
      await invoke('unwatch_workspace_files', { watchId })
    }
  } catch (error) {
    if (workspaceFileWatches.get(key) === watch) workspaceFileWatches.delete(key)
    throw error
  }
}

export interface TextFile {
  firstLine: number
  lines: Array<Array<{ text: string; color: string | null }>>
  truncated: boolean
}

export function listFiles(projectId: string, taskId: string | null, path: string, showDotfiles: boolean, speculative = false): Promise<DirectoryListing> {
  const args = { projectId, taskId, path, showDotfiles }
  return speculative ? nativeInvoke('list_files', args) : invoke('list_files', args)
}

export function readWorkspaceFile(projectId: string, taskId: string | null, path: string, line: number | null): Promise<TextFile> {
  return invoke('read_workspace_file', { projectId, taskId, path, line })
}

export type FileAction = 'edit' | 'reveal'

export function actOnWorkspaceFile(projectId: string, taskId: string | null, path: string, action: FileAction): Promise<void> {
  return invoke('act_on_workspace_file', { projectId, taskId, path, action })
}

export interface FileSearchQuery {
  mode: 'name' | 'contents' | 'path'
  query: string
  showDotfiles: boolean
}

export interface FileSearchResult {
  matches: Array<{ path: string; line: number | null; excerpt: string | null }>
  incomplete: boolean
}

export function reserveFileSearch(): Promise<string> {
  return invoke('reserve_file_search')
}

export function searchWorkspaceFiles(searchId: string, projectId: string, taskId: string | null, query: FileSearchQuery): Promise<FileSearchResult> {
  return nativeInvoke('search_workspace_files', { searchId, projectId, taskId, query })
}

export function cancelFileSearch(searchId: string): Promise<void> {
  return invoke('cancel_file_search', { searchId })
}

export type GitMutation =
  | { type: 'stage'; path: string | null }
  | { type: 'unstage'; path: string }
  | { type: 'commit'; message: string; expected: string }
  | { type: 'amend'; message: string; expected: string }
  | { type: 'discard'; path: string; expected: string }
  | { type: 'checkout'; branch: string }
  | { type: 'createBranch'; branch: string }
  | { type: 'squashMerge' }
  | { type: 'mergeEach' }

export function mutateGit(taskId: string, mutation: GitMutation): Promise<GitSnapshot> {
  return invoke('mutate_git', { taskId, mutation })
}

export type ReviewAction =
  | { type: 'approve' }
  | { type: 'archive' }
  | { type: 'archiveConversation'; confirmationToken?: string }
  | { type: 'reopen' }
  | { type: 'sendNote'; text: string }
  | { type: 'sendQueuedNote' }
  | { type: 'removeQueuedNote' }

export function reviewTask(taskId: string, action: ReviewAction): Promise<TaskWorkspace> {
  return invoke('review_task', { taskId, action })
}

export function reviewTaskLists(): Promise<TaskList[]> {
  return invoke('review_task_lists')
}

export function archiveReviewed(taskIds: string[]): Promise<void> {
  return invoke('archive_reviewed', { taskIds })
}

export type ModelAgent = Exclude<Agent, 'freebuff'>

export interface AgentModelSelection {
  model?: string | null
  effort?: string | null
}

export interface AgentModelFallback extends AgentModelSelection {
  agent: ModelAgent
  model: string
}

export interface AgentModelPreferences extends AgentModelSelection {
  fallbacks?: AgentModelFallback[]
}

export interface SettingsValues {
  'agents.model_preferences': Partial<Record<ModelAgent, AgentModelPreferences>>
  'agents.priority': PoolAgent[]
  'onboarding.completed': boolean
  theme: 'system' | 'light' | 'dark'
  'appearance.density': 'compact' | 'comfortable'
  'tasks.show_archived': boolean
  'appearance.send_accent': 'Blue' | 'Violet' | 'Teal' | 'Amber' | 'Neutral'
  'notifications.enabled': boolean
  'attachments.max_file_bytes': number
  'terminal.scrollback_lines': number
  'files.show_dotfiles': boolean
  environment: ProjectEnvironment | null
  'worktree.setup': WorktreeSetup | null
  'preview.servers': PreviewService[]
  'preview.url': string | null
  'preview.urls': string[]
}

export interface PreviewService { name: string; command: string; portVariable?: string | null }

export interface ProjectAction { name: string; icon: string; command: string }
export interface ProjectEnvironment { sourceHash: string; setup: string; actions: ProjectAction[] }
export interface ProjectEnvironmentSnapshot { current: ProjectEnvironment | null; source: ProjectEnvironment | null; warning?: string | null }

export function projectEnvironment(projectId: string): Promise<ProjectEnvironmentSnapshot> {
  return invoke('project_environment', { projectId })
}

export function saveProjectEnvironment(projectId: string, previous: ProjectEnvironment | null, environment: ProjectEnvironment): Promise<ProjectEnvironmentSnapshot> {
  return invoke('save_project_environment', { projectId, previous, environment })
}

export type SettingKey = keyof SettingsValues

export interface SettingsSnapshot {
  app: Partial<SettingsValues>
  projects: Record<string, Partial<SettingsValues>>
  projectLocal?: Record<string, Partial<SettingsValues>>
  defaults: SettingsValues
  warning: string | null
}

export interface SettingsEdit {
  projectId: string | null
  key: SettingKey
  previous: SettingsValues[SettingKey] | null
  value: SettingsValues[SettingKey] | null
}

export function reloadSettings(): Promise<SettingsSnapshot> {
  return invoke('reload_settings')
}

export function setSetting(edit: SettingsEdit): Promise<SettingsSnapshot> {
  return invoke('set_setting', { edit })
}

export function setTerminalAppearance(light: boolean, moreContrast: boolean): Promise<void> {
  return invoke('set_terminal_appearance', { appearance: { light, moreContrast } })
}

export function notifyTaskNeedsInput(taskId: string): Promise<void> {
  return invoke('notify_task_needs_input', { taskId })
}
