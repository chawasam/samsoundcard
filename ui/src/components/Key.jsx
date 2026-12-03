import clsx from 'clsx'
import { hex } from '../lib/layout'
import { t } from '../lib/i18n'
import { modeIcon, playMode } from '../lib/playMode'

// A name that comes from the file: no extension, "_"/"-" as spaces, no "(1)" / "copy" tail.
function fileLabel(path) {
  if (!path) return ''
  const name = path.split(/[\\/]/).pop().replace(/\.[^.]+$/, '')
  const clean = name
    .replace(/[_-]+/g, ' ')
    .replace(/(\s*\(\d+\)|\s+(copy|สำเนา))+$/i, '')
    .replace(/\s+/g, ' ')
    .trim()
  return clean || name
}

const THAI_MARKS = /[ัิ-ฺ็-๎]/g // above/below marks take no width
const THAI = /[฀-๿]/

// Biggest font (px) at which the name fits the key, and how many lines it may use.
function fitText(text, width, height) {
  const plain = text.replace(THAI_MARKS, '')
  // Thai wraps between words on its own; a Latin word must not be split, so it has to fit one line.
  const longest = Math.max(0, ...plain.split(/\s+/).filter((word) => !THAI.test(word)).map((word) => word.length))
  for (const size of [24, 22, 20, 18, 16, 14, 13, 12, 11, 10, 9]) {
    const lines = Math.max(1, Math.min(3, Math.floor(height / (size * 1.25))))
    const perLine = Math.max(1, Math.floor(width / (size * 0.6)))
    if (plain.length <= lines * perLine && longest <= perLine) return { size, lines }
  }
  return { size: 9, lines: Math.max(1, Math.min(3, Math.floor(height / 11.25))) }
}

function isLight(hexColor) {
  const raw = hexColor.replace('#', '')
  if (raw.length !== 6) return false
  const r = parseInt(raw.slice(0, 2), 16)
  const g = parseInt(raw.slice(2, 4), 16)
  const b = parseInt(raw.slice(4, 6), 16)
  return 0.299 * r + 0.587 * g + 0.114 * b > 168
}

export default function Key({
  id,
  label,
  slot,
  thai,
  unit,
  height,
  w = 1,
  selected,
  playing,
  count,
  pressed,
  remote,
  hovered,
  missing,
  progress,
  onSelect,
  onDoubleClick,
  onContextMenu,
  onDragStart,
  onDrop,
  onDragOver,
  onDragLeave,
}) {
  const color = slot && slot.color ? slot.color : null
  const light = color ? isLight(color) : false
  const glow = color || 'rgb(var(--accent-400))'
  const text = slot ? slot.label || fileLabel(slot.file) : ''
  const keyH = height || unit
  const big = unit >= 48 && keyH >= 48
  const tiny = unit < 40 || keyH < 40
  const fit = fitText(text, unit * w - (big ? 12 : 8), keyH - (big ? 26 : 20))
  const mode = slot ? playMode(slot) : null

  const style = {
    width: Math.round(unit * w),
    height: height || unit,
    transform: pressed ? 'translateY(2px) scale(0.97)' : 'none',
    transition:
      'transform 180ms cubic-bezier(.34,1.56,.64,1), box-shadow 400ms cubic-bezier(.22,1,.36,1), border-color 200ms cubic-bezier(.4,0,.2,1)',
  }
  if (color) style.backgroundImage = `linear-gradient(180deg, ${color}, ${color}d9)`
  // A helper's press (remote) shows in sky blue, over the playing glow.
  if (remote) style.boxShadow = '0 0 0 2px #38bdf8, 0 0 20px 4px #38bdf888'
  else if (playing) style.boxShadow = `0 0 0 2px ${glow}, 0 0 22px 4px ${color ? color + '88' : 'rgb(var(--accent-400) / 0.55)'}`
  else if (hovered) style.boxShadow = '0 0 0 2px #34d399, 0 0 18px 2px #34d39966'

  return (
    <button
      type="button"
      data-key={hex(id)}
      title={slot ? `${label} — ${text}\n${t('mode.' + mode)}` : label}
      draggable={false}
      onMouseDown={(e) => onDragStart && onDragStart(e, id)}
      onClick={(e) => onSelect && onSelect(e, id)}
      onDoubleClick={(e) => onDoubleClick && onDoubleClick(e, id)}
      onContextMenu={(e) => onContextMenu && onContextMenu(e, id)}
      onDragOver={(e) => onDragOver && onDragOver(e, id)}
      onDragLeave={(e) => onDragLeave && onDragLeave(e, id)}
      onDrop={(e) => onDrop && onDrop(e, id)}
      style={style}
      className={clsx(
        'kb-cap relative flex select-none flex-col overflow-hidden rounded-lg border text-left outline-none',
        big ? 'px-1.5 pb-1.5 pt-1' : 'px-1 pb-1 pt-0.5',
        // A key with a sound is accent-tinted: the gray tone belongs to fixed keys (Esc/Tab/Shift).
        !color && (slot ? 'bg-violet-100 dark:bg-violet-900/60' : 'bg-zinc-50 dark:bg-zinc-800'),
        missing
          ? 'border-2 border-dashed border-red-500'
          : color
            ? 'border-black/25'
            : slot
              ? 'border-violet-300 dark:border-violet-700'
              : 'border-zinc-300 dark:border-zinc-700',
        color ? (light ? 'text-zinc-900' : 'text-white') : slot ? 'text-zinc-900 dark:text-white' : 'text-zinc-500 dark:text-zinc-500',
        selected && 'ring-2 ring-violet-400 ring-offset-2 ring-offset-zinc-100 dark:ring-offset-zinc-950',
        slot ? 'cursor-pointer' : 'cursor-default hover:border-zinc-400 dark:hover:border-zinc-600',
      )}
    >
      <div className="pointer-events-none flex h-3.5 shrink-0 items-center justify-between gap-1 leading-none">
        <span className={clsx('font-bold', big ? 'text-[11px]' : 'text-[9px]', slot ? 'opacity-80' : '')}>{label}</span>
        {slot && !tiny && (
          <span className={clsx('flex items-center gap-0.5 opacity-90', big ? 'text-[11px]' : 'text-[9px]')}>
            {slot.midi && <span title={t('key.midi')}>♪</span>}
            {slot.playlist && <span title={t('key.playlist')}>≡</span>}
            {slot.limitOnePlay && <span title={t('key.limit')}>①</span>}
            <span>{modeIcon(slot)}</span>
          </span>
        )}
      </div>

      {text && (
        <span
          className="pointer-events-none mt-0.5 overflow-hidden break-words font-semibold"
          style={{ fontSize: fit.size, lineHeight: 1.25, display: '-webkit-box', WebkitBoxOrient: 'vertical', WebkitLineClamp: fit.lines }}
        >
          {text}
        </span>
      )}

      {thai && unit >= 44 && !text && (
        <span className="pointer-events-none absolute bottom-1 right-1 text-[10px] leading-none opacity-70">{thai}</span>
      )}

      {count > 0 && !tiny && (
        <span className="pointer-events-none absolute bottom-1 left-1 min-w-[16px] rounded-full bg-red-500 px-1 text-center text-[10px] font-bold leading-4 text-white shadow">
          {count}
        </span>
      )}

      {progress != null && (
        <div className="pointer-events-none absolute inset-x-0 bottom-0 h-1 bg-black/25">
          <div
            className="h-full bg-white/90"
            style={{ width: `${Math.min(100, progress * 100)}%`, transition: 'width 40ms cubic-bezier(.4,0,.2,1)' }}
          />
        </div>
      )}
    </button>
  )
}
