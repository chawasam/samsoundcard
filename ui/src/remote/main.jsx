// The helper's page: opened in any browser on another computer or phone. It draws the VJ's
// keys and sends presses over a WebSocket to SamSoundCard (src-tauri/src/remote.rs).
import React, { useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import clsx from 'clsx'
import KeyboardGrid from '../components/KeyboardGrid'
import Key from '../components/Key'
import { ALL_KEYS, hex } from '../lib/layout'
import { isTextEntry, scanCode } from '../lib/keys'
import { bankName, setLanguage, t } from '../lib/i18n'
import { ACCENTS, THEMES, applyAccent, applyTheme } from '../lib/theme'
import '../index.css'

const NAME = 'ssc.remoteName'
const TOKEN = 'ssc.remoteToken'
// The helper's own look, kept in this browser (the VJ's theme is not sent).
const THEME = 'ssc.remoteTheme'
const ACCENT = 'ssc.remoteAccent'

setLanguage()
applyTheme(localStorage.getItem(THEME) || 'dark')
applyAccent(localStorage.getItem(ACCENT) || 'violet')
const NONE = []
const NO_MAP = {}
const noop = () => {}

function Remote() {
  const [name, setName] = useState(() => localStorage.getItem(NAME) || '')
  // name | connecting | wait | ok | lost | denied | kicked | closed | replaced | busy
  const [phase, setPhase] = useState(() => (localStorage.getItem(NAME) ? 'connecting' : 'name'))
  const [view, setView] = useState(null)
  const [rtt, setRtt] = useState(null)
  const [pressed, setPressed] = useState(() => new Set())
  const [focused, setFocused] = useState(() => document.hasFocus())
  const [wide, setWide] = useState(() => window.innerWidth >= 720)
  const ws = useRef(null)
  const phaseRef = useRef(phase)
  phaseRef.current = phase
  // The socket's close can arrive before React renders the VJ's answer: keep the ref current.
  function setPhaseNow(next) {
    phaseRef.current = next
    setPhase(next)
  }

  function send(msg) {
    if (ws.current && ws.current.readyState === WebSocket.OPEN) ws.current.send(JSON.stringify(msg))
  }

  function connect() {
    setPhase((p) => (p === 'lost' ? 'lost' : 'connecting'))
    const socket = new WebSocket(`ws://${location.host}/ws`)
    ws.current = socket
    let ping = null
    socket.onopen = () => {
      socket.send(JSON.stringify({ t: 'hello', name: localStorage.getItem(NAME) || '', token: sessionStorage.getItem(TOKEN) || '' }))
      // Keeps the connection known alive: SamSoundCard drops one that goes silent while a key is held.
      ping = setInterval(() => socket.send(JSON.stringify({ t: 'ping', at: performance.now() })), 2000)
    }
    socket.onmessage = (event) => {
      const msg = JSON.parse(event.data)
      if (msg.t === 'pong') setRtt(Math.round(performance.now() - msg.at))
      else if (msg.t === 'view') setView(msg)
      else if (msg.t === 'ok') {
        if (msg.token) sessionStorage.setItem(TOKEN, msg.token)
        setPhaseNow('ok')
      } else if (['wait', 'denied', 'kicked', 'closed', 'replaced', 'busy'].includes(msg.t)) {
        // A replaced tab keeps its token: its retry button takes the connection back without asking again.
        if (!['wait', 'replaced', 'busy'].includes(msg.t)) sessionStorage.removeItem(TOKEN)
        setPhaseNow(msg.t)
      }
    }
    socket.onclose = () => {
      clearInterval(ping)
      if (ws.current !== socket) return
      held.current.clear()
      setPressed(new Set())
      // A dropped network reconnects by itself; a decision by the VJ does not.
      if (['connecting', 'wait', 'ok', 'lost'].includes(phaseRef.current)) {
        setPhaseNow('lost')
        setTimeout(() => ws.current === socket && connect(), 2000)
      }
    }
  }

  useEffect(() => {
    if (phase === 'connecting' && !ws.current) connect()
  }, [phase]) // eslint-disable-line react-hooks/exhaustive-deps

  // Keys from this page's keyboard, and the mouse/touch on the drawn keys.
  const held = useRef(new Set())
  function key(id, down, shift = false) {
    if (phaseRef.current !== 'ok') return
    if (down === held.current.has(id)) return
    if (down) held.current.add(id)
    else held.current.delete(id)
    setPressed(new Set(held.current))
    send({ t: 'key', key: id, down, shift })
  }
  function releaseAll() {
    held.current.forEach((id) => send({ t: 'key', key: id, down: false }))
    held.current.clear()
    setPressed(new Set())
  }

  useEffect(() => {
    function onKeyDown(event) {
      if (isTextEntry(event.target)) return
      const id = scanCode(event.code)
      if (id === undefined || event.ctrlKey || event.metaKey || event.altKey) return
      event.preventDefault()
      if (!event.repeat) key(id, true, event.shiftKey)
    }
    function onKeyUp(event) {
      const id = scanCode(event.code)
      if (id !== undefined) key(id, false)
    }
    function onBlur() {
      setFocused(false)
      releaseAll()
    }
    const onFocus = () => setFocused(true)
    const onResize = () => setWide(window.innerWidth >= 720)
    window.addEventListener('keydown', onKeyDown)
    window.addEventListener('keyup', onKeyUp)
    window.addEventListener('blur', onBlur)
    window.addEventListener('focus', onFocus)
    window.addEventListener('resize', onResize)
    return () => {
      window.removeEventListener('keydown', onKeyDown)
      window.removeEventListener('keyup', onKeyUp)
      window.removeEventListener('blur', onBlur)
      window.removeEventListener('focus', onFocus)
      window.removeEventListener('resize', onResize)
    }
  }, []) // eslint-disable-line react-hooks/exhaustive-deps

  // Pointer events, so a finger can hold a key on a phone (a touch only fakes mousedown on lift).
  function onPointerDown(event) {
    const el = event.target.closest('[data-key]')
    if (!el || event.button !== 0) return
    event.preventDefault()
    const id = parseInt(el.dataset.key, 16)
    key(id, true, event.shiftKey)
    const up = (e) => {
      if (e.pointerId !== event.pointerId) return
      window.removeEventListener('pointerup', up)
      window.removeEventListener('pointercancel', up)
      key(id, false)
    }
    window.addEventListener('pointerup', up)
    window.addEventListener('pointercancel', up)
  }

  function start(event) {
    event.preventDefault()
    const clean = name.trim()
    if (!clean) return
    localStorage.setItem(NAME, clean)
    ws.current = null
    setPhase('connecting')
  }

  if (phase === 'name') {
    return (
      <Center>
        <form onSubmit={start} className="flex w-72 flex-col gap-3">
          <label className="text-sm text-zinc-500 dark:text-zinc-400">{t('remote.yourName')}</label>
          <input
            autoFocus
            value={name}
            maxLength={24}
            onChange={(event) => setName(event.target.value)}
            className="h-11 rounded-lg border border-zinc-300 bg-white px-3 text-base outline-none focus:border-violet-500 dark:border-zinc-700 dark:bg-zinc-900"
          />
          <button type="submit" disabled={!name.trim()} className="h-11 rounded-lg bg-violet-600 font-semibold text-white disabled:opacity-40">
            {t('remote.connect')}
          </button>
        </form>
      </Center>
    )
  }

  if (phase !== 'ok' || !view) {
    const final = ['denied', 'kicked', 'closed', 'replaced', 'busy'].includes(phase)
    return (
      <Center>
        <p className={clsx('text-lg', final ? 'text-red-500 dark:text-red-400' : 'text-zinc-700 dark:text-zinc-300')}>{t('remote.' + (phase === 'ok' ? 'connecting' : phase))}</p>
        {final && (
          <button
            type="button"
            onClick={() => {
              ws.current = null
              setPhase('connecting')
            }}
            className="mt-4 h-10 rounded-lg border border-zinc-300 px-4 text-sm hover:border-violet-500 dark:border-zinc-700"
          >
            {t('remote.retry')}
          </button>
        )}
      </Center>
    )
  }

  const bank = Math.min(view.activeBank || 0, view.banks.length - 1)
  const keys = view.banks[bank] ? view.banks[bank].keys : {}
  const assigned = ALL_KEYS.filter((entry) => keys[hex(entry.id)])

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center gap-2 border-b border-zinc-300 px-3 py-2 dark:border-zinc-800">
        <span className="flex items-center gap-1.5 text-sm text-emerald-600 dark:text-emerald-400">
          <span className="h-2 w-2 rounded-full bg-emerald-500 dark:bg-emerald-400" />
          {t('remote.connected')}
          {rtt != null && <span className="text-zinc-500">· {rtt} ms</span>}
        </span>
        <div className="mx-auto flex min-w-0 gap-1 overflow-x-auto">
          {view.banks.map((b, idx) => (
            <button
              key={idx}
              type="button"
              disabled={!view.allowBanks && idx !== bank}
              onClick={() => send({ t: 'bank', idx })}
              className={clsx(
                'h-8 whitespace-nowrap rounded-md border px-2.5 text-xs',
                idx === bank ? 'border-violet-500 bg-violet-600 text-white' : 'border-zinc-300 text-zinc-700 disabled:opacity-30 dark:border-zinc-700 dark:text-zinc-300',
              )}
            >
              {bankName(b.name)}
            </button>
          ))}
        </div>
        <ThemePicker />
        <button type="button" onClick={() => send({ t: 'stop' })} className="h-8 rounded-md bg-red-600 px-3 text-xs font-semibold text-white">
          ■ {t('remote.stopAll')}
        </button>
      </header>

      {!focused && <div className="bg-amber-500/90 px-3 py-1.5 text-center text-sm font-medium text-black">{t('remote.focus')}</div>}

      {/* A finger on a key must not start a scroll: that cancels the hold. */}
      <style>{'main [data-key]{touch-action:none}'}</style>
      <main className="min-h-0 flex-1 overflow-auto p-3" onPointerDown={onPointerDown} onContextMenu={(e) => e.preventDefault()}>
        {assigned.length === 0 ? (
          <p className="mt-10 text-center text-zinc-500">{t('remote.empty')}</p>
        ) : wide ? (
          <KeyboardGrid
            keymap={{ banks: view.banks }}
            bank={bank}
            selected={NONE}
            pressed={pressed}
            progressMap={NO_MAP}
            countMap={NO_MAP}
            missing={NONE}
            hovered={null}
            keySize={1}
            collapsed={{ nav: false, numpad: false }}
            layout="en"
            onToggleBlock={noop}
            onSelect={noop}
          />
        ) : (
          <div className="grid justify-center gap-2" style={{ gridTemplateColumns: 'repeat(auto-fill, 84px)' }}>
            {assigned.map((entry) => (
              <Key
                key={entry.id}
                id={entry.id}
                label={entry.label}
                slot={keys[hex(entry.id)]}
                unit={84}
                pressed={pressed.has(entry.id)}
              />
            ))}
          </div>
        )}
      </main>
    </div>
  )
}

