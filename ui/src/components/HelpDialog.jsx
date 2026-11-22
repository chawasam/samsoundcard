import { useEffect } from 'react'
import { t } from '../lib/i18n'

const MODES = [
  { icon: '∞', key: 'help.mode.poly' },
  { icon: '⏹', key: 'help.mode.restart' },
  { icon: '⏯', key: 'help.mode.toggle' },
  { icon: '🔁', key: 'help.mode.loop' },
  { icon: '✋', key: 'help.mode.hold' },
]

const SHORTCUTS = [
  ['Esc', 'help.sc.esc'],
  ['Ctrl+PgUp / Ctrl+PgDn', 'help.sc.bank'],
  ['Ctrl+Z / Ctrl+Y', 'help.sc.undoRedo'],
  ['Shift+key', 'help.sc.shift'],
  ['F1', 'help.sc.help'],
  ['Ctrl+Win+Shift+Esc', 'help.sc.panic'],
  ['Double-click a key', 'help.sc.dblclick'],
  ['Drag a file onto a key', 'help.sc.drop'],
  ['Drag a key onto a key', 'help.sc.swap'],
  ['Right-click a key', 'help.sc.context'],
]

function modeText(key) {
  const text = t(key)
  const parts = text.split(' — ')
  if (parts.length === 2) return parts
  return [text, '']
}

export default function HelpDialog({ open, onClose }) {
  useEffect(() => {
    if (!open) return undefined
    function onKeyDown(event) {
      if (event.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [open, onClose])

  if (!open) return null

  return (
    <div
      className="fade-in fixed inset-0 z-40 flex items-center justify-center bg-black/45 p-6"
      onClick={onClose}
    >
      <div
        className="dialog-in flex max-h-[82vh] w-[520px] flex-col overflow-hidden rounded-xl border border-zinc-300/70 bg-zinc-50 shadow-2xl dark:border-zinc-700 dark:bg-zinc-900"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-zinc-300/70 px-4 py-3 dark:border-zinc-800">
          <span className="text-sm font-semibold">{t('help.title')}</span>
          <button
            type="button"
            onClick={onClose}
            className="h-7 rounded-md border border-zinc-300/80 px-2 text-xs text-zinc-600 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-300"
          >
            {t('common.close')}
          </button>
        </div>

        <div className="space-y-5 overflow-y-auto px-4 py-4">
          <section className="space-y-2">
            <h3 className="text-[length:calc(11px*var(--ts))] font-semibold uppercase tracking-wider text-zinc-500">
              {t('help.modes')}
            </h3>
            <div className="space-y-1">
              {MODES.map((mode) => {
                const [name, meaning] = modeText(mode.key)
                return (
                  <div key={mode.key} className="flex items-start gap-3">
                    <span className="w-5 text-center text-base leading-5">{mode.icon}</span>
                    <div className="text-xs leading-5">
                      <span className="font-medium text-zinc-800 dark:text-zinc-100">{name}</span>
                      {meaning && (
                        <span className="text-zinc-500 dark:text-zinc-400"> — {meaning}</span>
                      )}
                    </div>
                  </div>
                )
              })}
            </div>
          </section>

          <section className="space-y-2">
            <h3 className="text-[length:calc(11px*var(--ts))] font-semibold uppercase tracking-wider text-zinc-500">
              {t('help.shortcuts')}
            </h3>
            <table className="w-full text-xs">
              <tbody>
                {SHORTCUTS.map(([combo, key]) => (
                  <tr key={key} className="align-top">
                    <td className="w-44 py-1 pr-3">
                      <span className="rounded border border-zinc-300/70 px-1.5 py-0.5 font-mono text-[length:calc(10px*var(--ts))] text-zinc-600 dark:border-zinc-700 dark:text-zinc-300">
                        {combo}
                      </span>
                    </td>
                    <td className="py-1 text-zinc-700 dark:text-zinc-300">{t(key)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>

          <section className="space-y-2">
            <h3 className="text-[length:calc(11px*var(--ts))] font-semibold uppercase tracking-wider text-zinc-500">
              {t('help.background')}
            </h3>
            <p className="text-xs leading-5 text-zinc-700 dark:text-zinc-300">
              {t('help.background.body')}
            </p>
          </section>
        </div>
      </div>
    </div>
  )
}
