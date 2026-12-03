import { useEffect, useState } from 'react'
import { t } from '../lib/i18n'
import { LINE_URL, TIKTOK_URL, callQuiet, isTauri, openUrl } from '../lib/api'
import { ALL_RELEASES_URL, RELEASES_URL, installUpdate } from '../lib/update'

const btn =
  'h-8 rounded-md border border-zinc-300/80 px-3 text-xs text-zinc-600 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-300'

export default function AboutDialog({ open, onClose, state }) {
  // idle | checking | latest | failed | { version }
  const [check, setCheck] = useState('idle')

  useEffect(() => {
    if (open) setCheck('idle')
  }, [open])

  async function checkNow() {
    setCheck('checking')
    try {
      const found = await callQuiet('check_update')
      setCheck(found ? { version: found.version } : 'latest')
    } catch {
      setCheck('failed')
    }
  }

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
    <div className="fade-in fixed inset-0 z-40 flex items-center justify-center bg-black/45 p-6" onClick={onClose}>
      <div
        className="dialog-in w-[380px] rounded-xl border border-zinc-300/70 bg-zinc-50 p-5 text-center shadow-2xl dark:border-zinc-700 dark:bg-zinc-900"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="text-lg font-bold">SamSoundCard</div>
        <div className="mt-0.5 text-sm font-semibold text-violet-600 dark:text-violet-300">
          {t('about.version')} {__APP_VERSION__}
        </div>
        <p className="mt-3 text-xs text-zinc-600 dark:text-zinc-400">{t('about.desc')}</p>
        {isTauri && (
          <div className="mt-3 text-xs">
            {typeof check === 'object' ? (
              <button
                type="button"
                className={btn + ' border-violet-400 text-violet-600 dark:text-violet-300'}
                disabled={check.installing}
                onClick={async () => {
                  setCheck({ ...check, installing: true })
                  await installUpdate(state)
                  setCheck({ version: check.version }) // still here: failed or cancelled
                }}
              >
                {check.installing ? t('update.installing') : t('update.installVersion', { version: check.version })}
              </button>
            ) : (
              <button type="button" className={btn} onClick={checkNow} disabled={check === 'checking'}>
                {check === 'checking' ? t('update.checking') : t('update.check')}
              </button>
            )}
            {check === 'latest' && <div className="mt-1.5 text-emerald-600 dark:text-emerald-400">{t('update.latest')}</div>}
            {check === 'failed' && <div className="mt-1.5 text-amber-600 dark:text-amber-400">{t('update.checkFailed')}</div>}
          </div>
        )}
        <button
          type="button"
          className="mt-2 text-[11px] text-zinc-500 underline-offset-2 hover:text-violet-600 hover:underline"
          title={t('update.rollbackTip')}
          onClick={() => openUrl(ALL_RELEASES_URL)}
        >
          {t('update.rollback')} ↗
        </button>
        <div className="mt-4 flex flex-wrap justify-center gap-2">
          <button type="button" className={btn} onClick={() => openUrl(RELEASES_URL)}>
            {t('about.latest')} ↗
          </button>
          <button type="button" className={btn} onClick={() => openUrl(LINE_URL)}>
            LINE ↗
          </button>
          <button type="button" className={btn} onClick={() => openUrl(TIKTOK_URL)}>
            TikTok ↗
          </button>
        </div>
        <button type="button" onClick={onClose} className={btn + ' mt-4'}>
          {t('common.close')}
        </button>
      </div>
    </div>
  )
}
