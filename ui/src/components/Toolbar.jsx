import { useEffect, useRef, useState } from 'react'
import clsx from 'clsx'
import {
  applyTextScale,
  askUnsaved,
  call,
  isTauri,
  TEXT_SCALES,
  textScale,
  textScalePercent,
  pickFolder,
  pickKeymap,
  pickSavePath,
  pickSoundplant,
  openUrl,
  TIKTOK_URL,
} from '../lib/api'
import { getLanguage, t } from '../lib/i18n'
import { toast } from '../lib/toast'
import { ACCENTS, THEMES, applyAccent } from '../lib/theme'
import { ALL_KEYS, hex } from '../lib/layout'
import HelpDialog from './HelpDialog'
import AboutDialog from './AboutDialog'

function baseName(path) {
  if (!path) return ''
  return path.split(/[\\/]/).pop()
}

function accentHex(prefs) {
  const value = prefs.accent
  if (typeof value === 'string' && value.startsWith('#')) return value
  const triplet = (ACCENTS[value] || ACCENTS.violet)[500]
  return (
    '#' +
    triplet
      .split(' ')
      .map((part) => Number(part).toString(16).padStart(2, '0'))
      .join('')
  )
}

function TB({ children, title, onClick, disabled, active }) {
  return (
    <button
      type="button"
      title={title}
      disabled={disabled}
      onClick={onClick}
      className={clsx(
        'flex h-8 items-center rounded-md border px-2 text-xs font-medium transition-colors duration-150',
        active
          ? 'border-violet-400 bg-violet-500 text-white'
          : 'border-zinc-300/70 bg-white/70 text-zinc-700 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:bg-zinc-800/70 dark:text-zinc-200 dark:hover:text-violet-300',
        disabled && 'cursor-not-allowed opacity-40 hover:border-zinc-300/70 hover:text-zinc-700 dark:hover:text-zinc-200',
      )}
    >
      {children}
    </button>
  )
}

const KEY_NAMES = {}
ALL_KEYS.forEach((entry) => {
  KEY_NAMES[entry.id] = entry.b === 'numpad' && entry.label !== 'Num' ? 'Num ' + entry.label : entry.label
})

function fmt(seconds) {
  return String(Math.floor(seconds / 60)).padStart(2, '0') + ':' + String(seconds % 60).padStart(2, '0')
}

function Divider() {
  return <div className="h-6 w-px bg-zinc-300/80 dark:bg-zinc-700" />
}

function FileRow({ label, shortcut, onClick }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="flex w-full items-center justify-between rounded px-2 py-1.5 text-left text-xs text-zinc-700 transition-colors duration-150 hover:bg-violet-500/10 hover:text-violet-600 dark:text-zinc-200 dark:hover:text-violet-300"
    >
      <span className="truncate">{label}</span>
      {shortcut && <span className="ml-3 shrink-0 text-[length:calc(10px*var(--ts))] text-zinc-400">{shortcut}</span>}
    </button>
  )
}

