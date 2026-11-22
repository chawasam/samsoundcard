import clsx from 'clsx'
import { hex } from '../lib/layout'
import { t } from '../lib/i18n'
import { modeIcon, playMode } from '../lib/playMode'

function baseName(path) {
  if (!path) return ''
  return path.split(/[\\/]/).pop().replace(/\.[^.]+$/, '')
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
  const text = slot ? slot.label || baseName(slot.file) : ''
  const big = unit >= 48 && (height || unit) >= 48
  const mode = slot ? playMode(slot) : null

  const style = {
    width: Math.round(unit * w),
    height: height || unit,
    transform: pressed ? 'translateY(2px) scale(0.97)' : 'none',
    transition:
      'transform 180ms cubic-bezier(.34,1.56,.64,1), box-shadow 400ms cubic-bezier(.22,1,.36,1), border-color 200ms cubic-bezier(.4,0,.2,1)',
  }
  if (color) style.backgroundImage = `linear-gradient(180deg, ${color}, ${color}d9)`
  if (playing) style.boxShadow = `0 0 0 2px ${glow}, 0 0 22px 4px ${color ? color + '88' : 'rgb(var(--accent-400) / 0.55)'}`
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
        {slot && (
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
          className={clsx(
            'pointer-events-none mt-0.5 line-clamp-2 break-words font-semibold leading-tight',
            big ? 'text-[13px]' : 'text-[10px]',
          )}
        >
          {text}
        </span>
      )}

      {thai && unit >= 44 && (
        <span className="pointer-events-none absolute bottom-1 right-1 text-[10px] leading-none opacity-70">{thai}</span>
      )}

      {count > 0 && (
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
