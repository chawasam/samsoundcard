import { ALL_KEYS, THAI, hex } from '../lib/layout'
import Key from './Key'

export default function PadGrid({
  keymap,
  bank,
  selected,
  pressed,
  progressMap,
  countMap,
  missing,
  hovered,
  layout,
  onSelect,
  onDoubleClick,
  onContextMenu,
  onDragStart,
  onDrop,
  onDragOver,
  onDragLeave,
  remoteKeys,
}) {
  const keys = (keymap.banks[bank] && keymap.banks[bank].keys) || {}
  const unit = 88
  const assigned = ALL_KEYS.filter((entry) => keys[hex(entry.id)])
  const empty = ALL_KEYS.filter((entry) => !keys[hex(entry.id)]).slice(0, 8)
  const entries = [...assigned, ...empty]
  const handlers = { onSelect, onDoubleClick, onContextMenu, onDragStart, onDrop, onDragOver, onDragLeave }

  return (
    <div
      className="grid gap-3 pb-4"
      style={{ gridTemplateColumns: `repeat(8, ${unit}px)` }}
    >
      {entries.map((entry) => {
        const slot = keys[hex(entry.id)]
        return (
          <Key
            key={entry.id}
            id={entry.id}
            label={entry.label}
            slot={slot}
            thai={layout === 'th' ? THAI[entry.id] : undefined}
            unit={unit}
            selected={selected.includes(entry.id)}
            playing={progressMap[entry.id] != null}
            pressed={pressed.has(entry.id)}
            remote={!!remoteKeys && remoteKeys.has(entry.id)}
            hovered={hovered === entry.id}
            missing={!!slot && missing.includes(slot.file)}
            progress={progressMap[entry.id]}
            count={countMap[entry.id] || 0}
            {...handlers}
          />
        )
      })}
    </div>
  )
}
