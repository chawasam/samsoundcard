import { useEffect, useRef, useState } from 'react'
import clsx from 'clsx'
import { call, pickFiles } from '../lib/api'
import { getLanguage, t } from '../lib/i18n'
import { hex } from '../lib/layout'
import { PLAY_MODES, playMode } from '../lib/playMode'

const SWATCHES = [
  '#ef4444', '#f97316', '#f59e0b', '#eab308', '#84cc16', '#22c55e',
  '#10b981', '#14b8a6', '#06b6d4', '#0ea5e9', '#3b82f6', '#6366f1',
  '#8b5cf6', '#a855f7', '#d946ef', '#ec4899', '#f43f5e', '#78716c',
  '#a8a29e', '#cbd5e1', '#fda4af', '#fcd34d', '#86efac', '#7dd3fc',
]

const KEYMODES = [
  ['sustain', 'Sustain'],
  ['restart', 'Restart'],
  ['kill', 'Kill'],
  ['kill-hold', 'Kill/Hold'],
  ['fade', 'Fade'],
  ['fade-hold', 'Fade/Hold'],
  ['mute', 'Mute'],
  ['mute-hold', 'Mute/Hold'],
  ['pause', 'Pause'],
  ['pause-hold', 'Pause/Hold'],
]

const PRIORITIES = [
  ['normal', 'Normal'],
  ['high', 'High'],
  ['highest', 'Highest'],
  ['autokill', 'Autokill'],
  ['autofade', 'Autofade'],
  ['duck', 'Duck'],
]

function baseName(path) {
  if (!path) return ''
  return path.split(/[\\/]/).pop()
}

function Slider({ label, value, min, max, step, display, onChange }) {
  return (
    <label className="block text-[length:calc(11px*var(--ts))]">
      <div className="flex items-center justify-between text-zinc-500">
        <span className="truncate">{label}</span>
        <span className="shrink-0 pl-1 tabular-nums text-zinc-700 dark:text-zinc-300">{display}</span>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(event) => onChange(Number(event.target.value))}
        className="mt-0.5 h-1 w-full cursor-pointer"
      />
    </label>
  )
}

function hzToPos(hz, min, max) {
  if (!(hz > 0)) return 0
  const lo = Math.log(min)
  const hi = Math.log(max)
  return 1 + Math.round(((Math.log(hz) - lo) / (hi - lo)) * 999)
}

function posToHz(pos, min, max) {
  if (pos <= 0) return 0
  const lo = Math.log(min)
  const hi = Math.log(max)
  return Math.exp(lo + ((pos - 1) / 999) * (hi - lo))
}

function formatHz(hz) {
  if (!(hz > 0)) return t('panel.off')
  return hz >= 1000 ? (hz / 1000).toFixed(1) + ' kHz' : Math.round(hz) + ' Hz'
}

function LogSlider({ label, value, min, max, display, onChange }) {
  return (
    <label className="block text-[length:calc(11px*var(--ts))]" onDoubleClick={() => onChange(0)}>
      <div className="flex items-center justify-between text-zinc-500">
        <span className="truncate">{label}</span>
        <span className="shrink-0 pl-1 tabular-nums text-zinc-700 dark:text-zinc-300">{display}</span>
      </div>
      <input
        type="range"
        min={0}
        max={1000}
        step={1}
        value={hzToPos(value, min, max)}
        onChange={(event) => onChange(posToHz(Number(event.target.value), min, max))}
        className="mt-0.5 h-1 w-full cursor-pointer"
      />
    </label>
  )
}

function setGlobal(patch) {
  call('set_global', { patch })
}

