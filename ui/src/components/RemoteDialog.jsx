import { useEffect, useState } from 'react'
import { t } from '../lib/i18n'
import { call, openUrl } from '../lib/api'

const TAILSCALE_URL = 'https://tailscale.com/download'

const btn =
  'h-8 rounded-md border border-zinc-300/80 px-3 text-xs text-zinc-600 transition-colors duration-150 hover:border-violet-400 hover:text-violet-600 dark:border-zinc-700 dark:text-zinc-300'

// File > Remote: turn the helper page on/off, show the link to send, and manage helpers.
export default function RemoteDialog({ open, info, onClose }) {
  const [copied, setCopied] = useState('')

  useEffect(() => {
    if (!open) return undefined
    function onKeyDown(event) {
      if (event.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [open, onClose])

  if (!open) return null
  const running = info && info.running
  const helpers = (info && info.clients) || []

  function copy(url) {
    navigator.clipboard.writeText(url).then(() => {
      setCopied(url)
      setTimeout(() => setCopied(''), 1500)
    })
  }

  return (
    <div className="fade-in fixed inset-0 z-40 flex items-center justify-center bg-black/45 p-6" onClick={onClose}>
      <div
        className="dialog-in w-[460px] max-w-full rounded-xl border border-zinc-300/70 bg-zinc-50 p-5 shadow-2xl dark:border-zinc-700 dark:bg-zinc-900"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="flex items-center justify-between">
          <h2 className="text-base font-bold">{t('remote.dialogTitle')}</h2>
          {running ? (
            <span className="flex items-center gap-1.5 text-xs font-semibold text-emerald-500">
              <span className="h-2 w-2 rounded-full bg-emerald-500" />
              {t('remote.on')}
            </span>
          ) : null}
        </div>
        <p className="mt-2 text-xs text-zinc-600 dark:text-zinc-400">{t('remote.intro')}</p>

        {/* Where is the helper? Shown until this computer has a Tailscale address. */}
        {!(running && info.links.some((link) => link.kind === 'tailscale')) && (
          <div className="mt-3 flex flex-col gap-2 rounded-lg border border-zinc-300/80 p-3 text-xs dark:border-zinc-700">
            <div>
              <span className="font-semibold">🏠 {t('remote.sameWifi')}</span>
              <span className="text-zinc-500"> — {t('remote.sameWifiHow')}</span>
            </div>
            <div className="flex items-center gap-2">
              <div className="min-w-0 flex-1">
                <span className="font-semibold">🌏 {t('remote.otherHouse')}</span>
                <span className="text-zinc-500"> — {t('remote.tailscale')}</span>
              </div>
              <button
                type="button"
                onClick={() => openUrl(TAILSCALE_URL)}
                className="h-8 shrink-0 rounded-md bg-sky-600 px-3 text-xs font-semibold text-white transition-colors duration-150 hover:bg-sky-500"
              >
                {t('remote.tailscaleLink')} ↗
              </button>
            </div>
          </div>
        )}

        {!running ? (
          <button
            type="button"
            onClick={() => call('remote_start')}
            className="mt-4 h-10 w-full rounded-lg bg-violet-600 text-sm font-semibold text-white transition-colors duration-150 hover:bg-violet-500"
          >
            {t('remote.start')}
          </button>
        ) : (
          <>
            <div className="mt-4 text-xs font-semibold text-zinc-500">{t('remote.sendLink')}</div>
            {info.links.length === 0 && <p className="mt-1 text-xs text-amber-600">{t('remote.noLink')}</p>}
            <div className="mt-1.5 flex flex-col gap-1.5">
              {info.links.map((link) => (
                <div key={link.url} className="flex items-center gap-2 rounded-lg border border-zinc-300/80 px-2.5 py-1.5 dark:border-zinc-700">
                  <div className="min-w-0 flex-1">
                    <div className="truncate font-mono text-sm">{link.url}</div>
                    <div className="text-[11px] text-zinc-500">{t('remote.kind.' + link.kind)}</div>
                  </div>
                  <button type="button" className={btn} onClick={() => copy(link.url)}>
                    {copied === link.url ? t('remote.copied') : t('remote.copy')}
                  </button>
                </div>
              ))}
            </div>

            <div className="mt-4 text-xs font-semibold text-zinc-500">{t('remote.helpers')}</div>
            {helpers.length === 0 ? (
              <p className="mt-1 text-xs text-zinc-500">{t('remote.noHelpers')}</p>
            ) : (
              <ul className="mt-1 flex flex-col gap-1">
                {helpers.map((h) => (
                  <li key={h.id} className="flex items-center gap-2 text-sm">
                    <span className={'h-2 w-2 rounded-full ' + (h.approved ? 'bg-sky-400' : 'bg-amber-400')} />
                    <span className="min-w-0 flex-1 truncate">
                      {h.name}
                      {!h.approved && <span className="ml-1 text-xs text-zinc-500">({t('remote.waiting')})</span>}
                    </span>
                    {!h.approved && (
                      <button type="button" className={btn} onClick={() => call('remote_answer', { id: h.id, allow: true })}>
                        {t('remote.allow')}
                      </button>
                    )}
                    <button type="button" className={btn} onClick={() => call('remote_kick', { id: h.id })}>
                      {t('remote.kick')}
                    </button>
                  </li>
                ))}
              </ul>
            )}

            <label className="mt-4 flex items-center gap-2 text-sm">
              <input
                type="checkbox"
                checked={info.allowBanks}
                onChange={(event) => call('remote_allow_banks', { allow: event.target.checked })}
              />
              {t('remote.allowBanks')}
            </label>

            <p className="mt-4 text-[11px] text-zinc-500">{t('remote.firewall')}</p>
          </>
        )}

        <div className="mt-5 flex justify-end gap-2">
          {running && (
            <button type="button" className={btn} onClick={() => call('remote_stop')}>
              {t('remote.stop')}
            </button>
          )}
          <button type="button" className={btn} onClick={onClose}>
            {t('common.close')}
          </button>
        </div>
      </div>
    </div>
  )
}
