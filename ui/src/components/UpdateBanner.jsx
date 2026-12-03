import { useEffect, useState } from 'react'
import { on } from '../lib/api'
import { t } from '../lib/i18n'
import { installUpdate } from '../lib/update'

const btn =
  'h-6 rounded border border-zinc-300/80 px-2 text-[length:calc(11px*var(--ts))] transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 disabled:cursor-not-allowed disabled:opacity-40 dark:border-zinc-700'

/** Small notice for a new version. Never installs by itself; the button is off while sounds play. */
export default function UpdateBanner({ update, state, playing, onLater, onSkip }) {
  const [confirm, setConfirm] = useState(false)
  const [progress, setProgress] = useState(null)

  useEffect(() => {
    let unlisten = null
    let cancelled = false
    on('update-progress', (p) => setProgress(p.total ? Math.round((p.done / p.total) * 100) : 0)).then((fn) => {
      if (cancelled) fn()
      else unlisten = fn
    })
    return () => {
      cancelled = true
      if (unlisten) unlisten()
    }
  }, [])

  async function install() {
    setConfirm(false)
    setProgress(0)
    await installUpdate(state)
    setProgress(null) // still here: it failed or was cancelled
  }

  return (
    <div className="fade-in fixed left-1/2 top-2 z-40 flex -translate-x-1/2 items-center gap-2 rounded-lg border border-violet-300/70 bg-zinc-50/95 px-3 py-1.5 text-[length:calc(12px*var(--ts))] shadow-lg backdrop-blur dark:border-violet-700/60 dark:bg-zinc-900/95">
      {progress !== null ? (
        <span>{t('update.downloading', { pct: progress })}</span>
      ) : confirm ? (
        <>
          <span>{t('update.confirm')}</span>
          <button type="button" className={btn} onClick={install} disabled={playing}>
            {t('update.yes')}
          </button>
          <button type="button" className={btn} onClick={() => setConfirm(false)}>
            {t('update.cancel')}
          </button>
        </>
      ) : (
        <>
          <span>{t('update.available', { version: update.version })}</span>
          <button
            type="button"
            className={btn}
            onClick={() => setConfirm(true)}
            disabled={playing}
            title={playing ? t('update.busy') : undefined}
          >
            {t('update.install')}
          </button>
          <button type="button" className={btn} onClick={onSkip}>
            {t('update.skip')}
          </button>
          <button type="button" className={btn} onClick={onLater} aria-label={t('common.close')}>
            ✕
          </button>
        </>
      )}
    </div>
  )
}