function ThemePicker() {
  const [open, setOpen] = useState(false)
  const [theme, setTheme] = useState(() => localStorage.getItem(THEME) || 'dark')
  const [accent, setAccent] = useState(() => localStorage.getItem(ACCENT) || 'violet')
  function pickTheme(name) {
    localStorage.setItem(THEME, name)
    applyTheme(name)
    setTheme(name)
  }
  function pickAccent(name) {
    localStorage.setItem(ACCENT, name)
    applyAccent(name)
    setAccent(name)
  }
  return (
    <div className="relative">
      <button
        type="button"
        title={t('toolbar.theme')}
        onClick={() => setOpen((v) => !v)}
        className="h-8 rounded-md border border-zinc-300 px-2 text-sm dark:border-zinc-700"
      >
        🎨
      </button>
      {open && (
        <div className="absolute right-0 top-9 z-20 w-56 rounded-lg border border-zinc-300 bg-zinc-50 p-2 text-left shadow-xl dark:border-zinc-700 dark:bg-zinc-900">
          {Object.keys(THEMES).map((name) => (
            <button
              key={name}
              type="button"
              onClick={() => pickTheme(name)}
              className={clsx('flex w-full items-center justify-between rounded px-2 py-1.5 text-sm hover:bg-zinc-200 dark:hover:bg-zinc-800', theme === name && 'font-semibold')}
            >
              {t('theme.' + name)}
              {theme === name && <span className="text-violet-500">✓</span>}
            </button>
          ))}
          <div className="mt-2 flex justify-between px-1 pb-1">
            {Object.keys(ACCENTS).map((name) => (
              <button
                key={name}
                type="button"
                title={name}
                onClick={() => pickAccent(name)}
                className={clsx('h-6 w-6 rounded-full', accent === name && 'ring-2 ring-zinc-400 ring-offset-2 ring-offset-zinc-50 dark:ring-offset-zinc-900')}
                style={{ backgroundColor: `rgb(${ACCENTS[name][500]})` }}
              />
            ))}
          </div>
        </div>
      )}
    </div>
  )
}

function Center({ children }) {
  return (
    <div className="relative flex h-full flex-col items-center justify-center p-6 text-center">
      <div className="absolute right-3 top-3">
        <ThemePicker />
      </div>
      <h1 className="mb-6 text-xl font-bold">{t('remote.title')}</h1>
      {children}
    </div>
  )
}

document.body.className = 'bg-zinc-100 text-zinc-900 dark:bg-zinc-950 dark:text-zinc-100'
createRoot(document.getElementById('root')).render(<Remote />)
