import { useEffect, useState } from 'react'
import clsx from 'clsx'
import { call, on } from '../lib/api'
import { t } from '../lib/i18n'

function formatTime(seconds) {
  const value = Math.max(0, seconds)
  const minutes = Math.floor(value / 60)
  const rest = (value % 60).toFixed(1).padStart(4, '0')
  return minutes + ':' + rest
}

function MeterBar({ value, hold }) {
  return (
    <div className="relative h-2 w-24 overflow-hidden rounded-full bg-zinc-300/80 dark:bg-zinc-800">
      <div
        className="h-full rounded-full"
        style={{
          width: `${Math.min(100, Math.round(value * 100))}%`,
          background: 'linear-gradient(90deg, #22c55e 0%, #eab308 68%, #ef4444 100%)',
          transition: 'width 70ms cubic-bezier(.4,0,.2,1)',
        }}
      />
      <div
        className="absolute top-0 bottom-0 w-0.5 bg-zinc-100/90 dark:bg-zinc-100"
        style={{ left: `${Math.min(100, Math.round(hold * 100))}%`, transition: 'left 120ms cubic-bezier(.4,0,.2,1)' }}
      />
    </div>
  )
}

export default function ChannelsMeter({ voices, collapsed, onToggle }) {
  // The meter arrives ~30 times a second: kept here so only this bar re-renders, not the app.
  const [meter, setMeter] = useState({ l: 0, r: 0 })
  const [hold, setHold] = useState({ l: 0, r: 0 })
  const [countUp, setCountUp] = useState(true)

  useEffect(() => {
    let unlisten = null
    let cancelled = false
    on('meter', (event) => setMeter({ l: event.l, r: event.r })).then((fn) => {
      if (cancelled) fn()
      else unlisten = fn
    })
    return () => {
      cancelled = true
      if (unlisten) unlisten()
    }
  }, [])

  useEffect(() => {
    setHold((previous) => ({
      l: Math.max(meter.l, previous.l - 0.012),
      r: Math.max(meter.r, previous.r - 0.012),
    }))
  }, [meter])

  return (
    <div className="border-t border-zinc-300/70 bg-white/70 dark:border-zinc-800 dark:bg-zinc-900/70">
      <div className="flex items-center gap-3 px-3 py-1.5">
        <span className="text-[length:calc(10px*var(--ts))] font-semibold uppercase tracking-wider text-zinc-500">
          {t('channels.title')}
        </span>
        <span className="text-[length:calc(10px*var(--ts))] text-zinc-500">{voices.length}</span>
        <div className="ml-auto flex items-center gap-2">
          <span className="text-[length:calc(10px*var(--ts))] uppercase tracking-wider text-zinc-500">{t('channels.master')}</span>
          <MeterBar value={meter.l} hold={hold.l} />
          <MeterBar value={meter.r} hold={hold.r} />
        </div>
        <button
          type="button"
          onClick={onToggle}
          title={collapsed ? t('channels.expand') : t('channels.collapse')}
          className="rounded border border-zinc-300/70 px-1 text-[length:calc(10px*var(--ts))] leading-4 text-zinc-500 transition-colors duration-150 hover:text-violet-500 dark:border-zinc-700"
        >
          {collapsed ? '⌃' : '⌄'}
        </button>
      </div>

      {!collapsed && (
        <div className="flex min-h-[46px] gap-2 overflow-x-auto px-3 pb-2">
          {voices.length === 0 && (
            <span className="self-center text-[length:calc(11px*var(--ts))] text-zinc-500">{t('channels.empty')}</span>
          )}
          {voices.map((voice) => {
            const fraction = voice.len > 0 ? Math.min(1, voice.pos / voice.len) : 0
            const time = countUp ? formatTime(voice.pos) : '-' + formatTime(voice.len - voice.pos)
            return (
              <div
                key={voice.voice}
                className={clsx(
                  'w-44 shrink-0 rounded-md border border-zinc-300/70 bg-white/80 px-2 py-1 text-left transition-colors duration-150 hover:border-violet-400 dark:border-zinc-700 dark:bg-zinc-800/80',
                )}
              >
                <div className="flex items-center gap-1 text-[length:calc(10px*var(--ts))] text-zinc-500">
                  <span className="font-semibold text-zinc-700 dark:text-zinc-200">{voice.cap}</span>
                  <button
                    type="button"
                    onClick={() => setCountUp((value) => !value)}
                    title={countUp ? t('channels.countDown') : t('channels.countUp')}
                    className="ml-auto tabular-nums hover:text-violet-500"
                  >
                    {time}
                  </button>
                  <button
                    type="button"
                    onClick={() => call('stop_voice', { voice: voice.voice, fade: true })}
                    title={t('channels.fadeOne')}
                    className="rounded px-1 hover:bg-violet-500/15 hover:text-violet-500"
                  >
                    ↘
                  </button>
                  <button
                    type="button"
                    onClick={() => call('stop_voice', { voice: voice.voice, fade: false })}
                    title={t('channels.stopOne')}
                    className="rounded px-1 hover:bg-red-500/15 hover:text-red-500"
                  >
                    ✕
                  </button>
                </div>
                <div className="truncate text-[length:calc(11px*var(--ts))] font-medium text-zinc-800 dark:text-zinc-100">
                  {voice.label}
                </div>
                <div className="mt-1 h-1 overflow-hidden rounded-full bg-zinc-300/80 dark:bg-zinc-700">
                  <div
                    className="h-full rounded-full bg-violet-500"
                    style={{ width: `${fraction * 100}%`, transition: 'width 40ms cubic-bezier(.4,0,.2,1)' }}
                  />
                </div>
              </div>
            )
          })}
        </div>
      )}
    </div>
  )
}
