import { useEffect, useMemo, useRef, useState } from 'react'
import clsx from 'clsx'
import { buildReport, logLine } from './lib/diag'
import { call, relaunchAsAdmin, isTauri, on, onFileDrop, openUrl, pickFiles, pickSavePath, LINE_URL, TIKTOK_URL } from './lib/api'
import { checkUpdate, resolveUnsaved } from './lib/update'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { LogicalSize } from '@tauri-apps/api/dpi'
import { bankName, setLanguage, t } from './lib/i18n'
import { ALL_KEYS, hex } from './lib/layout'
import { isTextEntry, scanCode } from './lib/keys'
import { applyTheme } from './lib/theme'
import Toolbar from './components/Toolbar'
import BankTabs from './components/BankTabs'
import KeyboardGrid from './components/KeyboardGrid'
import PadGrid from './components/PadGrid'
import KeyPanel from './components/KeyPanel'
import ChannelsMeter from './components/ChannelsMeter'
import PrefsDialog from './components/PrefsDialog'
import MidiDialog from './components/MidiDialog'
import RemoteDialog from './components/RemoteDialog'
import KeyMenu from './components/KeyMenu'
import Waveform from './components/Waveform'
import UpdateBanner from './components/UpdateBanner'

const CAPS = {}
ALL_KEYS.forEach((entry) => {
  CAPS[entry.id] = entry.b === 'numpad' && entry.label !== 'Num' ? 'Num ' + entry.label : entry.label
})

// Compact mode shrinks the window to the keyboard drawing; the size before it is kept here so
// "show menus" puts the window back (also after a restart in compact mode).
const WINDOW_BEFORE_COMPACT = 'ssc.windowBeforeCompact'

async function fitWindowToKeyboard(w, h) {
  if (!isTauri) return
  const win = getCurrentWindow()
  if (!localStorage.getItem(WINDOW_BEFORE_COMPACT)) {
    const size = (await win.innerSize()).toLogical(await win.scaleFactor())
    const max = await win.isMaximized()
    localStorage.setItem(WINDOW_BEFORE_COMPACT, JSON.stringify({ w: size.width, h: size.height, max }))
  }
  await win.unmaximize()
  await win.setMinSize(new LogicalSize(240, 160))
  // Never larger than the screen (portrait monitors): the keys then fit the smaller window.
  const k = Math.min(1, (window.screen.availWidth * 0.95) / w, (window.screen.availHeight * 0.9) / h)
  await win.setSize(new LogicalSize(Math.ceil(w * k), Math.ceil(h * k)))
}

async function restoreWindow() {
  if (!isTauri) return
  const win = getCurrentWindow()
  const saved = JSON.parse(localStorage.getItem(WINDOW_BEFORE_COMPACT) || 'null')
  localStorage.removeItem(WINDOW_BEFORE_COMPACT)
  await win.setMinSize(new LogicalSize(900, 560)) // tauri.conf.json minWidth/minHeight
  if (!saved || saved.max) return win.maximize()
  await win.unmaximize() // the user may have maximized the keyboard-only window
  await win.setSize(new LogicalSize(Math.max(900, saved.w), Math.max(560, saved.h)))
}

function baseName(path) {
  if (!path) return ''
  return path.split(/[\\/]/).pop().replace(/\.[^.]+$/, '')
}

function useSubscribe(event, handler) {
  const ref = useRef(handler)
  ref.current = handler
  useEffect(() => {
    let unlisten = null
    let cancelled = false
    on(event, (payload) => ref.current(payload)).then((fn) => {
      if (cancelled) fn()
      else unlisten = fn
    })
    return () => {
      cancelled = true
      if (unlisten) unlisten()
    }
  }, [event])
}

