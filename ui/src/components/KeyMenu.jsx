import { useEffect, useRef, useState } from 'react'
import clsx from 'clsx'
import { call } from '../lib/api'
import { bankName, t } from '../lib/i18n'
import { hex } from '../lib/layout'
import { PLAY_MODES, playMode } from '../lib/playMode'

// Right-click menu for a key: play mode, copy to another bank, add/clear.
export default function KeyMenu({ x, y, state, keyId, selected, onAssign, onClose }) {
  const ref = useRef(null)
  const [pos, setPos] = useState({ left: x, top: y })
  const [confirmClear, setConfirmClear] = useState(false)
  const bank = state.keymap.activeBank
  const banks = state.keymap.banks
  const slot = banks[bank] && banks[bank].keys[hex(keyId)]
  const targets = selected.includes(keyId) ? selected : [keyId]
  const current = playMode(slot)

  useEffect(() => {
    const el = ref.current
    if (el) {
      const r = el.getBoundingClientRect()
      setPos({
        left: Math.min(x, window.innerWidth - r.width - 8),
        top: Math.min(y, window.innerHeight - r.height - 8),
      })
    }
    const onDown = (e) => {
      if (ref.current && !ref.current.contains(e.target)) onClose()
    }
    const onKey = (e) => {
      if (e.key === 'Escape') {
        e.stopPropagation()
        onClose()
      }
    }
    window.addEventListener('mousedown', onDown)
    window.addEventListener('keydown', onKey, true)
    window.addEventListener('blur', onClose)
    return () => {
      window.removeEventListener('mousedown', onDown)
      window.removeEventListener('keydown', onKey, true)
      window.removeEventListener('blur', onClose)
    }
  }, [])

  function setMode(mode) {
    targets.forEach((key) => {
      if (banks[bank].keys[hex(key)]) call('update_key', { bank, key, patch: mode.patch })
    })
    onClose()
  }

  function copyTo(toBank) {
    targets.forEach((key) => {
      if (banks[bank].keys[hex(key)]) {
        call('move_key', { fromBank: bank, fromKey: key, toBank, toKey: key, copy: true })
      }
    })
    onClose()
  }

  const row =
    'flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-xs transition-colors duration-100 hover:bg-violet-500 hover:text-white'

  return (
    <div
      ref={ref}
      style={pos}
      className="fade-in fixed z-50 w-60 rounded-lg border border-zinc-300 bg-white p-1 text-zinc-800 shadow-2xl dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
      onContextMenu={(e) => e.preventDefault()}
    >
      {!slot ? (
        <button type="button" className={row} onClick={() => { onClose(); onAssign(keyId) }}>
          ＋ {t('menu.addSound')}
        </button>
      ) : (
        <>
          <div className="px-2 pb-1 pt-1.5 text-[length:calc(10px*var(--ts))] font-semibold uppercase tracking-wider text-zinc-500">
            {t('panel.playMode')}
            {targets.length > 1 && ' · ' + t('panel.multi', { n: targets.length })}
          </div>
          {PLAY_MODES.map((mode) => (
            <button key={mode.id} type="button" className={row} onClick={() => setMode(mode)}>
              <span className="w-4 text-center">{mode.icon}</span>
              <span className="flex-1">{t('mode.' + mode.id)}</span>
              {current === mode.id && <span>✓</span>}
            </button>
          ))}
          {banks.length > 1 && (
            <>
              <div className="my-1 h-px bg-zinc-200 dark:bg-zinc-800" />
              <div className="px-2 pb-1 pt-1 text-[length:calc(10px*var(--ts))] font-semibold uppercase tracking-wider text-zinc-500">
                {t('menu.copyTo')}
              </div>
              {banks.map((b, index) =>
                index === bank ? null : (
                  <button key={index} type="button" className={row} onClick={() => copyTo(index)}>
                    <span className="w-4 text-center">⧉</span>
                    <span className="flex-1 truncate">{bankName(b.name)}</span>
                  </button>
                ),
              )}
            </>
          )}
          <div className="my-1 h-px bg-zinc-200 dark:bg-zinc-800" />
          <button
            type="button"
            className={clsx(row, confirmClear ? 'bg-red-500 text-white hover:bg-red-600' : 'text-red-500 hover:bg-red-500')}
            onClick={() => {
              if (!confirmClear) {
                setConfirmClear(true)
                return
              }
              targets.forEach((key) => call('clear_key', { bank, key }))
              onClose()
            }}
          >
            <span className="w-4 text-center">✕</span>
            {confirmClear ? t('panel.clearConfirm') : t('panel.clear')}
          </button>
        </>
      )}
    </div>
  )
}
