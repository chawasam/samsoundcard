import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { message, open, save } from '@tauri-apps/plugin-dialog'
import * as mock from './mock'
import { t } from './i18n'
import { toast } from './toast'
import { logLine } from './diag'

export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

// Audio files, plus the sound track of video files (TikTok / phone clips).
const AUDIO_EXTENSIONS = ['wav', 'mp3', 'flac', 'ogg', 'oga', 'm4a', 'aac', 'aif', 'aiff', 'aifc', 'caf', 'mp4', 'm4v', 'mov', 'mkv', 'webm']

let lastError = { text: '', at: 0 }

// Every backend error reaches the user as a toast (the same text at most once per 5 s, so a
// failing poll cannot flood the screen). The promise still rejects for callers that care.
export function call(cmd, args) {
  const result = isTauri ? invoke(cmd, args) : mock.call(cmd, args)
  return result.catch((error) => {
    logLine('fail', cmd + ': ' + String(error))
    const text = t('toast.error') + ': ' + String(error)
    const now = Date.now()
    if (text !== lastError.text || now - lastError.at > 5000) {
      lastError = { text, at: now }
      toast(text, { level: 'error' })
    }
    throw error
  })
}

/** Like `call`, but no automatic error toast: for callers that must stay silent on failure
 *  (the start-up update check while offline) or show their own message. */
export function callQuiet(cmd, args) {
  return isTauri ? invoke(cmd, args) : mock.call(cmd, args)
}

/** Restart SamSoundCard as Administrator (UAC) after dealing with unsaved changes.
 *  Needed when the live app (TikTok LIVE Studio) runs elevated: Windows keeps its keys from us. */
export async function relaunchAsAdmin() {
  const state = await call('get_state')
  if (state.dirty) {
    const choice = await askUnsaved()
    if (choice === 'cancel') return
    if (choice === 'save' && !(await call('save_keymap', { path: null }).then(() => true, () => false))) return
  }
  const started = await call('relaunch_as_admin').catch(() => null)
  if (started === false) toast(t('elevated.cancelled'), { level: 'warn' })
}

/** Ask what to do with unsaved changes: 'save' | 'discard' | 'cancel'. */
export async function askUnsaved() {
  if (!isTauri) return 'discard'
  const labels = { yes: t('unsaved.save'), no: t('unsaved.discard'), cancel: t('unsaved.cancel') }
  const answer = await message(t('unsaved.message'), { title: 'SamSoundCard', kind: 'warning', buttons: labels })
  if (answer === 'Yes' || answer === labels.yes) return 'save'
  if (answer === 'No' || answer === labels.no) return 'discard'
  return 'cancel'
}

// Normal (default, Windows' 14px body text = 100%) / Large / Extra large. Nothing smaller.
export const TEXT_SCALES = [1.2, 1.38, 1.56]

// Snap a saved value to the closest step at or below it (older builds saved 1, 1.4, 1.6).
export function textScale(scale) {
  return TEXT_SCALES.filter((value) => value <= (scale || 0) + 0.001).pop() || TEXT_SCALES[0]
}

export function textScalePercent(scale) {
  return Math.round((scale / TEXT_SCALES[0]) * 100) + '%'
}

export function applyTextScale(scale) {
  document.documentElement.style.setProperty('--ts', String(textScale(scale)))
}

export function on(event, handler) {
  if (isTauri) return listen(event, (e) => handler(e.payload))
  return Promise.resolve(mock.on(event, handler))
}

export function onFileDrop(handler) {
  if (!isTauri) return () => {}
  let unlisten = null
  let disposed = false
  getCurrentWebview()
    .onDragDropEvent((event) => {
      const p = event.payload
      const ratio = window.devicePixelRatio || 1
      const x = p.position ? p.position.x / ratio : 0
      const y = p.position ? p.position.y / ratio : 0
      if (p.type === 'drop') handler(p.paths, x, y)
      else if (p.type === 'over' || p.type === 'enter') handler(null, x, y)
      else if (p.type === 'leave') handler([], x, y)
    })
    .then((fn) => {
      if (disposed) fn()
      else unlisten = fn
    })
  return () => {
    disposed = true
    if (unlisten) unlisten()
  }
}

export async function pickFiles() {
  if (!isTauri) return null
  const result = await open({
    multiple: true,
    filters: [{ name: 'Audio / Video', extensions: AUDIO_EXTENSIONS }],
  })
  if (!result) return null
  return Array.isArray(result) ? result : [result]
}

export async function pickKeymap() {
  if (!isTauri) return null
  const result = await open({
    multiple: false,
    filters: [{ name: 'SamSoundCard keymap', extensions: ['sscmap'] }],
  })
  return result || null
}

export async function pickSoundplant() {
  if (!isTauri) return null
  const result = await open({
    multiple: false,
    filters: [{ name: 'Soundplant keymap', extensions: ['keymap'] }],
  })
  return result || null
}

export async function pickSavePath(kind = 'keymap') {
  if (!isTauri) return null
  const wav = kind === 'wav'
  const result = await save({
    defaultPath: wav ? 'selection.wav' : 'keymap.sscmap',
    filters: [
      wav
        ? { name: 'WAV', extensions: ['wav'] }
        : { name: 'SamSoundCard keymap', extensions: ['sscmap'] },
    ],
  })
  return result || null
}

export async function pickFolder() {
  if (!isTauri) return null
  const result = await open({ directory: true, multiple: false })
  return result || null
}

export const TIKTOK_URL = 'https://www.tiktok.com/@samsoundcard'
export const LINE_URL = 'https://line.me/R/ti/p/@samsoundcard'

export function openUrl(url) {
  if (isTauri) return invoke('plugin:opener|open_url', { url })
  window.open(url, '_blank', 'noopener')
  return Promise.resolve()
}
