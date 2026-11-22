// The five play modes of the ttsam web soundboard, mapped onto the engine's Soundplant keymodes.
// 'other' = any advanced Soundplant keymode (fade/mute/pause...) set from the Advanced section.
export const PLAY_MODES = [
  { id: 'poly', icon: '∞', patch: { keymode: 'sustain', loop: false } },
  { id: 'restart', icon: '⏮', patch: { keymode: 'restart', loop: false } },
  { id: 'toggle', icon: '⏯', patch: { keymode: 'kill', loop: false } },
  { id: 'loop', icon: '🔁', patch: { keymode: 'kill', loop: true } },
  { id: 'hold', icon: '✋', patch: { keymode: 'kill-hold', loop: false } },
]

export function playMode(slot) {
  if (!slot) return null
  if (slot.keymode === 'sustain' && !slot.loop) return 'poly'
  if (slot.keymode === 'restart' && !slot.loop) return 'restart'
  if (slot.keymode === 'kill') return slot.loop ? 'loop' : 'toggle'
  if (slot.keymode === 'kill-hold' && !slot.loop) return 'hold'
  return 'other'
}

export function modeIcon(slot) {
  const id = playMode(slot)
  const mode = PLAY_MODES.find((m) => m.id === id)
  return mode ? mode.icon : '⚙'
}
