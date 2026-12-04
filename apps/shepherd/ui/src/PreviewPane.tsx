import { For, Show, createEffect, createMemo, createSignal, createUniqueId, on, onCleanup } from 'solid-js'

import { discoverPreviewUrls, openProjectAnnotationWrapper, openProjectPreview, startPreviewServers, type AttachmentLimit, type PreviewService } from './bridge'
import { reportError } from './diagnostics'
import { plainTextInput } from './textInput'

interface PreviewPaneProps {
  projectId: string
  taskId?: string
  taskHasWorktree: boolean
  url?: string | null
  additionalUrls: string[]
  canSaveUrls: boolean
  onSaveUrls: (urls: string[]) => Promise<void>
  servers: PreviewService[]
  shown: boolean
  canAddToPrompt: boolean
  attachmentLimit?: AttachmentLimit
  onAddToPrompt: (annotations: PreviewAnnotation[]) => Promise<void>
  onProjectSettings: () => void
  onShowTerminals: () => void
}

export function PreviewPane(props: PreviewPaneProps) {
  const [opened, setOpened] = createSignal(false)
  const [runtimeUrl, setRuntimeUrl] = createSignal<string>()
  const [starting, setStarting] = createSignal(false)
  const [startError, setStartError] = createSignal('')
  const [attempt, setAttempt] = createSignal(0)
  const [activeUrl, setActiveUrl] = createSignal<string>()
  const tabPrefix = createUniqueId()
  const urls = createMemo(() => [...new Set([runtimeUrl(), ...props.additionalUrls].flatMap((url) => {
    if (!url) return []
    try {
      const address = new URL(url)
      const loopback = address.hostname === 'localhost' || address.hostname === '[::1]' ||
        /^127(?:\.\d{1,3}){3}$/.test(address.hostname)
      return loopback && ['http:', 'https:'].includes(address.protocol) && !address.username && !address.password
        ? [address.href] : []
    } catch { return [] }
  }))])
  const selectedUrl = () => {
    const selected = activeUrl()
    return selected && urls().includes(selected) ? selected : urls()[0]
  }
  const configured = () => !!props.url || props.additionalUrls.length > 0
  let generation = 0
  onCleanup(() => { generation += 1 })
  createEffect(() => { if (props.shown) setOpened(true) })
  createEffect(on(() => [props.shown, props.projectId, props.taskId, props.taskHasWorktree, props.url, props.additionalUrls.join('\n'), JSON.stringify(props.servers), attempt()] as const, ([shown, projectId, taskId, hasWorktree, url]) => {
    const current = ++generation
    if (!shown) return
    setStartError('')
    if (!props.servers.length || !configured()) {
      setRuntimeUrl(url?.includes('${PORT}') ? undefined : url ?? undefined)
      if (url?.includes('${PORT}')) setStartError('Add a preview server with port variable PORT to use this URL.')
      setStarting(false)
      return
    }
    setRuntimeUrl(undefined)
    if (!taskId || !hasWorktree) { setStarting(false); setStartError('Select a task with a worktree to start its preview servers.'); return }
    setStarting(true)
    void startPreviewServers(projectId, taskId).then((result) => {
      if (current === generation) setRuntimeUrl(result.url)
    }).catch((failure) => {
      if (current === generation) setStartError(typeof failure === 'object' && failure !== null && 'message' in failure ? String(failure.message) : String(failure))
    }).finally(() => { if (current === generation) setStarting(false) })
  }))

  return (
    <Show when={opened() || props.shown}>
      <div class="preview-pane__view" hidden={!props.shown}>
        <Show when={starting()}><p class="empty" role="status">Starting preview servers…</p></Show>
        <Show when={startError()}>{(message) => <div class="terminal-pane__bar preview-pane__bar">
          <p class="entry__notice--error" role="alert">{message()}</p>
          <button type="button" onClick={props.onShowTerminals}>View terminals</button>
          <button type="button" onClick={() => setAttempt((value) => value + 1)}>Retry</button>
        </div>}</Show>
        <Show when={urls().length} fallback={
          <Show when={!configured()}><PreviewSuggestions {...props} enabled={props.shown} /></Show>
        }>
          <Show when={urls().length > 1}>
            <div class="preview-pane__tabs" role="tablist" aria-label="Preview URLs" onKeyDown={(event) => {
              const keys = ['ArrowLeft', 'ArrowRight', 'Home', 'End']
              if (!keys.includes(event.key) || event.altKey || event.metaKey || event.ctrlKey) return
              const tabs = Array.from(event.currentTarget.querySelectorAll('button'))
              const index = tabs.findIndex((tab) => tab === event.target)
              if (index < 0) return
              event.preventDefault()
              const next = event.key === 'Home' ? 0 : event.key === 'End' ? tabs.length - 1
                : (index + (event.key === 'ArrowRight' ? 1 : -1) + tabs.length) % tabs.length
              tabs[next]?.click()
              tabs[next]?.focus()
            }}>
              <For each={urls()}>{(url, index) =>
                <button type="button" class="project-action preview-pane__tab" role="tab"
                  id={`${tabPrefix}-tab-${index()}`} aria-controls={`${tabPrefix}-panel-${index()}`}
                  aria-selected={selectedUrl() === url} tabIndex={selectedUrl() === url ? 0 : -1}
                  title={url} onClick={() => setActiveUrl(url)}>
                  {url.replace(/^https?:\/\//, '').replace(/\/$/, '')}
                </button>
              }</For>
            </div>
          </Show>
          <For each={urls()}>{(url, index) =>
            <div class="preview-pane__page" hidden={selectedUrl() !== url}
              role={urls().length > 1 ? 'tabpanel' : undefined} id={`${tabPrefix}-panel-${index()}`}
              aria-labelledby={urls().length > 1 ? `${tabPrefix}-tab-${index()}` : undefined}>
              <ProjectPreview {...props} url={url} shown={props.shown && selectedUrl() === url} />
            </div>
          }</For>
        </Show>
      </div>
    </Show>
  )
}

function PreviewSuggestions(props: Pick<PreviewPaneProps, 'projectId' | 'canSaveUrls' | 'onSaveUrls' | 'onProjectSettings'> & { enabled: boolean }) {
  const [suggestions, setSuggestions] = createSignal<string[]>([])
  const [selected, setSelected] = createSignal(new Set<string>())
  const [error, setError] = createSignal('')
  const [saving, setSaving] = createSignal(false)
  const [checked, setChecked] = createSignal(false)
  createEffect(() => {
    if (!props.enabled) return
    let active = true
    let timer: number | undefined
    const discover = async () => {
      try {
        const urls = await discoverPreviewUrls(props.projectId)
        if (!active) return
        setSuggestions(urls)
        setError('')
      } catch (failure) {
        if (active) {
          setSuggestions([])
          setError(failure instanceof Error ? failure.message : String((failure as { message?: string })?.message ?? failure))
        }
      } finally {
        if (active) {
          setChecked(true)
          timer = window.setTimeout(() => void discover(), 5000)
        }
      }
    }
    void discover()
    onCleanup(() => { active = false; window.clearTimeout(timer) })
  })
  const chosen = () => suggestions().filter((url) => selected().has(url))
  async function save() {
    setSaving(true)
    try {
      await props.onSaveUrls(chosen())
    } catch (failure) {
      reportError('save_preview_urls', failure)
    } finally {
      setSaving(false)
    }
  }
  return (
    <div class="preview-pane__suggestions">
      <p class="empty">Set a preview URL for this project.</p>
      <button class="project-action" type="button" onClick={props.onProjectSettings}>Project settings</button>
      <Show when={error()}>{(message) => <p role="status">{message()}</p>}</Show>
      <Show when={suggestions().length} fallback={<Show when={props.enabled && !checked()}><p role="status">Looking for servers in project terminals…</p></Show>}>
        <fieldset disabled={saving() || !props.canSaveUrls}>
          <legend>Servers running in project terminals</legend>
          <For each={suggestions()}>{(url) => <label>
            <input type="checkbox" checked={selected().has(url)} onChange={(event) => {
              const next = new Set(selected())
              if (event.currentTarget.checked) next.add(url)
              else next.delete(url)
              setSelected(next)
            }} />
            {url}
          </label>}</For>
          <button class="project-action" type="button" disabled={!chosen().length} onClick={() => void save()}>Use selected URLs</button>
        </fieldset>
      </Show>
    </div>
  )
}

interface ElementSelection {
  url: string
  selector: string
  excerpt: string
  bounds: { x: number; y: number; width: number; height: number }
  computedStyles?: Record<string, string>
}

interface ScreenshotSelection {
  url: string
  screenshot: { file: File; x: number; y: number; width: number; height: number }
}

type PreviewSelection = ElementSelection | ScreenshotSelection
export type PreviewAnnotation = PreviewSelection & { note: string }

function selectionLabel(selection: PreviewSelection) {
  if ('selector' in selection) return selection.selector
  return `Screenshot at (${selection.screenshot.x}, ${selection.screenshot.y})`
}

function readSelection(data: unknown, origin: string): ElementSelection | undefined {
  if (typeof data !== 'object' || data === null) return
  const { url, selector, excerpt, bounds, computedStyles } = data as Partial<ElementSelection>
  if (typeof url !== 'string' || url.length > 8192 || typeof selector !== 'string' || !selector || selector.length > 2048
    || typeof excerpt !== 'string' || excerpt.length > 160 || !bounds || typeof bounds !== 'object') return
  let address: URL
  try { address = new URL(url) } catch { return }
  if (address.origin !== origin || address.username || address.password) return
  const { x, y, width, height } = bounds
  if (![x, y, width, height].every(Number.isFinite) || width < 0 || height < 0) return
  if (computedStyles !== undefined && (typeof computedStyles !== 'object' || computedStyles === null
    || Array.isArray(computedStyles) || Object.keys(computedStyles).length > 32
    || Object.entries(computedStyles).some(([name, value]) => !name || name.length > 64
      || typeof value !== 'string' || value.length > 256))) return
  return { url: address.href, selector, excerpt, bounds: { x, y, width, height }, computedStyles }
}

function ProjectPreview(props: PreviewPaneProps & { url: string }) {
  const [revision, setRevision] = createSignal(1)
  const [opening, setOpening] = createSignal(false)
  const [openingWrapper, setOpeningWrapper] = createSignal(false)
  const [annotationError, setAnnotationError] = createSignal('')
  const [selecting, setSelecting] = createSignal<'waiting' | 'ready'>()
  const [selection, setSelection] = createSignal<PreviewSelection>()
  const [screenshotMode, setScreenshotMode] = createSignal(false)
  const [adding, setAdding] = createSignal(false)
  const [note, setNote] = createSignal('')
  const [annotations, setAnnotations] = createSignal<PreviewAnnotation[]>([])
  const origin = new URL(props.url).origin
  const canFrame = origin !== window.location.origin
  let frame: HTMLIFrameElement | undefined
  let noteInput: HTMLTextAreaElement | undefined
  let selectionPort: MessagePort | undefined
  let responseTimer: number | undefined

  function stopSelection() {
    window.clearTimeout(responseTimer)
    selectionPort?.postMessage('cancel')
    selectionPort?.close()
    selectionPort = undefined
    setSelecting(undefined)
  }

  createEffect(() => { if (!props.shown) stopSelection() })
  createEffect(() => { if (selection()) noteInput?.focus() })
  onCleanup(stopSelection)

  function useScreenshot(message = '') {
    stopSelection()
    setAnnotationError(message)
    setScreenshotMode(true)
  }

  function selectElement() {
    const target = frame?.contentWindow
    if (!target) return
    const { port1, port2 } = new MessageChannel()
    selectionPort = port1
    setAnnotationError('')
    setSelecting('waiting')
    responseTimer = window.setTimeout(() => {
      useScreenshot('Element selection is unavailable for this page.')
    }, 1500)
    port1.onmessage = ({ data }) => {
      if (selectionPort !== port1) return
      if (data?.type === 'ready') {
        window.clearTimeout(responseTimer)
        setSelecting('ready')
        return
      }
      stopSelection()
      if (data?.type === 'cancelled') return
      const selected = data?.type === 'selected' && readSelection(data, origin)
      if (selected) {
        setNote('')
        setSelection(selected)
      } else {
        useScreenshot('Could not identify this element.')
      }
    }
    target.postMessage('shepherd:annotate-preview', origin, [port2])
  }

  function queueNote(event: SubmitEvent) {
    event.preventDefault()
    const selected = selection()
    const text = note().trim()
    if (!selected || !text) return
    setAnnotations((queued) => [...queued, { ...selected, note: text }])
    setSelection(undefined)
  }

  async function addToPrompt() {
    const queued = annotations()
    if (adding() || !props.canAddToPrompt || !queued.length) return
    setAdding(true)
    setAnnotationError('')
    try {
      await props.onAddToPrompt(queued)
      setAnnotations((current) => current.filter((annotation) => !queued.includes(annotation)))
    } catch (failure) {
      reportError('add_preview_annotations', failure)
    } finally {
      setAdding(false)
    }
  }

  async function open() {
    setOpening(true)
    try {
      await openProjectPreview(props.projectId, props.taskId, props.url)
    } catch (failure) {
      reportError('open_project_preview', failure)
    } finally {
      setOpening(false)
    }
  }

  async function openWrapper() {
    setOpeningWrapper(true)
    try {
      await openProjectAnnotationWrapper(props.projectId, props.taskId ?? null, props.url)
    } catch (failure) {
      reportError('open_project_annotation_wrapper', failure)
    } finally {
      setOpeningWrapper(false)
    }
  }

  return (
    <section class="preview-pane" aria-label="Project preview">
      <div class="terminal-pane__bar preview-pane__bar">
        <p class="preview-pane__address">{props.url}</p>
        <button type="button" onClick={() => {
          stopSelection()
          setAnnotationError('')
          setScreenshotMode(false)
          setRevision((value) => value + 1)
        }}>Reload</button>
        <button type="button" onClick={open} disabled={opening()}>Open in browser</button>
        <button type="button" onClick={openWrapper} disabled={openingWrapper()}>Open annotation wrapper</button>
        <button type="button" onClick={props.onProjectSettings}>Project settings</button>
        <Show when={selecting()} fallback={
          <button type="button" disabled={!canFrame || !!selection() || screenshotMode()} onClick={selectElement}>Annotate</button>
        }>
          <button type="button" onClick={stopSelection}>Cancel selection</button>
          <span role="status">{selecting() === 'ready' ? 'Click an element or press Escape.' : 'Waiting for the preview…'}</span>
        </Show>
        <button type="button" disabled={!!selection() || screenshotMode()} onClick={() => useScreenshot()}>Screenshot note</button>
      </div>
      <Show when={annotationError()}>{(message) => <p class="entry__notice--error" role="alert">{message()}</p>}</Show>
      <Show when={selection()}>
        {(selected) => <form class="preview-pane__note" onSubmit={queueNote}>
          <p><code>{selectionLabel(selected())}</code></p>
          <label>
            Annotation note
            <textarea {...plainTextInput} ref={noteInput} rows={2} maxLength={4000} value={note()} onInput={(event) => setNote(event.currentTarget.value)} />
          </label>
          <div class="terminal-pane__bar">
            <button type="submit" disabled={!note().trim()}>Queue annotation</button>
            <button type="button" onClick={() => setSelection(undefined)}>Discard note</button>
          </div>
        </form>}
      </Show>
      <Show when={annotations().length}>
        <div class="preview-pane__note">
          <ul aria-label="Queued annotations">
            <For each={annotations()}>{(annotation) => <li>
              <p><code>{selectionLabel(annotation)}</code></p>
              <p>{annotation.note}</p>
              <div class="terminal-pane__bar"><button type="button" disabled={adding()} onClick={() =>
                setAnnotations((queued) => queued.filter((entry) => entry !== annotation))}>Remove annotation</button></div>
            </li>}</For>
          </ul>
          <div class="terminal-pane__bar">
            <button type="button" onClick={addToPrompt} disabled={adding() || !props.canAddToPrompt}>Add to prompt</button>
          </div>
        </div>
      </Show>
      <Show when={screenshotMode()}>
        <ScreenshotPicker url={props.url} limit={props.attachmentLimit} onCancel={() => setScreenshotMode(false)} onSelect={(selected) => {
          setScreenshotMode(false)
          setAnnotationError('')
          setNote('')
          setSelection(selected)
        }} />
      </Show>
      <Show when={canFrame}
        fallback={<p class="entry__notice--error" role="alert">Choose a preview URL on a different origin from Shepherd.</p>}>
        <Show when={revision()} keyed>
          {(_revision) => <iframe ref={frame} title="Project website" src={props.url}
            hidden={screenshotMode()}
            sandbox="allow-scripts allow-same-origin" referrerpolicy="no-referrer" onLoad={() => {
              if (!selectionPort) return
              stopSelection()
              setAnnotationError('The preview changed. Select Annotate again.')
            }} />}
        </Show>
      </Show>
    </section>
  )
}

function ScreenshotPicker(props: { url: string; limit?: AttachmentLimit; onSelect: (selection: ScreenshotSelection) => void; onCancel: () => void }) {
  const [image, setImage] = createSignal<{ file: File; source: string }>()
  const [error, setError] = createSignal('')
  let picture: HTMLImageElement | undefined

  createEffect(() => {
    const current = image()
    if (current) onCleanup(() => URL.revokeObjectURL(current.source))
  })

  function choose(file: File | undefined) {
    if (!file) return
    setImage(undefined)
    if (!props.limit) {
      setError('The attachment limit is unavailable for this project.')
      return
    }
    if (!['image/png', 'image/jpeg'].includes(file.type) || file.size === 0 || file.size > props.limit.bytes) {
      setError(`Choose a PNG or JPEG screenshot up to ${props.limit.label}.`)
      return
    }
    setError('')
    setImage({ file, source: URL.createObjectURL(file) })
  }

  function pickPoint(event: MouseEvent) {
    const current = image()
    if (!current || !picture?.naturalWidth || !picture.naturalHeight) return
    const { naturalWidth: width, naturalHeight: height } = picture
    const rectangle = picture.getBoundingClientRect()
    if (!rectangle.width || !rectangle.height) return
    const relativeX = event.detail ? (event.clientX - rectangle.left) / rectangle.width : 0.5
    const relativeY = event.detail ? (event.clientY - rectangle.top) / rectangle.height : 0.5
    const x = Math.min(width - 1, Math.max(0, Math.floor(relativeX * width)))
    const y = Math.min(height - 1, Math.max(0, Math.floor(relativeY * height)))
    props.onSelect({ url: props.url, screenshot: { file: current.file, x, y, width, height } })
  }

  return (
    <div class="preview-pane__note">
      <p>Take a screenshot of the page in your browser, then choose the image and mark a point.</p>
      <label>
        Choose screenshot
        <input type="file" accept="image/png,image/jpeg" onChange={(event) => choose(event.currentTarget.files?.[0])} />
      </label>
      <Show when={error()}>{(message) => <p role="alert" class="entry__notice--error">{message()}</p>}</Show>
      <Show when={image()}>
        {(current) => <button type="button" class="preview-pane__screenshot" aria-label="Mark a point on the screenshot" onClick={pickPoint}>
          <img ref={picture} src={current().source} alt="Screenshot to annotate" onError={() => {
            setImage(undefined)
            reportError('read_preview_screenshot', 'Could not read the screenshot image.')
          }} />
        </button>}
      </Show>
      <div class="terminal-pane__bar"><button type="button" onClick={props.onCancel}>Cancel screenshot</button></div>
    </div>
  )
}
