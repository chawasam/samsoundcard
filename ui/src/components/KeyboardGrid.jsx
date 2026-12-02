import { useEffect, useRef, useState } from 'react'
import { BLOCKS, BOARD_H, KEYS, THAI, hex } from '../lib/layout'
import { t } from '../lib/i18n'
import Key from './Key'

const PAD = 14 // keyboard case padding, px

// A drawing of a real ANSI keyboard: keys sit at their physical positions and sizes (1u = square
// letter key) inside a keyboard case. Empty nav/numpad blocks hide by default to give the main
// block more room; the toggles above the case bring them back.
export default function KeyboardGrid({
  keymap,
  bank,
  selected,
  pressed,
  progressMap,
  countMap,
  missing,
  hovered,
  keySize,
  collapsed,
  layout,
  onToggleBlock,
  onSelect,
  onDoubleClick,
  onContextMenu,
  onDragStart,
  onDrop,
  onDragOver,
  onDragLeave,
  compact,
  compactBar,
  onCompactSize,
  remoteKeys,
}) {
  const boxRef = useRef(null)
  const [area, setArea] = useState({ w: 0, h: 0 })
  const [showEmpty, setShowEmpty] = useState({ nav: false, numpad: false })
  useEffect(() => {
    const el = boxRef.current
    const host = el && el.parentElement
    if (!host) return undefined
    const measure = () => setArea({ w: el.clientWidth, h: host.clientHeight - 24 })
    measure()
    const ro = new ResizeObserver(measure)
    ro.observe(el)
    ro.observe(host)
    return () => ro.disconnect()
  }, [])

  const keys = (keymap.banks[bank] && keymap.banks[bank].keys) || {}
  const hasSounds = (block) => KEYS.some((entry) => entry.b === block && !entry.fixed && keys[hex(entry.id)])
  const open = {
    main: true,
    nav: !collapsed.nav && (hasSounds('nav') || showEmpty.nav),
    numpad: !collapsed.numpad && (hasSounds('numpad') || showEmpty.numpad),
  }

  // Close up the gap left by a hidden block.
  const shift = { main: 0, nav: 0, numpad: 0 }
  let cursor = BLOCKS.main.w
  for (const name of ['nav', 'numpad']) {
    if (!open[name]) continue
    cursor += 0.25
    shift[name] = BLOCKS[name].x - cursor
    cursor += BLOCKS[name].w
  }
  const boardW = cursor

  const headerH = 26
  const fitW = area.w > 0 ? (area.w - PAD * 2 - 4) / boardW : 48
  const fitH = area.h > 0 ? (area.h - headerH - PAD * 2 - 8) / BOARD_H : 48
  // Never wider than the area: keySize only lowers the cap. In compact mode the window is the
  // keyboard, so the keys simply follow the window size.
  const unit = Math.max(26, Math.floor(Math.min(fitW, fitH, compact ? 200 : 96 * Math.min(1, keySize))))
  const gap = Math.max(3, Math.round(unit * 0.08))

  const caseW = boardW * unit + PAD * 2
  const caseH = BOARD_H * unit + PAD * 2

  // Compact mode: fit the window to the keyboard when the mode starts (key size from the slider)
  // and when a block opens or closes (key size kept). A window resize by the user only rescales.
  // The unit of the previous render: when a block opens, this render already measures the old
  // area against the new board width, so its own unit is too small to keep.
  const prevUnit = useRef(unit)
  const sizedOnce = useRef(false)
  useEffect(() => {
    if (!compact) {
      sizedOnce.current = false
      return
    }
    const base = sizedOnce.current ? prevUnit.current : Math.round(48 * keySize)
    sizedOnce.current = true
    // Inverse of fitW/fitH above, plus the p-2 container (16 px) and its 24 px height allowance.
    onCompactSize(base * boardW + PAD * 2 + 4 + 16 + 1, base * BOARD_H + headerH + PAD * 2 + 8 + 24 + 1)
  }, [compact, boardW]) // eslint-disable-line react-hooks/exhaustive-deps
  // Declared after the effect above, so it records this render's unit only once that has run.
  useEffect(() => {
    prevUnit.current = unit
  })

  function toggle(name) {
    if (collapsed[name]) {
      setShowEmpty((v) => ({ ...v, [name]: true }))
      onToggleBlock(name)
    } else if (!open[name]) {
      setShowEmpty((v) => ({ ...v, [name]: true }))
    } else if (!hasSounds(name)) {
      setShowEmpty((v) => ({ ...v, [name]: false }))
    } else {
      onToggleBlock(name)
    }
  }

  return (
    <div ref={boxRef} className="w-full pb-2">
      <div className="mb-1.5 flex select-none items-center justify-end gap-2" style={{ height: headerH }}>
        {['nav', 'numpad'].map((name) => (
          <button
            key={name}
            type="button"
            onClick={() => toggle(name)}
            className={
              'rounded-md border px-2 py-0.5 text-[11px] font-medium transition-colors duration-150 ' +
              (open[name]
                ? 'border-violet-400 bg-violet-500/15 text-violet-600 dark:text-violet-300'
                : 'border-zinc-300 text-zinc-500 hover:border-violet-400 hover:text-violet-500 dark:border-zinc-700')
            }
          >
            {open[name] ? '✓ ' : '+ '}
            {t('block.' + name)}
          </button>
        ))}
        {compact && compactBar}
      </div>

      <div
        className="kb-case relative mx-auto rounded-2xl"
        style={{ width: caseW, height: caseH, padding: PAD }}
      >
        <div className="relative" style={{ width: boardW * unit, height: BOARD_H * unit }}>
          {KEYS.map((entry) => {
            if (!open[entry.b]) return null
            const style = {
              position: 'absolute',
              left: (entry.x - shift[entry.b]) * unit + gap / 2,
              top: entry.y * unit + gap / 2,
            }
            const w = Math.round(entry.w * unit - gap)
            const h = Math.round(entry.h * unit - gap)
            if (entry.fixed) {
              return (
                <div
                  key={entry.id}
                  style={{ ...style, width: w, height: h }}
                  title={entry.tip ? t('kb.' + entry.tip) : t('kb.system')}
                  className="kb-cap kb-fixed flex select-none items-start rounded-lg px-1.5 pt-1 text-[10px] font-semibold"
                >
                  {entry.label.trim()}
                </div>
              )
            }
            const slot = keys[hex(entry.id)]
            const progress = progressMap[entry.id]
            return (
              <div key={entry.id} style={style}>
                <Key
                  id={entry.id}
                  label={entry.label}
                  slot={slot}
                  thai={layout === 'th' ? THAI[entry.id] : undefined}
                  unit={w}
                  height={h}
                  selected={selected.includes(entry.id)}
                  playing={progress != null}
                  count={countMap[entry.id] || 0}
                  pressed={pressed.has(entry.id)}
                  remote={!!remoteKeys && remoteKeys.has(entry.id)}
                  hovered={hovered === entry.id}
                  missing={!!slot && missing.includes(slot.file)}
                  progress={progress}
                  onSelect={onSelect}
                  onDoubleClick={onDoubleClick}
                  onContextMenu={onContextMenu}
                  onDragStart={onDragStart}
                  onDrop={onDrop}
                  onDragOver={onDragOver}
                  onDragLeave={onDragLeave}
                />
              </div>
            )
          })}
        </div>
      </div>
    </div>
  )
}