export default function App() {
  const [appState, setAppState] = useState(null)
  const [selected, setSelected] = useState([])
  const [anchor, setAnchor] = useState(null)
  const [pressed, setPressed] = useState(() => new Set())
  const [voices, setVoices] = useState({})
  const [update, setUpdate] = useState(null)
  const [meter, setMeter] = useState({ l: 0, r: 0 })
  const [toasts, setToasts] = useState([])
  const [hovered, setHovered] = useState(null)
  const [focused, setFocused] = useState(() => document.hasFocus())
  const [prefsOpen, setPrefsOpen] = useState(false)
  const [midiOpen, setMidiOpen] = useState(false)
  const [channelsOpen, setChannelsOpen] = useState(true)
  const [menu, setMenu] = useState(null)
  const [ghost, setGhost] = useState(null)
  // Short screens (1366x768 laptops) start with the trim dock folded so the keys keep their size.
  const [trimOpen, setTrimOpen] = useState(() => {
    const saved = localStorage.getItem('ssc.trim')
    return saved ? saved !== '0' : window.innerHeight >= 820
  })

  const dragRef = useRef(null)
  const bankRef = useRef(null)
  const activeBankRef = useRef(0)
  const toastSeq = useRef(0)

  useEffect(() => {
    let cancelled = false
    call('get_state')
      .then((state) => {
        if (!cancelled) setAppState(state)
      })
      .catch(() => {})
    return () => {
      cancelled = true
    }
  }, [])

  useSubscribe('state', (next) => setAppState(next))

  useSubscribe('voice', (event) => {
    setVoices((previous) => {
      const next = { ...previous }
      if (event.kind === 'ended') {
        delete next[event.voice]
      } else {
        const current = previous[event.voice]
        next[event.voice] = {
          key: event.key,
          voice: event.voice,
          pos: event.pos != null ? event.pos : current ? current.pos : 0,
          len: event.len != null ? event.len : current ? current.len : 0,
          paused: event.kind === 'paused',
        }
      }
      return next
    })
  })

  useSubscribe('progress', (list) => {
    if (!Array.isArray(list) || list.length === 0) return
    setVoices((previous) => {
      let changed = false
      const next = { ...previous }
      for (const item of list) {
        const current = next[item.voice]
        if (!current) continue
        next[item.voice] = { ...current, pos: item.pos, len: item.len || current.len }
        changed = true
      }
      return changed ? next : previous
    })
  })

  useSubscribe('meter', (event) => setMeter({ l: event.l, r: event.r }))

  useSubscribe('key-down', (event) => {
    setPressed((previous) => {
      const next = new Set(previous)
      next.add(event.key)
      return next
    })
    // A helper's press glows sky blue for a moment, so the VJ sees who played it.
    if (event.remote) {
      setRemoteKeys((previous) => new Set(previous).add(event.key))
      clearTimeout(remoteGlow.current[event.key])
      remoteGlow.current[event.key] = setTimeout(() => {
        setRemoteKeys((previous) => {
          const next = new Set(previous)
          next.delete(event.key)
          return next
        })
      }, 700)
    }
  })

  const [remote, setRemote] = useState(null)
  const [remoteOpen, setRemoteOpen] = useState(false)
  const [remoteKeys, setRemoteKeys] = useState(() => new Set())
  const remoteGlow = useRef({})
  useSubscribe('remote', (info) => setRemote(info))
  useEffect(() => {
    call('remote_info').then(setRemote, () => {})
  }, [])

  useSubscribe('key-up', (event) => {
    setPressed((previous) => {
      if (!previous.has(event.key)) return previous
      const next = new Set(previous)
      next.delete(event.key)
      return next
    })
  })

  function pushToast(event) {
    const id = ++toastSeq.current
    const text = event.key ? t(event.key, event.vars) : event.text
    logLine(event.level || 'info', event.key || event.text)
    setToasts((previous) => [...previous, { id, level: event.level || 'info', text, path: event.path, action: event.action }])
    setTimeout(() => {
      setToasts((previous) => previous.filter((item) => item.id !== id))
    }, event.ms || (event.path ? 10000 : 4000))
  }

  useSubscribe('toast', pushToast)
  // A .sscmap double-clicked while the app runs: same unsaved-changes prompt as File > Open.
  useSubscribe('open-request', async (path) => {
    if (await resolveUnsaved(stateRef.current)) call('open_keymap', { path })
  })

  // The focused app runs as Administrator, so Windows keeps its keys from our hook.
  useSubscribe('elevated-focus', (event) =>
    pushToast({
      level: 'warn',
      key: 'elevated.focus',
      vars: { app: event.app },
      ms: 15000,
      action: { label: t('elevated.relaunch'), run: relaunchAsAdmin },
    }),
  )

  // Copy a support report, then open the LINE chat so the user can paste it there.
  async function copyLog() {
    const devices = await call('list_output_devices').catch(() => [])
    const elevated = await call('is_elevated').catch(() => false)
    const report = await buildReport(appState, devices, elevated)
    try {
      await navigator.clipboard.writeText(report)
    } catch {
      pushToast({ level: 'error', key: 'diag.copyFailed' })
      return
    }
    pushToast({ level: 'success', key: 'diag.copied' })
    setTimeout(() => openUrl(LINE_URL), 1200)
  }

  useEffect(() => {
    const onToast = (e) => pushToast(e.detail)
    window.addEventListener('ssc-toast', onToast)
    return () => window.removeEventListener('ssc-toast', onToast)
  }, [])

  useEffect(() => {
    applyTheme(appState ? appState.prefs.theme : 'dark')
  }, [appState && appState.prefs.theme])

  useEffect(() => {
    if (!appState) return
    const bank = appState.keymap.activeBank
    activeBankRef.current = bank
    if (bankRef.current !== null && bankRef.current !== bank) {
      setSelected([])
      setAnchor(null)
    }
    bankRef.current = bank
  }, [appState])

  // Focused-window key path (the background hook is blind while our window has focus).
  const stateRef = useRef(null)
  stateRef.current = appState

  // Look for a new version once, a few seconds after start (notify only; never installs itself).
  // Keyed on "loaded", not on appState: every state event would otherwise cancel the timer.
  const loaded = appState !== null
  useEffect(() => {
    if (!loaded || !isTauri || stateRef.current.prefs.checkUpdates === false) return undefined
    const timer = setTimeout(async () => {
      const found = await checkUpdate()
      if (found && found.version !== stateRef.current.prefs.skippedVersion) setUpdate(found)
    }, 5000)
    return () => clearTimeout(timer)
  }, [loaded])

  // Closing with unsaved changes asks first (Save / Don't save / Cancel).
  useEffect(() => {
    if (!isTauri) return undefined
    let unlisten = null
    let disposed = false
    getCurrentWindow()
      .onCloseRequested(async (event) => {
        if (!(await resolveUnsaved(stateRef.current))) event.preventDefault()
      })
      .then((fn) => {
        if (disposed) fn()
        else unlisten = fn
      })
    return () => {
      disposed = true
      if (unlisten) unlisten()
    }
  }, [])
  useEffect(() => {
    const held = new Set()
    function onKeyDown(event) {
      if (isTextEntry(event.target)) {
        if (event.code === 'Escape') event.target.blur()
        return
      }
      // AltGr arrives as Ctrl+Alt: AltGr+Z is a letter on some layouts, not undo.
      const ctrl = (event.ctrlKey || event.metaKey) && !event.altKey
      // A Latin letter as typed (AZERTY/QWERTZ keep their own Z/Y); a Thai letter by its physical key.
      const lower = /^[a-z]$/i.test(event.key) || !event.code.startsWith('Key') ? event.key.toLowerCase() : event.code.slice(3).toLowerCase()
      if (ctrl && (lower === 'z' || lower === 'y')) {
        event.preventDefault()
        call(lower === 'z' ? 'undo' : 'redo')
        return
      }
      // The Toolbar owns Ctrl+S, but keyboard-only mode does not mount it.
      if (ctrl && lower === 's' && stateRef.current && stateRef.current.prefs.compact) {
        event.preventDefault()
        const s = stateRef.current
        if (s.path && !event.shiftKey) call('save_keymap', { path: null })
        else pickSavePath().then((path) => path && call('save_keymap', { path }))
        return
      }
      // Ctrl+Shift+1: let every "play once" key play again (Soundplant's shortcut).
      if (ctrl && event.shiftKey && event.code === 'Digit1') {
        event.preventDefault()
        call('reset_limit_one_play')
        return
      }
      if (ctrl && (event.code === 'PageUp' || event.code === 'PageDown')) {
        event.preventDefault()
        const s = stateRef.current
        if (!s) return
        const n = s.keymap.banks.length
        const cur = s.keymap.activeBank || 0
        call('set_active_bank', { idx: (cur + (event.code === 'PageUp' ? n - 1 : 1)) % n })
        return
      }
      if (event.code === 'F5' || event.code === 'F7' || event.code === 'F12' ||
          (ctrl && ['p', 'f', 'r', 'w', 'u'].includes(lower))) {
        event.preventDefault()
      }
      const key = scanCode(event.code)
      if (key === undefined || ctrl || event.altKey) return
      event.preventDefault()
      if (event.repeat || held.has(key)) return
      held.add(key)
      call('press_key', { key, shift: event.shiftKey })
    }
    function onKeyUp(event) {
      const key = scanCode(event.code)
      if (key === undefined || !held.has(key)) return
      held.delete(key)
      call('release_key', { key })
    }
    function onBlur() {
      held.forEach((key) => call('release_key', { key }))
      held.clear()
      setFocused(false)
    }
    function onFocus() {
      setFocused(true)
    }
    window.addEventListener('keydown', onKeyDown)
    window.addEventListener('keyup', onKeyUp)
    window.addEventListener('blur', onBlur)
    window.addEventListener('focus', onFocus)
    return () => {
      window.removeEventListener('keydown', onKeyDown)
      window.removeEventListener('keyup', onKeyUp)
      window.removeEventListener('blur', onBlur)
      window.removeEventListener('focus', onFocus)
    }
  }, [])

  useEffect(() => {
    return onFileDrop((paths, x, y) => {
      const element = document.elementFromPoint(x, y)
      const target = element && element.closest ? element.closest('[data-key]') : null
      if (paths === null) {
        setHovered(target ? parseInt(target.getAttribute('data-key'), 16) : null)
        return
      }
      setHovered(null)
      if (!Array.isArray(paths) || paths.length === 0 || !target) return
      const key = parseInt(target.getAttribute('data-key'), 16)
      call('assign_files', { bank: activeBankRef.current, key, paths })
      // Select the key so its waveform is ready for trimming (no pop-up: drops stay one step).
      setSelected([key])
      setAnchor(key)
    })
  }, [])

  const voiceList = useMemo(() => {
    if (!appState) return []
    const bank = appState.keymap.activeBank
    const keys = (appState.keymap.banks[bank] && appState.keymap.banks[bank].keys) || {}
    return Object.values(voices).map((voice) => {
      const slot = keys[hex(voice.key)]
      return {
        ...voice,
        cap: CAPS[voice.key] || hex(voice.key),
        label: slot ? slot.label || baseName(slot.file) : hex(voice.key),
        color: slot && slot.color,
      }
    })
  }, [voices, appState])

  const progressMap = useMemo(() => {
    const map = {}
    for (const voice of Object.values(voices)) {
      map[voice.key] = voice.len > 0 ? Math.min(1, voice.pos / voice.len) : 0
    }
    return map
  }, [voices])

  useEffect(() => {
    function keyAt(x, y) {
      const element = document.elementFromPoint(x, y)
      const target = element && element.closest ? element.closest('[data-key]') : null
      return target ? parseInt(target.getAttribute('data-key'), 16) : null
    }
    function onMove(event) {
      const drag = dragRef.current
      if (!drag) return
      if (!drag.active) {
        if (Math.hypot(event.clientX - drag.x, event.clientY - drag.y) < 6) return
        drag.active = true
        document.body.style.cursor = 'grabbing'
      }
      setGhost({ x: event.clientX, y: event.clientY, label: drag.label, color: drag.color, copy: event.ctrlKey })
      setHovered(keyAt(event.clientX, event.clientY))
    }
    function onUp(event) {
      const drag = dragRef.current
      dragRef.current = null
      if (!drag || !drag.active) return
      document.body.style.cursor = ''
      setGhost(null)
      setHovered(null)
      const target = keyAt(event.clientX, event.clientY)
      if (target == null || target === drag.key) return
      call('move_key', { fromBank: drag.bank, fromKey: drag.key, toBank: drag.bank, toKey: target, copy: event.ctrlKey })
      setSelected([target])
      setAnchor(target)
    }
    window.addEventListener('mousemove', onMove)
    window.addEventListener('mouseup', onUp)
    return () => {
      window.removeEventListener('mousemove', onMove)
      window.removeEventListener('mouseup', onUp)
    }
  }, [])

  const countMap = useMemo(() => {
    const map = {}
    for (const voice of Object.values(voices)) map[voice.key] = (map[voice.key] || 0) + 1
    return map
  }, [voices])

  const play = useMemo(() => {
    if (selected.length === 0) return null
    const list = Object.values(voices).filter((voice) => voice.key === selected[0])
    if (list.length === 0) return null
    const newest = list.reduce((a, b) => (a.voice > b.voice ? a : b))
    return { pos: newest.pos, len: newest.len }
  }, [voices, selected])

  if (appState) setLanguage(appState.prefs.language)

  if (!appState) {
    return (
      <div className="flex h-screen items-center justify-center bg-zinc-100 text-sm text-zinc-500 dark:bg-zinc-950">
        {t('app.loading')}
      </div>
    )
  }

  const keymap = appState.keymap
  const bank = keymap.activeBank
  const prefs = appState.prefs
  const compact = !!prefs.compact

  function handleSelect(event, id) {
    if (event.ctrlKey || event.metaKey) {
      setSelected((previous) =>
        previous.includes(id) ? previous.filter((key) => key !== id) : [...previous, id],
      )
      setAnchor(id)
      return
    }
    if (event.shiftKey && anchor != null) {
      const order = ALL_KEYS.map((entry) => entry.id)
      const from = order.indexOf(anchor)
      const to = order.indexOf(id)
      if (from >= 0 && to >= 0) {
        const low = Math.min(from, to)
        const high = Math.max(from, to)
        setSelected(order.slice(low, high + 1))
        return
      }
    }
    setSelected([id])
    setAnchor(id)
  }

  async function assignTo(id) {
    const picked = await pickFiles()
    const paths = picked && picked.length > 0 ? picked : isTauri ? null : ['Sounds\\take-' + hex(id) + '.wav']
    if (paths && paths.length > 0) {
      call('assign_files', { bank, key: id, paths })
      setSelected([id])
      setAnchor(id)
    }
  }

  function handleDoubleClick(event, id) {
    const slot = keymap.banks[bank] && keymap.banks[bank].keys[hex(id)]
    if (slot) {
      call('press_key', { key: id, shift: event.shiftKey })
      return
    }
    assignTo(id)
  }

  function handleContextMenu(event, id) {
    event.preventDefault()
    if (!selected.includes(id)) {
      setSelected([id])
      setAnchor(id)
    }
    setMenu({ x: event.clientX, y: event.clientY, key: id })
  }

  // Pointer drag: press on a key with a sound, move > 6 px, release on another key.
  // Release = swap the two keys, Ctrl held = copy. (HTML5 drag does not survive WebView2 +
  // Tauri's file-drop handler, so this is done with plain mouse events.)
  function handleDragStart(event, id) {
    if (event.button !== 0) return
    const slot = keymap.banks[bank] && keymap.banks[bank].keys[hex(id)]
    if (!slot) return
    dragRef.current = {
      bank,
      key: id,
      x: event.clientX,
      y: event.clientY,
      active: false,
      label: (CAPS[id] || hex(id)) + ' · ' + (slot.label || baseName(slot.file)),
      color: slot.color,
    }
  }

  function toggleBlock(name) {
    const collapsed = prefs.collapsed || { nav: false, numpad: false }
    call('set_prefs', {
      patch: { collapsed: { ...collapsed, [name]: !collapsed[name] } },
    })
  }

  const trimKey = selected.length > 0 ? selected[0] : null
  const trimSlot = trimKey != null && keymap.banks[bank] ? keymap.banks[bank].keys[hex(trimKey)] : null

  function toggleTrim() {
    localStorage.setItem('ssc.trim', trimOpen ? '0' : '1')
    setTrimOpen(!trimOpen)
  }

  async function exportSelection() {
    const path = await pickSavePath('wav')
    if (path || !isTauri) call('export_selection_wav', { bank, key: trimKey, path })
  }

  const dockBtn =
    'h-6 rounded border border-zinc-300/80 px-2 text-[length:calc(11px*var(--ts))] text-zinc-600 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-300'

  const gridProps = {
    keymap,
    bank,
    selected,
    pressed,
    progressMap,
    countMap,
    missing: appState.missing || [],
    hovered,
    layout: appState.layout,
    onSelect: handleSelect,
    onDoubleClick: handleDoubleClick,
    onContextMenu: handleContextMenu,
    onDragStart: handleDragStart,
    remoteKeys,
  }
  const helpers = remote && remote.running ? remote.clients : []
  const remoteChip = remote && remote.running && (
    <button
      type="button"
      onClick={() => setRemoteOpen(true)}
      className="flex shrink-0 items-center gap-1 rounded-full border border-emerald-500/60 px-2 py-0.5 text-[11px] font-semibold text-emerald-600 dark:text-emerald-400"
    >
      <span className="h-1.5 w-1.5 rounded-full bg-emerald-500" />
      {t('remote.chip', { n: helpers.filter((h) => h.approved).length })}
    </button>
  )

  return (
    <div className="flex h-screen flex-col overflow-hidden bg-zinc-100 text-zinc-900 dark:bg-zinc-950 dark:text-zinc-100">
      {!compact && (
        <>
          <Toolbar
            state={appState}
            selected={selected}
            onOpenPrefs={() => setPrefsOpen(true)}
            onOpenMidi={() => setMidiOpen(true)}
            onOpenRemote={() => setRemoteOpen(true)}
            remoteChip={remoteChip}
          />
          <BankTabs state={appState} />
        </>
      )}

      <div className="flex min-h-0 flex-1">
        <div className="flex min-w-0 flex-1 flex-col">
        {/* Gutter always reserved: a scrollbar that came and went changed the width the keyboard
            fits to, which resized the keys, which toggled the scrollbar again (keys shook). */}
        <div className={clsx('min-h-0 flex-1 overflow-auto [scrollbar-gutter:stable]', compact ? 'p-2' : 'p-3')}>
          {prefs.view === 'pad' && !compact ? (
            <PadGrid {...gridProps} />
          ) : (
            <KeyboardGrid
              {...gridProps}
              unfocused={!focused && !prefs.backgroundInput}
              collapsed={prefs.collapsed || { nav: false, numpad: false }}
              onToggleBlock={toggleBlock}
              compact={compact}
              onCompactSize={fitWindowToKeyboard}
              compactBar={
                <>
                  <div className="order-first mr-auto flex min-w-0 gap-1 overflow-x-auto">
                    {keymap.banks.map((b, idx) => (
                      <button
                        key={idx}
                        type="button"
                        onClick={() => call('set_active_bank', { idx })}
                        className={clsx(
                          'shrink-0 rounded-md border px-2 py-0.5 text-[11px] font-medium transition-colors duration-150',
                          idx === bank
                            ? 'border-violet-500 bg-violet-500 text-white'
                            : 'border-zinc-300 text-zinc-600 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-300',
                        )}
                      >
                        {bankName(b.name)}
                      </button>
                    ))}
                  </div>
                  {remoteChip}
                  <button
                    type="button"
                    onClick={() => restoreWindow().finally(() => call('set_prefs', { patch: { compact: false } }))}
                    className="rounded-md border border-zinc-300 px-2 py-0.5 text-[11px] font-medium text-zinc-600 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-300"
                  >
                    ⤢ {t('compact.exit')}
                  </button>
                </>
              }
            />
          )}
        </div>

      {!compact && trimSlot && (
        <div className="shrink-0 border-t border-zinc-300/70 bg-white/70 px-3 py-2 dark:border-zinc-800 dark:bg-zinc-900/60">
          {trimOpen ? (
            <Waveform
              bank={bank}
              keyId={trimKey}
              slot={trimSlot}
              playPos={play ? play.pos : null}
              playLen={play ? play.len : null}
              title={
                <span className="max-w-[16rem] truncate font-semibold text-zinc-700 dark:text-zinc-200">
                  ✂ {t('waveform.title')} · {CAPS[trimKey] || hex(trimKey)} · {trimSlot.label || baseName(trimSlot.file)}
                </span>
              }
              actions={
                <>
                  <button type="button" className={dockBtn} onClick={exportSelection}>
                    {t('panel.exportWav')}
                  </button>
                  <button type="button" className={dockBtn} onClick={toggleTrim} title={t('channels.collapse')}>
                    ⌄
                  </button>
                </>
              }
            />
          ) : (
            <button type="button" onClick={toggleTrim} className="flex w-full items-center gap-2 text-[length:calc(11px*var(--ts))] font-semibold text-zinc-500 hover:text-violet-500">
              ✂ {t('waveform.title')} · {CAPS[trimKey] || hex(trimKey)} <span className="ml-auto">›</span>
            </button>
          )}
        </div>
      )}

      {!compact && (
        <ChannelsMeter
          voices={voiceList}
          meter={meter}
          collapsed={!channelsOpen}
          onToggle={() => setChannelsOpen((value) => !value)}
        />
      )}
        </div>
        {!compact && <KeyPanel state={appState} selected={selected} play={play} />}
      </div>

      {!compact && (
      <div className="flex shrink-0 items-center gap-3 border-t border-zinc-300/70 bg-zinc-200/70 px-3 py-1 text-[length:calc(11px*var(--ts))] text-zinc-600 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-400">
        <button type="button" onClick={() => openUrl(LINE_URL)} className="font-semibold text-[#06c755] hover:underline">
          LINE @samsoundcard
        </button>
        <button
          type="button"
          onClick={copyLog}
          title={t('diag.copyTip')}
          className="shrink-0 rounded border border-zinc-400/60 px-1.5 hover:border-violet-400 hover:text-violet-500"
        >
          📋 {t('diag.copy')}
        </button>
        <span className="truncate">
          {t('credit.support')
            .split('{mvp}')
            .flatMap((part, index) => (index ? [<span key={index} className="mvp-blink font-bold text-red-500">MVP</span>, part] : [part]))}
        </span>
        <button type="button" onClick={() => openUrl(TIKTOK_URL)} className="ml-auto shrink-0 font-semibold hover:text-violet-500 hover:underline">
          TikTok @samsoundcard ↗
        </button>
      </div>
      )}

      {prefsOpen && <PrefsDialog state={appState} onClose={() => setPrefsOpen(false)} />}
      {midiOpen && <MidiDialog state={appState} selected={selected} onClose={() => setMidiOpen(false)} />}
      <RemoteDialog open={remoteOpen} info={remote} onClose={() => setRemoteOpen(false)} />
      {/* A helper asking to join: shown in every mode, also keyboard-only, until answered. */}
      {helpers.some((h) => !h.approved) && (
        <div className="fixed left-1/2 top-3 z-50 flex -translate-x-1/2 flex-col gap-2">
          {helpers
            .filter((h) => !h.approved)
            .map((h) => (
              <div key={h.id} className="flex items-center gap-3 rounded-xl border border-sky-400/60 bg-zinc-50 px-4 py-2.5 shadow-2xl dark:bg-zinc-900">
                <span className="text-sm font-semibold">{t('remote.asks', { name: h.name })}</span>
                <button
                  type="button"
                  onClick={() => call('remote_answer', { id: h.id, allow: true })}
                  className="h-8 rounded-md bg-sky-500 px-3 text-xs font-semibold text-white hover:bg-sky-400"
                >
                  {t('remote.allow')}
                </button>
                <button
                  type="button"
                  onClick={() => call('remote_answer', { id: h.id, allow: false })}
                  className="h-8 rounded-md border border-zinc-300 px-3 text-xs dark:border-zinc-700"
                >
                  {t('remote.deny')}
                </button>
              </div>
            ))}
        </div>
      )}
      {ghost && (
        <div
          className="pointer-events-none fixed z-50 rounded-lg border border-white/30 px-3 py-2 text-xs font-semibold text-white shadow-2xl"
          style={{
            left: ghost.x + 14,
            top: ghost.y + 10,
            background: ghost.color || 'rgb(var(--accent-500))',
          }}
        >
          {ghost.copy ? '⧉ ' + t('drag.copy') : '⇄ ' + t('drag.move')} · {ghost.label}
        </div>
      )}

      {menu && (
        <KeyMenu
          x={menu.x}
          y={menu.y}
          state={appState}
          keyId={menu.key}
          selected={selected}
          onAssign={assignTo}
          onClose={() => setMenu(null)}
        />
      )}

      {update && (
        <UpdateBanner
          update={update}
          state={appState}
          playing={Object.keys(voices).length > 0}
          onLater={() => setUpdate(null)}
          onSkip={() => {
            call('set_prefs', { patch: { skippedVersion: update.version } })
            setUpdate(null)
          }}
        />
      )}

      <div className="pointer-events-none fixed bottom-4 right-4 z-50 flex w-72 flex-col gap-1.5">
        {toasts.map((item) => (
          <div
            key={item.id}
            onClick={item.path ? () => call('reveal_in_explorer', { path: item.path }) : undefined}
            className={clsx(
              'toast-in rounded-md border px-3 py-2 text-xs shadow-lg backdrop-blur',
              item.path && 'pointer-events-auto cursor-pointer hover:brightness-110',
              item.level === 'error'
                ? 'border-red-400/70 bg-red-500/90 text-white'
                : item.level === 'warn'
                  ? 'border-amber-400/70 bg-amber-500/90 text-white'
                  : 'border-violet-400/70 bg-violet-500/90 text-white',
            )}
          >
            {item.text}
            {item.action && (
              <button
                type="button"
                onClick={item.action.run}
                className="pointer-events-auto mt-1.5 block rounded bg-white/90 px-2 py-0.5 font-semibold text-zinc-900 hover:bg-white"
              >
                {item.action.label}
              </button>
            )}
            {item.path && (
              <div className="mt-1 break-all font-mono text-[length:calc(10px*var(--ts))] opacity-90">
                {item.path}
                <div className="mt-1 font-sans font-semibold underline">{t('toast.reveal')}</div>
              </div>
            )}
          </div>
        ))}
      </div>
    </div>
  )
}