export default function Toolbar({ state, selected, onOpenPrefs, onOpenMidi, onOpenRemote, remoteChip }) {
  const { keymap, prefs, recording } = state
  const [fileOpen, setFileOpen] = useState(false)
  const [accentOpen, setAccentOpen] = useState(false)
  const fileActions = useRef({ openKeymap() {}, saveAs() {}, save() {}, newKeymap() {} })
  const [helpOpen, setHelpOpen] = useState(false)
  const [aboutOpen, setAboutOpen] = useState(false)
  const [recordOpen, setRecordOpen] = useState(false)
  const [inputs, setInputs] = useState([])
  const [device, setDevice] = useState('')
  const [stereo, setStereo] = useState(true)
  const [elapsed, setElapsed] = useState(0)

  useEffect(() => {
    if (!recording.output) {
      setElapsed(0)
      return undefined
    }
    const started = Date.now()
    const timer = setInterval(() => setElapsed(Math.floor((Date.now() - started) / 1000)), 250)
    return () => clearInterval(timer)
  }, [recording.output])

  const [inElapsed, setInElapsed] = useState(0)
  useEffect(() => {
    if (!recording.input) {
      setInElapsed(0)
      return undefined
    }
    const started = Date.now()
    const timer = setInterval(() => setInElapsed(Math.floor((Date.now() - started) / 1000)), 250)
    return () => clearInterval(timer)
  }, [recording.input])

  useEffect(() => {
    applyTextScale(prefs.textScale)
  }, [prefs.textScale])

  useEffect(() => {
    if (!recordOpen) return undefined
    let cancelled = false
    call('list_input_devices')
      .then((list) => {
        if (cancelled) return
        const devices = Array.isArray(list) ? list : []
        setInputs(devices)
        setDevice((current) => current || devices[0] || '')
      })
      .catch(() => {})
    return () => {
      cancelled = true
    }
  }, [recordOpen])

  useEffect(() => {
    applyAccent(prefs.accent)
  }, [prefs.accent])

  useEffect(() => {
    function onKeyDown(event) {
      if (event.key === 'Escape') {
        setFileOpen(false)
        setAccentOpen(false)
        return
      }
      // The File menu shows these shortcuts, so they must work.
      if (event.ctrlKey && !event.altKey) {
        // A Latin letter as typed (AZERTY/QWERTZ keep their own Z/Y); a Thai letter by its physical key.
        const key = /^[a-z]$/i.test(event.key) || !event.code.startsWith('Key') ? event.key.toLowerCase() : event.code.slice(3).toLowerCase()
        if (key === 'n') {
          event.preventDefault()
          fileActions.current.newKeymap()
        } else if (key === 'o') {
          event.preventDefault()
          fileActions.current.openKeymap()
        } else if (key === 's') {
          event.preventDefault()
          if (event.shiftKey) fileActions.current.saveAs()
          else fileActions.current.save()
        } else if (key === '=' || key === '+' || key === '-' || key === '0') {
          event.preventDefault()
          fileActions.current.zoom(key === '0' ? 0 : key === '-' ? -1 : 1)
        }
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [])

  const master = Math.round((keymap.global.masterVolume || 0) * 100)
  const recordKey = selected.length > 0 ? selected[0] : null
  const recordSlot = recordKey !== null && keymap.banks[keymap.activeBank] && keymap.banks[keymap.activeBank].keys[hex(recordKey)]
  const recordKeyName = recordKey !== null ? (KEY_NAMES[recordKey] || hex(recordKey)) + (recordSlot && recordSlot.label ? ' · ' + recordSlot.label : '') : ''
  const fileName = baseName(state.path) || t('app.untitled')
  const recent = prefs.recentFiles || []
  const elapsedLabel =
    String(Math.floor(elapsed / 60)).padStart(2, '0') + ':' + String(elapsed % 60).padStart(2, '0')

  // Returns true when it is fine to replace the current keymap (saved, discarded, or clean).
  async function confirmLeave() {
    if (!state.dirty) return true
    const choice = await askUnsaved()
    if (choice === 'cancel') return false
    if (choice === 'save') return save()
    return true
  }

  async function newKeymap() {
    if (await confirmLeave()) call('new_keymap')
  }

  async function openRecent(path) {
    if (await confirmLeave()) call('open_keymap', { path })
  }

  async function openKeymap() {
    if (!(await confirmLeave())) return
    const path = await pickKeymap()
    if (path) {
      call('open_keymap', { path })
    } else if (!isTauri) {
      const fallback = recent[0]
      if (fallback) call('open_keymap', { path: fallback })
    }
  }

  // Resolves true once the keymap is on disk. A never-saved set goes through Save as.
  async function saveAs() {
    const path = await pickSavePath()
    if (path) return call('save_keymap', { path }).then(() => true, () => false)
    if (!isTauri) return call('save_keymap', { path: null }).then(() => true, () => false)
    return false
  }

  async function save() {
    if (!state.path) return saveAs()
    return call('save_keymap', { path: null }).then(() => true, () => false)
  }

  function zoom(step) {
    const current = TEXT_SCALES.indexOf(textScale(prefs.textScale))
    const index = step === 0 ? 0 : Math.max(0, Math.min(TEXT_SCALES.length - 1, current + step))
    call('set_prefs', { patch: { textScale: TEXT_SCALES[index] } })
  }


  async function saveWithSounds() {
    const dir = await pickFolder()
    if (dir || !isTauri) call('save_with_sounds', { dir })
  }

  fileActions.current = { openKeymap, saveAs, save, newKeymap, zoom }

  async function importSoundplant() {
    const path = await pickSoundplant()
    if (path || !isTauri) call('import_soundplant', { path })
  }

  return (
    <div className="flex flex-wrap items-center gap-x-2 gap-y-2 border-b border-zinc-300/70 bg-white/70 px-3 py-2 dark:border-zinc-800 dark:bg-zinc-900/70">
      <div className="mr-1 flex min-w-[14rem] max-w-[20rem] shrink-0 flex-col leading-tight">
        <button
          type="button"
          onClick={() => openUrl(TIKTOK_URL)}
          title={t('credit.tiktokTip')}
          className="group flex items-center gap-1 whitespace-nowrap text-left text-[length:calc(10px*var(--ts))] font-semibold uppercase tracking-wider text-violet-500 transition-colors duration-150 hover:text-violet-400"
        >
          SamSoundCard
          <span className="normal-case tracking-normal text-zinc-500 group-hover:text-violet-400">· TikTok @samsoundcard ↗</span>
        </button>
        <span className="flex min-w-0 items-center gap-2">
        <span className="truncate text-sm font-semibold">
          {fileName}
          {state.dirty && (
            <span title={t('toolbar.dirty')} className="ml-1 text-violet-500">
              •
            </span>
          )}
        </span>
        {remoteChip}
        </span>
      </div>

      <div className="relative">
        <TB active={fileOpen} onClick={() => setFileOpen((value) => !value)} title={t('toolbar.file')}>
          {t('toolbar.file')} ▾
        </TB>
        {fileOpen && (
          <>
            <div className="fixed inset-0 z-20" onClick={() => setFileOpen(false)} />
            <div className="absolute left-0 top-9 z-30 w-72 rounded-md border border-zinc-300/80 bg-white p-1 shadow-xl dark:border-zinc-700 dark:bg-zinc-900">
              <FileRow
                label={t('toolbar.new')}
                shortcut="Ctrl+N"
                onClick={() => {
                  setFileOpen(false)
                  newKeymap()
                }}
              />
              <FileRow
                label={t('toolbar.newWindow')}
                onClick={() => {
                  setFileOpen(false)
                  call('open_new_window')
                }}
              />
              <FileRow
                label={t('toolbar.open')}
                shortcut="Ctrl+O"
                onClick={() => {
                  setFileOpen(false)
                  openKeymap()
                }}
              />
              <FileRow
                label={t('toolbar.save')}
                shortcut="Ctrl+S"
                onClick={() => {
                  setFileOpen(false)
                  save()
                }}
              />
              <FileRow
                label={t('toolbar.saveAs')}
                shortcut="Ctrl+Shift+S"
                onClick={() => {
                  setFileOpen(false)
                  saveAs()
                }}
              />
              <FileRow
                label={t('toolbar.saveWithSounds')}
                onClick={() => {
                  setFileOpen(false)
                  saveWithSounds()
                }}
              />
              <div className="my-1 border-t border-zinc-200 dark:border-zinc-800" />
              <div className="px-2 py-1 text-[length:calc(10px*var(--ts))] uppercase tracking-wider text-zinc-500">
                {t('toolbar.recent')}
              </div>
              {recent.length === 0 && (
                <div className="px-2 py-1.5 text-xs text-zinc-500">{t('toolbar.noRecent')}</div>
              )}
              {recent.slice(0, 8).map((path) => (
                <button
                  key={path}
                  type="button"
                  onClick={() => {
                    setFileOpen(false)
                    openRecent(path)
                  }}
                  title={path}
                  className="block w-full truncate rounded px-2 py-1.5 text-left text-xs text-zinc-700 transition-colors duration-150 hover:bg-violet-500/10 hover:text-violet-600 dark:text-zinc-200 dark:hover:text-violet-300"
                >
                  {baseName(path)}
                </button>
              ))}
              <div className="my-1 border-t border-zinc-200 dark:border-zinc-800" />
              <FileRow
                label={t('toolbar.importSoundplant')}
                onClick={() => {
                  setFileOpen(false)
                  importSoundplant()
                }}
              />
              <FileRow
                label={t('remote.menu')}
                onClick={() => {
                  setFileOpen(false)
                  onOpenRemote()
                }}
              />
              <div className="my-1 border-t border-zinc-200 dark:border-zinc-800" />
              <FileRow
                label={t('about.title')}
                shortcut={'v' + __APP_VERSION__}
                onClick={() => {
                  setFileOpen(false)
                  setAboutOpen(true)
                }}
              />
            </div>
          </>
        )}
      </div>

      <Divider />

      <div className="flex items-center gap-1.5">
        <span className="text-[length:calc(10px*var(--ts))] uppercase tracking-wider text-zinc-500">{t('toolbar.master')}</span>
        <input
          type="range"
          min="0"
          max="300"
          step="1"
          value={master}
          title={t('toolbar.volumeTip')}
          onChange={(event) => call('set_global', { patch: { masterVolume: Number(event.target.value) / 100 } })}
          onDoubleClick={() => call('set_global', { patch: { masterVolume: 1 } })}
          className="h-1 w-24 cursor-pointer"
        />
        <span
          title={master > 100 ? t('toolbar.masterBoost') : undefined}
          className={clsx('w-9 text-right text-[length:calc(10px*var(--ts))] tabular-nums', master > 100 ? 'font-semibold text-amber-500' : 'text-zinc-500')}
        >
          {master}%
        </span>
      </div>

      <TB onClick={() => call('stop_all', { fade: false })} title={t('toolbar.stopAll')}>
        {t('toolbar.stopAll')}
        <span className="ml-1 rounded border border-current px-1 text-[length:calc(9px*var(--ts))] opacity-70">Esc</span>
      </TB>
      <TB onClick={() => call('stop_all', { fade: true })} title={t('toolbar.fadeAll')}>
        {t('toolbar.fadeAll')}
      </TB>

      <TB active={recording.output} onClick={() => call('toggle_output_recording').then((path) => path && toast(t('toast.recordingSavedAt'), { path }))} title={t('toolbar.recordOut')}>
        <span
          className={clsx(
            'mr-1 inline-block h-2 w-2 rounded-full bg-red-500',
            recording.output ? 'record-pulse' : 'opacity-60',
          )}
        />
        {t('toolbar.recordOut')}
        {recording.output && <span className="ml-1 tabular-nums text-red-500">{elapsedLabel}</span>}
      </TB>

      <div className="relative">
        <TB active={recordOpen || recording.input} onClick={() => setRecordOpen((value) => !value)} title={t('toolbar.recordIn')}>
          {t('toolbar.recordIn')}
          {recording.input && <span className="ml-1 tabular-nums text-red-300">{fmt(inElapsed)}</span>}
        </TB>
        {recordOpen && (
          <>
            <div className="fixed inset-0 z-20" onClick={() => setRecordOpen(false)} />
            <div className="absolute left-0 top-9 z-30 w-72 space-y-2 rounded-md border border-zinc-300/80 bg-white p-3 shadow-xl dark:border-zinc-700 dark:bg-zinc-900">
              <div className="text-xs font-semibold">{t('record.title')}</div>
              <label className="block text-[length:calc(10px*var(--ts))] uppercase tracking-wider text-zinc-500">
                {t('record.device')}
                <select
                  value={device}
                  onChange={(event) => setDevice(event.target.value)}
                  className="mt-1 w-full rounded border border-zinc-300/80 bg-white px-2 py-1 text-xs text-zinc-800 outline-none dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                >
                  {inputs.map((input) => (
                    <option key={input} value={input}>
                      {input}
                    </option>
                  ))}
                </select>
              </label>
              <div className="flex overflow-hidden rounded-md border border-zinc-300/80 dark:border-zinc-700">
                <button
                  type="button"
                  onClick={() => setStereo(false)}
                  className={clsx(
                    'h-7 flex-1 text-xs transition-colors duration-150',
                    !stereo ? 'bg-violet-500 text-white' : 'text-zinc-600 dark:text-zinc-300',
                  )}
                >
                  {t('record.mono')}
                </button>
                <button
                  type="button"
                  onClick={() => setStereo(true)}
                  className={clsx(
                    'h-7 flex-1 text-xs transition-colors duration-150',
                    stereo ? 'bg-violet-500 text-white' : 'text-zinc-600 dark:text-zinc-300',
                  )}
                >
                  {t('record.stereo')}
                </button>
              </div>
              <div className="rounded bg-zinc-500/10 px-2 py-1.5 text-[length:calc(11px*var(--ts))] leading-snug">
                {recordKey !== null ? (
                  <>
                    {t('record.target', { key: recordKeyName })}
                    {recordSlot && <div className="mt-0.5 text-amber-600 dark:text-amber-400">{t('record.overwrite')}</div>}
                  </>
                ) : (
                  t('record.toFile')
                )}
              </div>
              <div className="text-[length:calc(10px*var(--ts))] leading-snug text-zinc-500">{t('record.where')}</div>
              {recording.input ? (
                <div className="flex gap-2">
                  <button
                    type="button"
                    onClick={() => {
                      call('stop_input_recording', {
                        save: true,
                        bank: keymap.activeBank,
                        key: selected.length > 0 ? selected[0] : null,
                      }).then((path) => path && toast(t('toast.recordingSavedAt'), { path }))
                      setRecordOpen(false)
                    }}
                    className="h-8 flex-1 rounded-md bg-violet-500 text-xs font-medium text-white transition-colors duration-150 hover:bg-violet-400 disabled:cursor-not-allowed disabled:opacity-40"
                  >
                    {selected.length > 0 ? t('record.saveToKey') : t('record.saveFile')}
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      call('stop_input_recording', { save: false })
                      setRecordOpen(false)
                    }}
                    className="h-8 rounded-md border border-zinc-300/80 px-2 text-xs text-zinc-600 transition-colors duration-150 hover:border-red-400 hover:text-red-500 dark:border-zinc-700 dark:text-zinc-300"
                  >
                    {t('record.discard')}
                  </button>
                </div>
              ) : (
                <button
                  type="button"
                  onClick={() => call('start_input_recording', { device, stereo, monitor: false })}
                  className="h-8 w-full rounded-md bg-violet-500 text-xs font-medium text-white transition-colors duration-150 hover:bg-violet-400"
                >
                  {t('record.start')}
                </button>
              )}
              {selected.length === 0 && recording.input && (
                <div className="text-[length:calc(10px*var(--ts))] text-zinc-500">{t('record.noKey')}</div>
              )}
            </div>
          </>
        )}
      </div>

      <button
        type="button"
        onClick={() =>
          call('set_prefs', { patch: { backgroundInput: !prefs.backgroundInput } }).then(() => {
            if (!prefs.backgroundInput) toast(t('toast.backgroundOn'), { level: 'info' })
          })
        }
        title={t('toolbar.background')}
        className={clsx(
          'flex h-8 items-center gap-2 rounded-md border px-2 text-xs font-medium transition-colors duration-150',
          prefs.backgroundInput
            ? 'border-violet-400 bg-violet-500/10 text-violet-600 dark:text-violet-300'
            : 'border-zinc-300/70 text-zinc-600 dark:border-zinc-700 dark:text-zinc-300',
        )}
      >
        <span
          className={clsx(
            'relative inline-block h-3.5 w-7 rounded-full transition-colors duration-150',
            prefs.backgroundInput ? 'bg-violet-500' : 'bg-zinc-400/70 dark:bg-zinc-600',
          )}
        >
          <span
            className={clsx(
              'absolute top-0.5 h-2.5 w-2.5 rounded-full bg-white transition-all duration-150',
              prefs.backgroundInput ? 'left-3.5' : 'left-0.5',
            )}
          />
        </span>
        {t('toolbar.background')}
      </button>

      <span className="text-[length:calc(10px*var(--ts))] text-zinc-500">{t('toolbar.comboLabel')}</span>
      <select
        value={prefs.backgroundCombo || ''}
        disabled={!prefs.backgroundInput}
        onChange={(event) => call('set_prefs', { patch: { backgroundCombo: event.target.value || null } })}
        title={t('toolbar.combo')}
        className="h-8 rounded-md border border-zinc-300/70 bg-white/70 px-1 text-xs text-zinc-700 outline-none disabled:opacity-40 dark:border-zinc-700 dark:bg-zinc-800/70 dark:text-zinc-200"
      >
        <option value="">{t('toolbar.comboOff')}</option>
        <option value="ctrl">{t('toolbar.comboCtrl')}</option>
        <option value="alt">{t('toolbar.comboAlt')}</option>
        <option value="ctrl+alt">{t('toolbar.comboCtrlAlt')}</option>
      </select>

      <Divider />

      <div className="flex overflow-hidden rounded-md border border-zinc-300/80 dark:border-zinc-700">
        <button
          type="button"
          onClick={() => call('set_prefs', { patch: { view: 'keyboard' } })}
          className={clsx(
            'h-7 px-2 text-xs transition-colors duration-150',
            prefs.view === 'keyboard'
              ? 'bg-violet-500 text-white'
              : 'text-zinc-600 dark:text-zinc-300',
          )}
        >
          {t('toolbar.viewKeys')}
        </button>
        <button
          type="button"
          onClick={() => call('set_prefs', { patch: { view: 'pad' } })}
          className={clsx(
            'h-7 px-2 text-xs transition-colors duration-150',
            prefs.view === 'pad' ? 'bg-violet-500 text-white' : 'text-zinc-600 dark:text-zinc-300',
          )}
        >
          {t('toolbar.viewPads')}
        </button>
      </div>
      <button
        type="button"
        onClick={() => call('set_prefs', { patch: { compact: true } })}
        title={t('compact.enterTip')}
        className="h-7 rounded-md border border-zinc-300/80 px-2 text-xs text-zinc-600 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-300"
      >
        ⤡ {t('compact.enter')}
      </button>

      <Divider />

      <TB onClick={() => call('undo')} disabled={!state.canUndo} title={t('toolbar.undo')}>
        ↶ {t('toolbar.undo')}
      </TB>
      <TB onClick={() => call('redo')} disabled={!state.canRedo} title={t('toolbar.redo')}>
        ↷ {t('toolbar.redo')}
      </TB>

      <TB onClick={onOpenMidi} title={t('toolbar.midi')}>
        {t('toolbar.midi')}
      </TB>

      <TB onClick={onOpenPrefs} title={t('toolbar.settings')}>
        {t('toolbar.settings')}
      </TB>

      <div className="flex overflow-hidden rounded-md border border-zinc-300/80 dark:border-zinc-700">
        <button
          type="button"
          onClick={() => call('set_prefs', { patch: { language: 'th' } })}
          title="ไทย"
          aria-label="ไทย"
          className={clsx(
            'flex h-7 items-center px-1.5 transition-[background-color,opacity] duration-150',
            getLanguage() === 'th' ? 'bg-violet-500' : 'opacity-50 hover:opacity-100',
          )}
        >
          <ThaiFlag />
        </button>
        <button
          type="button"
          onClick={() => call('set_prefs', { patch: { language: 'en' } })}
          title="English"
          aria-label="English"
          className={clsx(
            'flex h-7 items-center px-1.5 transition-[background-color,opacity] duration-150',
            getLanguage() === 'en' ? 'bg-violet-500' : 'opacity-50 hover:opacity-100',
          )}
        >
          <UkFlag />
        </button>
      </div>

      <div className="relative">
        <button
          type="button"
          onClick={() => setAccentOpen((value) => !value)}
          title={t('toolbar.theme')}
          className="flex h-7 items-center gap-1.5 rounded-md border border-zinc-300/80 px-2 text-[length:calc(11px*var(--ts))] font-semibold text-zinc-700 transition-colors duration-150 hover:border-violet-400 dark:border-zinc-700 dark:text-zinc-200"
        >
          <span className="h-3.5 w-3.5 rounded-full" style={{ backgroundColor: 'rgb(var(--accent-500))' }} />
          {t('toolbar.theme')}
        </button>
        {accentOpen && (
          <>
            <div className="fixed inset-0 z-20" onClick={() => setAccentOpen(false)} />
            <div className="absolute right-0 top-9 z-30 w-72 space-y-3 rounded-lg border border-zinc-300/80 bg-white p-3 shadow-xl dark:border-zinc-700 dark:bg-zinc-900">
              <div className="text-[length:calc(10px*var(--ts))] font-semibold uppercase tracking-wider text-zinc-500">{t('toolbar.theme')}</div>
              <div className="grid grid-cols-1 gap-1.5">
                {Object.keys(THEMES).map((name) => (
                  <button
                    key={name}
                    type="button"
                    onClick={() => call('set_prefs', { patch: { theme: name } })}
                    className={clsx(
                      'flex items-center gap-2 rounded-md border p-1.5 text-left text-xs transition-colors duration-150',
                      (prefs.theme || 'dark') === name
                        ? 'border-violet-500 ring-1 ring-violet-500'
                        : 'border-zinc-300/80 hover:border-violet-400 dark:border-zinc-700',
                    )}
                  >
                    <span
                      className="flex h-8 w-12 items-center justify-center rounded border border-black/20 text-[length:calc(13px*var(--ts))] font-bold"
                      style={{ backgroundColor: `rgb(${THEMES[name].bg})`, color: `rgb(${THEMES[name].fg})` }}
                    >
                      Aa
                    </span>
                    <span className="flex-1">
                      <span className="block font-semibold">{t('theme.' + name)}</span>
                      <span className="block text-[length:calc(10px*var(--ts))] text-zinc-500">{t('theme.' + name + 'Tip')}</span>
                    </span>
                    {(prefs.theme || 'dark') === name && <span className="text-violet-500">✓</span>}
                  </button>
                ))}
              </div>
              <div className="text-[length:calc(10px*var(--ts))] font-semibold uppercase tracking-wider text-zinc-500">{t('toolbar.accent')}</div>
              <div className="grid grid-cols-6 gap-1.5">
                {Object.keys(ACCENTS).map((name) => (
                  <button
                    key={name}
                    type="button"
                    title={name}
                    onClick={() => call('set_prefs', { patch: { accent: name } })}
                    className={clsx(
                      'h-6 w-6 rounded-full transition-shadow duration-150',
                      prefs.accent === name && 'ring-2 ring-violet-500 ring-offset-2 dark:ring-offset-zinc-900',
                    )}
                    style={{ backgroundColor: `rgb(${ACCENTS[name][500]})` }}
                  />
                ))}
              </div>
              <div className="text-[length:calc(10px*var(--ts))] font-semibold uppercase tracking-wider text-zinc-500">{t('toolbar.textSize')} (Ctrl + / Ctrl - / Ctrl 0)</div>
              <div className="flex overflow-hidden rounded-md border border-zinc-300/80 dark:border-zinc-700">
                {TEXT_SCALES.map((value, index) => (
                  <button
                    key={value}
                    type="button"
                    onClick={() => call('set_prefs', { patch: { textScale: value } })}
                    className={clsx(
                      'h-7 flex-1 text-xs transition-colors duration-150',
                      textScale(prefs.textScale) === value ? 'bg-violet-500 text-white' : 'text-zinc-600 dark:text-zinc-300',
                    )}
                  >
                    {t('textSize.' + index)} {textScalePercent(value)}
                  </button>
                ))}
              </div>
              <label className="flex items-center justify-between text-[length:calc(10px*var(--ts))] text-zinc-500">
                {t('toolbar.customColor')}
                <input
                  type="color"
                  value={accentHex(prefs)}
                  onChange={(event) => call('set_prefs', { patch: { accent: event.target.value } })}
                  className="h-6 w-8 cursor-pointer rounded border border-zinc-300/80 bg-transparent dark:border-zinc-700"
                />
              </label>
            </div>
          </>
        )}
      </div>

      <TB onClick={() => setHelpOpen(true)} title={t('toolbar.help')}>
        ?
      </TB>

      <HelpDialog open={helpOpen} onClose={() => setHelpOpen(false)} />
      <AboutDialog open={aboutOpen} onClose={() => setAboutOpen(false)} state={state} />
    </div>
  )
}

// Inline SVG: Windows has no flag emoji (it shows the letters instead).
const FLAG = 'h-[calc(14px*var(--ts))] w-[calc(21px*var(--ts))] rounded-[2px] shadow-[0_0_0_1px_rgba(0,0,0,0.15)]'

function ThaiFlag() {
  return (
    <svg viewBox="0 0 9 6" className={FLAG} preserveAspectRatio="none" aria-hidden="true">
      <rect width="9" height="6" fill="#A51931" />
      <rect y="1" width="9" height="4" fill="#F4F5F8" />
      <rect y="2" width="9" height="2" fill="#2D2A4A" />
    </svg>
  )
}

function UkFlag() {
  return (
    <svg viewBox="0 0 60 30" className={FLAG} preserveAspectRatio="xMidYMid slice" aria-hidden="true">
      <clipPath id="ssc-uk-t">
        <path d="M30,15 h30 v15 z v15 h-30 z h-30 v-15 z v-15 h30 z" />
      </clipPath>
      <rect width="60" height="30" fill="#012169" />
      <path d="M0,0 L60,30 M60,0 L0,30" stroke="#fff" strokeWidth="6" />
      <path d="M0,0 L60,30 M60,0 L0,30" clipPath="url(#ssc-uk-t)" stroke="#C8102E" strokeWidth="4" />
      <path d="M30,0 v30 M0,15 h60" stroke="#fff" strokeWidth="10" />
      <path d="M30,0 v30 M0,15 h60" stroke="#C8102E" strokeWidth="6" />
    </svg>
  )
}
