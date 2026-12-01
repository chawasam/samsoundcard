import { useEffect } from 'react'
import { t } from '../lib/i18n'
import { LINE_URL, TIKTOK_URL, openUrl } from '../lib/api'

const RELEASES_URL = 'https://github.com/chawasam/samsoundcard/releases/latest'

const btn =
  'h-8 rounded-md border border-zinc-300/80 px-3 text-xs text-zinc-600 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-300'

export default function AboutDialog({ open, onClose }) {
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
