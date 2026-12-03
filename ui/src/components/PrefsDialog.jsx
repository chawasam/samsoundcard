import { useEffect, useState } from 'react'
import clsx from 'clsx'
import { call, relaunchAsAdmin, TEXT_SCALES, textScale, textScalePercent } from '../lib/api'
import { t } from '../lib/i18n'
import { THEMES } from '../lib/theme'

const CHANNELS = Array.from({ length: 16 }, (_, index) => index)

function Row({ label, children }) {
  return (
    <div className="flex items-center justify-between gap-3">
      <span className="text-[length:calc(11px*var(--ts))] text-zinc-600 dark:text-zinc-300">{label}</span>
      {children}
    </div>
  )
}

function Field({ label, children }) {
  return (
    <label className="block text-[length:calc(11px*var(--ts))]">
      <div className="mb-1 text-zinc-600 dark:text-zinc-300">{label}</div>
      {children}
    </label>
  )
}

export default function PrefsDialog({ state, onClose }) {
  const prefs = state.prefs
  const [outputs, setOutputs] = useState([])
  const [elevated, setElevated] = useState(false)

  useEffect(() => {
    call('is_elevated').then(setElevated, () => {})
  }, [])

  useEffect(() => {
    let cancelled = false
    call('list_output_devices')
      .then((list) => {
        if (!cancelled) setOutputs(Array.isArray(list) ? list : [])
      })
      .catch(() => {})
    return () => {
      cancelled = true
    }
  }, [])

  function set(patch) {
    call('set_prefs', { patch })
  }

  const selectClass =
    'w-full rounded border border-zinc-300/80 bg-white px-2 py-1 text-xs text-zinc-800 outline-none focus:border-violet-400 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100'

  return (
    <div
      className="fade-in fixed inset-0 z-40 flex items-center justify-center bg-black/45 p-6"
      onClick={onClose}
    >
      <div
        className="dialog-in flex max-h-[82vh] w-[440px] flex-col overflow-hidden rounded-xl border border-zinc-300/70 bg-zinc-50 shadow-2xl dark:border-zinc-700 dark:bg-zinc-900"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-zinc-300/70 px-4 py-3 dark:border-zinc-800">
          <span className="text-sm font-semibold">{t('prefs.title')}</span>
          <button
            type="button"
            onClick={onClose}
            className="h-7 rounded-md border border-zinc-300/80 px-2 text-xs text-zinc-600 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-300"
          >
            {t('common.close')}
          </button>
        </div>

        <div className="space-y-3 overflow-y-auto px-4 py-3">
          <Field label={t('prefs.output')}>
            <select
              value={prefs.outputDevice || ''}
              onChange={(event) => set({ outputDevice: event.target.value || null })}
              className={selectClass}
            >
              <option value="">{t('prefs.systemDefault')}</option>
              {outputs.map((device) => (
                <option key={device} value={device}>
                  {device}
                </option>
              ))}
            </select>
          </Field>

          <div className="grid grid-cols-2 gap-3">
            <Field label={t('prefs.buffer')}>
              <select
                value={prefs.bufferFrames}
                onChange={(event) => set({ bufferFrames: Number(event.target.value) })}
                className={selectClass}
              >
                {[128, 256, 512, 1024].map((frames) => (
                  <option key={frames} value={frames}>
                    {frames}
                  </option>
                ))}
              </select>
            </Field>
            <Field label={t('prefs.fadeCurve')}>
              <select
                value={prefs.fadeCurve}
                onChange={(event) => set({ fadeCurve: event.target.value })}
                className={selectClass}
              >
                <option value="linear">{t('prefs.linear')}</option>
                <option value="exponential">{t('prefs.exponential')}</option>
              </select>
            </Field>
            <Field label={t('prefs.duckRamp')}>
              <input
                type="number"
                min="0"
                max="2"
                step="0.01"
                value={prefs.duckRamp}
                onChange={(event) => set({ duckRamp: Number(event.target.value) })}
                className={selectClass}
              />
            </Field>
            <Field label={t('prefs.loudnessTarget')}>
              <input
                type="number"
                min="-40"
                max="0"
                step="0.5"
                value={prefs.loudnessTarget}
                onChange={(event) => set({ loudnessTarget: Number(event.target.value) })}
                className={selectClass}
              />
            </Field>
            <Field label={t('prefs.midiNoteChannel')}>
              <select
                value={prefs.midiNoteChannel}
                onChange={(event) => set({ midiNoteChannel: Number(event.target.value) })}
                className={selectClass}
              >
                {CHANNELS.map((channel) => (
                  <option key={channel} value={channel}>
                    {channel + 1}
                  </option>
                ))}
              </select>
            </Field>
            <Field label={t('prefs.midiCcChannel')}>
              <select
                value={prefs.midiCcChannel}
                onChange={(event) => set({ midiCcChannel: Number(event.target.value) })}
                className={selectClass}
              >
                {CHANNELS.map((channel) => (
                  <option key={channel} value={channel}>
                    {channel + 1}
                  </option>
                ))}
              </select>
            </Field>
          </div>

          <div className="space-y-1.5 rounded-md border border-zinc-300/70 p-2.5 dark:border-zinc-800">
            <Row label={t('prefs.minimizeToTray')}>
              <input
                type="checkbox"
                checked={prefs.minimizeToTray}
                onChange={(event) => set({ minimizeToTray: event.target.checked })}
              />
            </Row>
            <Row label={t('prefs.keepAwake')}>
              <input
                type="checkbox"
                checked={prefs.keepAwake}
                onChange={(event) => set({ keepAwake: event.target.checked })}
              />
            </Row>
            <Row label={t('prefs.checkUpdates')}>
              <input
                type="checkbox"
                checked={prefs.checkUpdates !== false}
                onChange={(event) => set({ checkUpdates: event.target.checked })}
              />
            </Row>
          </div>

          <div className="space-y-1.5 rounded-md border border-zinc-300/70 p-2.5 dark:border-zinc-800">
            <Row label={t('elevated.title')}>
              {elevated ? (
                <span className="text-[length:calc(11px*var(--ts))] font-semibold text-emerald-600 dark:text-emerald-400">✓ {t('elevated.running')}</span>
              ) : (
                <button
                  type="button"
                  onClick={relaunchAsAdmin}
                  className="h-7 shrink-0 rounded-md border border-zinc-300/80 px-2 text-xs text-zinc-700 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-200"
                >
                  🛡 {t('elevated.relaunch')}
                </button>
              )}
            </Row>
            <div className="text-[length:calc(10px*var(--ts))] leading-snug text-zinc-500">{t('elevated.help')}</div>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <Field label={t('prefs.theme')}>
              <select value={prefs.theme || 'dark'} onChange={(event) => set({ theme: event.target.value })} className={selectClass}>
                {Object.keys(THEMES).map((name) => (
                  <option key={name} value={name}>
                    {t('theme.' + name)}
                  </option>
                ))}
              </select>
            </Field>
            <Field label={t('toolbar.textSize')}>
              <select value={textScale(prefs.textScale)} onChange={(event) => set({ textScale: Number(event.target.value) })} className={selectClass}>
                {TEXT_SCALES.map((value, index) => (
                  <option key={value} value={value}>
                    {t('textSize.' + index)} ({textScalePercent(value)})
                  </option>
                ))}
              </select>
            </Field>
            <Field label={t('prefs.language')}>
              <select
                value={prefs.language}
                onChange={(event) => set({ language: event.target.value })}
                className={selectClass}
              >
                <option value="auto">{t('prefs.auto')}</option>
                <option value="en">English</option>
                <option value="th">ไทย</option>
              </select>
            </Field>
          </div>
        </div>
      </div>
    </div>
  )
}