/** Settings of the reverb and echo every key shares; each key only sets how much it sends. */
function SharedFx({ global }) {
  const size = global.reverbSize ?? 0.7
  const damp = global.reverbDamp ?? 0.5
  const echoSecs = global.echoSecs ?? 0.35
  const feedback = global.echoFeedback ?? 0.35
  return (
    <details className="rounded-md border border-zinc-300/70 px-2.5 py-1.5 dark:border-zinc-800">
      <summary className="cursor-pointer text-[length:calc(11px*var(--ts))] text-zinc-500">{t('panel.fxShared')}</summary>
      <div className="mt-2 grid grid-cols-2 gap-x-3 gap-y-2">
        <Slider
          label={t('panel.reverbSize')}
          value={Math.round(size * 100)}
          min={0}
          max={100}
          step={1}
          display={Math.round(size * 100) + '%'}
          onChange={(value) => setGlobal({ reverbSize: value / 100 })}
        />
        <Slider
          label={t('panel.reverbDamp')}
          value={Math.round(damp * 100)}
          min={0}
          max={100}
          step={1}
          display={Math.round(damp * 100) + '%'}
          onChange={(value) => setGlobal({ reverbDamp: value / 100 })}
        />
        <Slider
          label={t('panel.echoTime')}
          value={Math.round(echoSecs * 1000)}
          min={20}
          max={2000}
          step={10}
          display={Math.round(echoSecs * 1000) + ' ms'}
          onChange={(value) => setGlobal({ echoSecs: value / 1000 })}
        />
        <Slider
          label={t('panel.echoFeedback')}
          value={Math.round(feedback * 100)}
          min={0}
          max={90}
          step={1}
          display={Math.round(feedback * 100) + '%'}
          onChange={(value) => setGlobal({ echoFeedback: value / 100 })}
        />
      </div>
    </details>
  )
}

function Check({ label, checked, title, onChange }) {
  return (
    <label className="flex items-center gap-2 text-[length:calc(11px*var(--ts))] text-zinc-700 dark:text-zinc-300" title={title}>
      <input type="checkbox" checked={checked} onChange={(event) => onChange(event.target.checked)} />
      {label}
    </label>
  )
}

function Select({ label, value, options, tipPrefix, onChange }) {
  return (
    <label className="block text-[length:calc(11px*var(--ts))]">
      <div className="mb-0.5 truncate text-zinc-500">{label}</div>
      <select
        value={value}
        onChange={(event) => onChange(event.target.value)}
        className="w-full rounded border border-zinc-300/80 bg-white px-2 py-1 text-xs text-zinc-800 outline-none dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
      >
        {options.map(([optionValue, optionLabel]) => (
          <option
            key={optionValue}
            value={optionValue}
            title={getLanguage() === 'th' ? t(tipPrefix + optionValue) : undefined}
          >
            {optionLabel}
          </option>
        ))}
      </select>
    </label>
  )
}

