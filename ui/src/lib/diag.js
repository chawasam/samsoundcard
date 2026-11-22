// In-memory diagnostics log (last 200 lines) and the "Copy log" report a user pastes to support.
// Nothing is written to disk or sent anywhere: the user copies it and chooses where to paste it.
import { getVersion } from '@tauri-apps/api/app'

const MAX = 200
const lines = []

export function logLine(level, text) {
  const time = new Date().toTimeString().slice(0, 8)
  lines.push(time + ' ' + level + ' ' + String(text).slice(0, 500))
  if (lines.length > MAX) lines.shift()
}

window.addEventListener('error', (event) => {
  logLine('js', event.message + ' @' + String(event.filename || '').split('/').pop() + ':' + event.lineno)
})
window.addEventListener('unhandledrejection', (event) => logLine('js', 'unhandled: ' + String(event.reason)))

// C:\Users\<name>\... -> %USERPROFILE%\... so the report does not carry the Windows user name.
function scrub(text) {
  return text.replace(/[A-Za-z]:\\Users\\[^\\"\n]+/g, '%USERPROFILE%')
}

export async function buildReport(state, devices, elevated) {
  let version = '?'
  try {
    version = await getVersion()
  } catch {
    // browser preview
  }
  const prefs = state.prefs || {}
  const banks = (state.keymap && state.keymap.banks) || []
  const out = [
    'SamSoundCard ' + version + ' — log',
    'Time: ' + new Date().toString(),
    'System: ' + navigator.userAgent,
    'Screen: ' + window.innerWidth + 'x' + window.innerHeight + ' @' + window.devicePixelRatio,
    'Output device: ' + (prefs.outputDevice || 'default') + ' · buffer ' + prefs.bufferFrames,
    'Devices: ' + (devices && devices.length ? devices.join(' | ') : '?'),
    'Keymap: ' + (state.path || '(unsaved)') + (state.dirty ? ' *' : ''),
    'Banks: ' + banks.map((b) => Object.keys(b.keys || {}).length).join(', ') + ' keys · missing files: ' + ((state.missing || []).length),
    'Administrator: ' + (elevated ? 'yes' : 'no'),
    'Background keys: ' + (prefs.backgroundInput ? 'on' : 'off') + ' · language ' + prefs.language + ' · text ' + prefs.textScale,
    '',
    '--- last ' + lines.length + ' events ---',
    ...(lines.length ? lines : ['(none)']),
  ]
  return scrub(out.join('\n'))
}
