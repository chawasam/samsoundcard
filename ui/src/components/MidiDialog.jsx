import { call } from '../lib/api'
import { t } from '../lib/i18n'

const PARAMS = ['volume', 'pan', 'speed', 'fadeIn', 'fadeOut', 'masterVolume', 'start', 'end']
const BEHAVIORS = ['direct', 'snap', 'relative']

function keysText(rule) {
  const keys = Array.isArray(rule.keys) ? rule.keys : []
  return keys.length === 0 ? t('midi.allKeys') : t('midi.keysCount', { count: keys.length })
}

export default function MidiDialog({ state, selected = [], onClose }) {
  const rules = state.keymap.global.midiCC || []

  function save(next) {
    call('set_global', { patch: { midiCC: next } })
  }

  function update(index, patch) {
    save(rules.map((rule, i) => (i === index ? { ...rule, ...patch } : rule)))
  }

  function addRule() {
    save([
      ...rules,
      { device: null, channel: 0, cc: 74, param: 'volume', keys: [], mode: 'direct', step: 5 },
    ])
  }

  const inputClass =
    'w-full rounded border border-zinc-300/80 bg-white px-2 py-1 text-xs text-zinc-800 outline-none focus:border-violet-400 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100'
  const labelClass = 'block text-[length:calc(10px*var(--ts))] uppercase tracking-wider text-zinc-500'

  return (
    <div
      className="fade-in fixed inset-0 z-40 flex items-center justify-center bg-black/45 p-6"
      onClick={onClose}
    >
      <div
        className="dialog-in flex max-h-[82vh] w-[760px] flex-col overflow-hidden rounded-xl border border-zinc-300/70 bg-zinc-50 shadow-2xl dark:border-zinc-700 dark:bg-zinc-900"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="flex items-center gap-2 border-b border-zinc-300/70 px-4 py-3 dark:border-zinc-800">
          <span className="text-sm font-semibold">{t('midi.title')}</span>
          <button
            type="button"
            onClick={addRule}
            className="ml-2 h-7 rounded-md bg-violet-500 px-2 text-xs font-medium text-white transition-colors duration-150 hover:bg-violet-400"
          >
            {t('midi.addRule')}
          </button>
          <button
            type="button"
            onClick={onClose}
            className="ml-auto h-7 rounded-md border border-zinc-300/80 px-2 text-xs text-zinc-600 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-300"
          >
            {t('common.close')}
          </button>
        </div>

        <div className="space-y-2 overflow-y-auto px-4 py-3">
          {rules.length === 0 && <div className="py-6 text-center text-xs text-zinc-500">{t('midi.empty')}</div>}

          {rules.map((rule, index) => (
            <div
              key={index}
              className="grid grid-cols-12 items-end gap-2 rounded-md border border-zinc-300/70 bg-white/60 p-2 dark:border-zinc-800 dark:bg-zinc-800/40"
            >
              <div className="col-span-2">
                <label className={labelClass}>{t('midi.device')}</label>
                <input
                  value={rule.device || 'any'}
                  onChange={(event) => update(index, { device: event.target.value === 'any' ? null : event.target.value })}
                  className={inputClass}
                />
              </div>
              <div className="col-span-1">
                <label className={labelClass}>{t('midi.channel')}</label>
                <input
                  type="number"
                  min="0"
                  max="15"
                  value={rule.channel}
                  onChange={(event) => update(index, { channel: Number(event.target.value) })}
                  className={inputClass}
                />
              </div>
              <div className="col-span-1">
                <label className={labelClass}>{t('midi.cc')}</label>
                <input
                  type="number"
                  min="0"
                  max="127"
                  value={rule.cc}
                  onChange={(event) => update(index, { cc: Number(event.target.value) })}
                  className={inputClass}
                />
              </div>
              <div className="col-span-2">
                <label className={labelClass}>{t('midi.param')}</label>
                <select
                  value={rule.param}
                  onChange={(event) => update(index, { param: event.target.value })}
                  className={inputClass}
                >
                  {PARAMS.map((param) => (
                    <option key={param} value={param}>
                      {t('param.' + param)}
                    </option>
                  ))}
                </select>
              </div>
              <div className="col-span-2">
                <label className={labelClass}>{t('midi.keys')}</label>
                <div className="px-1 py-1 text-xs text-zinc-600 dark:text-zinc-300">{keysText(rule)}</div>
              </div>
              <div className="col-span-1">
                <label className={labelClass}>{t('midi.behavior')}</label>
                <select
                  value={rule.mode || 'direct'}
                  onChange={(event) => update(index, { mode: event.target.value })}
                  className={inputClass}
                >
                  {BEHAVIORS.map((behavior) => (
                    <option key={behavior} value={behavior}>
                      {t('midi.' + behavior)}
                    </option>
                  ))}
                </select>
              </div>
              <div className="col-span-1">
                <label className={labelClass}>{t('midi.step')}</label>
                <input
                  type="number"
                  min="0"
                  max="100"
                  value={rule.step}
                  onChange={(event) => update(index, { step: Number(event.target.value) })}
                  className={inputClass}
                />
              </div>
              <div className="col-span-2 flex gap-1">
                <button
                  type="button"
                  onClick={() => call('midi_learn_cc', { ruleIndex: index, keys: selected })}
                  className="h-7 flex-1 rounded border border-zinc-300/80 px-2 text-[length:calc(11px*var(--ts))] text-zinc-600 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-300"
                >
                  {t('midi.learn')}
                </button>
                <button
                  type="button"
                  onClick={() => save(rules.filter((_, i) => i !== index))}
                  className="h-7 flex-1 rounded border border-red-400/70 px-2 text-[length:calc(11px*var(--ts))] text-red-500 transition-colors duration-150 hover:bg-red-500/10"
                >
                  {t('midi.remove')}
                </button>
              </div>
            </div>
          ))}
        </div>
      </div>
    </div>
  )
}