export default function KeyPanel({ state, selected, play }) {
  const bank = state.keymap.activeBank
  const slot = selected.length > 0 ? state.keymap.banks[bank] && state.keymap.banks[bank].keys[hex(selected[0])] : undefined

  const [label, setLabel] = useState('')
  const [confirmClear, setConfirmClear] = useState(false)
    const lastSent = useRef(0)
  const pending = useRef({})
  const timer = useRef(null)
  const selectedRef = useRef(selected)
  selectedRef.current = selected

  useEffect(() => {
    setLabel((slot && slot.label) || '')
  }, [bank, selected[0], slot && slot.label])

  useEffect(() => {
    setConfirmClear(false)
  }, [bank, selected[0]])

  useEffect(() => {
    return () => {
      if (timer.current) clearTimeout(timer.current)
    }
  }, [])

  function commitPatch(patch) {
    selectedRef.current.forEach((key) => call('update_key', { bank, key, patch }))
  }

  function sendPatch(patch) {
    const now = Date.now()
    if (now - lastSent.current >= 50) {
      lastSent.current = now
      commitPatch(patch)
      return
    }
    pending.current = { ...pending.current, ...patch }
    if (!timer.current) {
      timer.current = setTimeout(() => {
        timer.current = null
        lastSent.current = Date.now()
        const merged = pending.current
        pending.current = {}
        commitPatch(merged)
      }, 50)
    }
  }

  if (selected.length === 0) {
    return (
      <aside className="flex w-[18rem] min-[1500px]:w-[22rem] shrink-0 flex-col overflow-y-auto border-l border-zinc-300/70 bg-white/60 dark:border-zinc-800 dark:bg-zinc-900/40">
        <div className="space-y-4 p-4 text-sm">
          <div className="font-semibold text-zinc-700 dark:text-zinc-200">{t('panel.noKey')}</div>
          <ul className="space-y-2 text-[length:calc(12px*var(--ts))] leading-snug text-zinc-500 dark:text-zinc-400">
            <li>🖱 {t('guide.click')}</li>
            <li>➕ {t('guide.add')}</li>
            <li>📂 {t('guide.drop')}</li>
            <li>☰ {t('guide.menu')}</li>
            <li>⎋ {t('guide.stop')}</li>
          </ul>
          <div>
            <div className="mb-1.5 text-[length:calc(10px*var(--ts))] font-semibold uppercase tracking-wider text-zinc-500">{t('panel.playMode')}</div>
            <ul className="space-y-1 text-[length:calc(12px*var(--ts))] text-zinc-600 dark:text-zinc-300">
              {PLAY_MODES.map((mode) => (
                <li key={mode.id} className="flex gap-2">
                  <span className="w-5 text-center">{mode.icon}</span>
                  <span>{t('help.mode.' + mode.id)}</span>
                </li>
              ))}
            </ul>
          </div>
        </div>
      </aside>
    )
  }

  if (!slot) {
    return (
      <aside className="flex w-[18rem] min-[1500px]:w-[22rem] shrink-0 flex-col overflow-y-auto border-l border-zinc-300/70 bg-white/60 p-3 dark:border-zinc-800 dark:bg-zinc-900/40">
        <div className="rounded-lg border border-dashed border-zinc-400/70 p-4 text-center dark:border-zinc-600">
          <div className="text-sm font-medium">{t('panel.emptyTitle')}</div>
          <div className="mt-1 text-xs text-zinc-500">{t('panel.emptyHint')}</div>
          <button
            type="button"
            onClick={async () => {
              const paths = await pickFiles()
              if (paths && paths.length > 0) call('assign_files', { bank, key: selected[0], paths })
            }}
            className="mt-3 h-9 w-full rounded-md bg-violet-500 text-sm font-medium text-white transition-colors duration-150 hover:bg-violet-400"
          >
            {t('panel.addSound')}
          </button>
        </div>
      </aside>
    )
  }

  const seconds = t('panel.seconds')
  const semitones = t('panel.semitones')
  const lufs = slot.lufs
  const currentMode = playMode(slot)
  const midiText = slot.midi
    ? t('panel.midiAssigned', {
        device: slot.midi.device,
        channel: slot.midi.channel,
        note: slot.midi.note,
      })
    : t('panel.noMidi')

  async function replaceFile() {
    const paths = await pickFiles()
    if (paths && paths.length > 0) {
      call('assign_files', { bank, key: selected[0], paths })
    }
  }

  function setAutoLoudness(checked) {
    selectedRef.current.forEach((key) => {
      const target = state.keymap.banks[bank] && state.keymap.banks[bank].keys[hex(key)]
      if (!target) return
      call('update_key', {
        bank,
        key,
        patch: { loudnessAuto: checked },
      })
    })
  }

  return (
    <aside className="flex w-[18rem] min-[1500px]:w-[22rem] shrink-0 flex-col overflow-y-auto border-l border-zinc-300/70 bg-white/60 dark:border-zinc-800 dark:bg-zinc-900/40">
      <div className="space-y-2 p-3">
        {selected.length > 1 && (
          <div className="rounded-md bg-violet-500/10 px-2 py-1 text-[length:calc(11px*var(--ts))] font-medium text-violet-600 dark:text-violet-300">
            {t('panel.multi', { n: selected.length })}
          </div>
        )}

        <div className="space-y-1.5">
          <div className="flex items-baseline justify-between">
            <span className="text-[length:calc(10px*var(--ts))] uppercase tracking-wider text-zinc-500">{t('panel.file')}</span>
            <span className="text-[length:calc(10px*var(--ts))] tabular-nums text-zinc-500">{hex(selected[0])}</span>
          </div>
          <div className="truncate text-sm font-semibold" title={slot.file}>
            {baseName(slot.file) || '—'}
          </div>
          <div className="flex flex-wrap gap-1">
            <button
              type="button"
              onClick={replaceFile}
              className="h-6 rounded border border-zinc-300/80 px-1.5 text-[length:calc(11px*var(--ts))] text-zinc-600 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-300"
            >
              {t('panel.replace')}
            </button>
            <button
              type="button"
              onClick={() => call('open_in_editor', { bank, key: selected[0] })}
              className="h-6 rounded border border-zinc-300/80 px-1.5 text-[length:calc(11px*var(--ts))] text-zinc-600 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-300"
            >
              {t('panel.openInEditor')}
            </button>
            <button
              type="button"
              onClick={() => call('reload_sound', { bank, key: selected[0] })}
              className="h-6 rounded border border-zinc-300/80 px-1.5 text-[length:calc(11px*var(--ts))] text-zinc-600 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-300"
            >
              {t('panel.reload')}
            </button>
            <button
              type="button"
              onClick={() => call('reveal_in_explorer', { path: slot.file })}
              className="h-6 rounded border border-zinc-300/80 px-1.5 text-[length:calc(11px*var(--ts))] text-zinc-600 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-300"
            >
              {t('panel.reveal')}
            </button>
          </div>
        </div>

        {slot.playlist && (
          <div className="space-y-2 rounded-md border border-zinc-300/70 p-2 dark:border-zinc-700">
            <div className="flex items-center justify-between text-[length:calc(10px*var(--ts))] font-semibold uppercase tracking-wider text-zinc-500">
              <span>≡ {t('playlist.title')}</span>
              <span className="normal-case tracking-normal">{t('playlist.count', { n: slot.playlist.items.length })}</span>
            </div>
            <div className="grid grid-cols-3 gap-1">
              {['sequential', 'simultaneous', 'step'].map((m) => (
                <button
                  key={m}
                  type="button"
                  title={t('playlist.' + m + 'Tip')}
                  onClick={() => commitPatch({ playlist: { ...slot.playlist, mode: m } })}
                  className={clsx(
                    'h-8 rounded border px-1 text-[length:calc(11px*var(--ts))] font-medium transition-colors duration-150',
                    slot.playlist.mode === m
                      ? 'border-violet-400 bg-violet-500 text-white'
                      : 'border-zinc-300 text-zinc-700 hover:border-violet-400 dark:border-zinc-700 dark:text-zinc-200',
                  )}
                >
                  {t('playlist.' + m)}
                </button>
              ))}
            </div>
            <div className="text-[length:calc(11px*var(--ts))] text-zinc-500">{t('playlist.' + (slot.playlist.mode || 'sequential') + 'Tip')}</div>
            <div className="flex gap-4">
              <Check
                label={t('playlist.loop')}
                checked={!!slot.playlist.loop}
                onChange={(value) => commitPatch({ playlist: { ...slot.playlist, loop: value } })}
              />
              <Check
                label={t('playlist.shuffle')}
                checked={!!slot.playlist.shuffle}
                onChange={(value) => commitPatch({ playlist: { ...slot.playlist, shuffle: value } })}
              />
            </div>
          </div>
        )}

        <div>
          <div className="mb-1.5 text-[length:calc(10px*var(--ts))] font-semibold uppercase tracking-wider text-zinc-500">{t('panel.playMode')}</div>
          <div className="grid grid-cols-5 gap-1">
            {PLAY_MODES.map((mode) => {
              const active = currentMode === mode.id
              return (
                <button
                  key={mode.id}
                  type="button"
                  title={t('help.mode.' + mode.id)}
                  onClick={() => commitPatch(mode.patch)}
                  className={clsx(
                    'flex min-h-11 flex-col items-center justify-center gap-0.5 rounded-md border px-0.5 py-1 text-center transition-colors duration-150',
                    active
                      ? 'border-violet-400 bg-violet-500 text-white shadow'
                      : 'border-zinc-300 text-zinc-700 hover:border-violet-400 hover:bg-violet-500/10 dark:border-zinc-700 dark:text-zinc-200',
                  )}
                >
                  <span className="text-sm leading-none">{mode.icon}</span>
                  <span className="text-[length:calc(10px*var(--ts))] font-medium leading-tight">{t('mode.' + mode.id)}</span>
                </button>
              )
            })}
          </div>
          <div className="mt-1 truncate text-[length:calc(11px*var(--ts))] text-zinc-500" title={currentMode === 'other' ? undefined : t('help.mode.' + currentMode)}>
            {currentMode === 'other' ? t('mode.otherHint', { mode: slot.keymode }) : t('help.mode.' + currentMode)}
          </div>
        </div>

        <div className="grid grid-cols-2 gap-x-3 gap-y-2">
          <Slider
            label={t('panel.volume')}
            value={Math.round(slot.volume * 100)}
            min={0}
            max={300}
            step={1}
            display={Math.round(slot.volume * 100) + '%'}
            onChange={(value) => sendPatch({ volume: value / 100 })}
          />
          <Slider
            label={t('panel.speed')}
            value={slot.speed}
            min={-24}
            max={24}
            step={0.1}
            display={'×' + Math.pow(2, slot.speed / 12).toFixed(2) + ' · ' + (slot.speed > 0 ? '+' : '') + slot.speed.toFixed(1)}
            onChange={(value) => sendPatch({ speed: value })}
          />
        </div>

        <label className="flex items-center gap-2 text-[length:calc(11px*var(--ts))]">
          <div className="shrink-0 text-zinc-500">{t('panel.label')}</div>
          <input
            value={label}
            onChange={(event) => {
              setLabel(event.target.value)
              commitPatch({ label: event.target.value })
            }}
            className="min-w-0 flex-1 rounded border border-zinc-300/80 bg-white px-2 py-1 text-xs text-zinc-800 outline-none focus:border-violet-400 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
          />
        </label>

        <div>
          <div className="mb-1 text-[length:calc(11px*var(--ts))] text-zinc-500">{t('panel.color')}</div>
          <div className="flex flex-wrap gap-1">
            <button
              type="button"
              onClick={() => commitPatch({ color: null })}
              title={t('panel.chokeNone')}
              className={clsx(
                'h-4 w-4 rounded border border-zinc-400/50 bg-gradient-to-br from-zinc-200 to-zinc-400 transition-transform duration-150 hover:scale-110',
                !slot.color && 'ring-2 ring-violet-400',
              )}
            />
            {SWATCHES.map((color) => (
              <button
                key={color}
                type="button"
                onClick={() => commitPatch({ color })}
                title={color}
                style={{ backgroundColor: color }}
                className={clsx(
                  'h-4 w-4 rounded border border-black/20 transition-transform duration-150 hover:scale-110',
                  slot.color === color && 'ring-2 ring-violet-400',
                )}
              />
            ))}
            <label
              title={t('panel.customColor')}
              className="flex h-4 w-4 cursor-pointer items-center justify-center rounded border border-zinc-400/50 bg-white text-[length:calc(9px*var(--ts))] text-zinc-500 dark:bg-zinc-800"
            >
              +
              <input
                type="color"
                value={slot.color || '#8b5cf6'}
                onChange={(event) => commitPatch({ color: event.target.value })}
                className="h-0 w-0 opacity-0"
              />
            </label>
          </div>
        </div>


        <div className="space-y-2 border-t border-zinc-300/70 pt-2 dark:border-zinc-800">
          <div className="text-[length:calc(10px*var(--ts))] font-semibold uppercase tracking-wider text-zinc-500">{t('panel.advanced')}</div>
              <div className="grid grid-cols-2 gap-x-3 gap-y-2">
          <Slider
            label={t('panel.pan')}
            value={Math.round(slot.pan * 100)}
            min={-100}
            max={100}
            step={1}
            display={Math.round(slot.pan * 100) + ''}
            onChange={(value) => sendPatch({ pan: value / 100 })}
          />
          <Slider
            label={t('panel.randPitch')}
            value={slot.randPitch}
            min={0}
            max={12}
            step={0.5}
            display={'±' + slot.randPitch.toFixed(1) + ' ' + semitones}
            onChange={(value) => sendPatch({ randPitch: value })}
          />
          <Slider
            label={t('panel.randGain')}
            value={slot.randGainDb}
            min={0}
            max={12}
            step={0.5}
            display={'±' + slot.randGainDb.toFixed(1) + ' dB'}
            onChange={(value) => sendPatch({ randGainDb: value })}
          />
          <LogSlider
            label={t('panel.lowpass')}
            value={slot.lowpassHz}
            min={200}
            max={18000}
            display={formatHz(slot.lowpassHz)}
            onChange={(value) => sendPatch({ lowpassHz: value })}
          />
          <LogSlider
            label={t('panel.highpass')}
            value={slot.highpassHz}
            min={20}
            max={4000}
            display={formatHz(slot.highpassHz)}
            onChange={(value) => sendPatch({ highpassHz: value })}
          />
          <Slider
            label={t('panel.reverb')}
            value={Math.round((slot.reverb || 0) * 100)}
            min={0}
            max={100}
            step={1}
            display={slot.reverb > 0 ? Math.round(slot.reverb * 100) + '%' : t('panel.off')}
            onChange={(value) => sendPatch({ reverb: value / 100 })}
          />
          <Slider
            label={t('panel.echo')}
            value={Math.round((slot.echo || 0) * 100)}
            min={0}
            max={100}
            step={1}
            display={slot.echo > 0 ? Math.round(slot.echo * 100) + '%' : t('panel.off')}
            onChange={(value) => sendPatch({ echo: value / 100 })}
          />
          <Slider
            label={t('panel.fadeIn')}
            value={slot.fadeIn}
            min={0}
            max={10}
            step={0.01}
            display={slot.fadeIn.toFixed(2) + ' ' + seconds}
            onChange={(value) => sendPatch({ fadeIn: value })}
          />
          <Slider
            label={t('panel.fadeOut')}
            value={slot.fadeOut}
            min={0}
            max={10}
            step={0.01}
            display={slot.fadeOut.toFixed(2) + ' ' + seconds}
            onChange={(value) => sendPatch({ fadeOut: value })}
          />
              </div>
        <SharedFx global={state.keymap.global} />
        <div className="grid grid-cols-2 gap-x-3 gap-y-1">
          <Check label={t('panel.loop')} checked={slot.loop} onChange={(value) => commitPatch({ loop: value })} />
          <Check
            label={t('panel.fadeOutToEnd')}
            checked={slot.fadeOutToEnd}
            onChange={(value) => commitPatch({ fadeOutToEnd: value })}
          />
          <Check
            label={t('panel.limitOne')}
            checked={slot.limitOnePlay}
            onChange={(value) => commitPatch({ limitOnePlay: value })}
          />
          <Check
            label={t('panel.autoLoudness')}
            checked={slot.loudnessAuto !== false}
            title={lufs != null ? t('panel.lufs', { value: lufs.toFixed(1) }) : undefined}
            onChange={setAutoLoudness}
          />
        </div>

        <div className="grid grid-cols-2 gap-x-3 gap-y-2">
          <Select
            label={t('panel.keymodeAdvanced')}
            value={slot.keymode}
            options={KEYMODES}
            tipPrefix="keymode.tip."
            onChange={(value) => commitPatch({ keymode: value })}
          />
          <Select
            label={t('panel.shiftKeymode')}
            value={slot.shiftKeymode}
            options={KEYMODES}
            tipPrefix="keymode.tip."
            onChange={(value) => commitPatch({ shiftKeymode: value })}
          />
          <Select
            label={t('panel.priority')}
            value={slot.priority}
            options={PRIORITIES}
            tipPrefix="priority.tip."
            onChange={(value) => commitPatch({ priority: value })}
          />
          {slot.priority === 'duck' && (
            <label className="block text-[length:calc(11px*var(--ts))]">
              <div className="mb-0.5 truncate text-zinc-500">{t('panel.duck')}</div>
              <input
                type="number"
                min="0"
                max="100"
                value={slot.duckPercent}
                onChange={(event) => sendPatch({ duckPercent: Number(event.target.value) })}
                className="w-full rounded border border-zinc-300/80 bg-white px-2 py-1 text-xs text-zinc-800 outline-none dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
              />
            </label>
          )}
          <label className="block text-[length:calc(11px*var(--ts))]">
            <div className="mb-0.5 truncate text-zinc-500">{t('panel.choke')}</div>
            <input
              type="number"
              min="0"
              value={slot.chokeGroup == null ? '' : slot.chokeGroup}
              placeholder={t('panel.chokeNone')}
              onChange={(event) =>
                commitPatch({ chokeGroup: event.target.value === '' ? null : Number(event.target.value) })
              }
              className="w-full rounded border border-zinc-300/80 bg-white px-2 py-1 text-xs text-zinc-800 outline-none dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
            />
          </label>
        </div>

        <div className="flex items-center gap-2">
          <div className="text-[length:calc(10px*var(--ts))] uppercase tracking-wider text-zinc-500">{t('panel.midi')}</div>
          <div className="min-w-0 flex-1 truncate text-[length:calc(11px*var(--ts))] text-zinc-600 dark:text-zinc-300" title={midiText}>{midiText}</div>
          <button
            type="button"
            onClick={() => call('midi_learn_note', { bank, key: selected[0] })}
            className="h-6 rounded border border-zinc-300/80 px-1.5 text-[length:calc(11px*var(--ts))] text-zinc-600 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-300"
          >
            {t('panel.learnNote')}
          </button>
        </div>

        </div>

        <div className="flex flex-col gap-1.5">
          <button
            type="button"
            onClick={() => {
              if (confirmClear) {
                setConfirmClear(false)
                selectedRef.current.forEach((key) => call('clear_key', { bank, key }))
              } else {
                setConfirmClear(true)
              }
            }}
            className={clsx(
              'h-8 rounded-md text-[length:calc(11px*var(--ts))] font-medium transition-colors duration-150',
              confirmClear
                ? 'bg-red-500 text-white'
                : 'border border-red-400/70 text-red-500 hover:bg-red-500/10',
            )}
          >
            {confirmClear ? t('panel.clearConfirm') : t('panel.clear')}
          </button>
        </div>
      </div>
    </aside>
  )
}
