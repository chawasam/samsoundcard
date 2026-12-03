import { ALL_KEYS, hex } from './layout'
import { t } from './i18n'

const PALETTE = [
  '#ef4444', '#f97316', '#f59e0b', '#eab308', '#84cc16', '#22c55e',
  '#10b981', '#14b8a6', '#06b6d4', '#0ea5e9', '#3b82f6', '#6366f1',
  '#8b5cf6', '#a855f7', '#d946ef', '#ec4899', '#f43f5e', '#78716c',
  '#a8a29e', '#cbd5e1', '#fda4af', '#fcd34d', '#86efac', '#7dd3fc',
]

const DEFAULT_PREFS = {
  language: 'auto',
  theme: 'dark',
  outputDevice: null,
  bufferFrames: 256,
  fadeCurve: 'linear',
  duckRamp: 0.15,
  loudnessTarget: -16,
  backgroundInput: false,
  backgroundCombo: null,
  minimizeToTray: true,
  spacePause: false,
  view: 'keyboard',
  keySize: 1.0,
  collapsed: { nav: false, numpad: false },
  recentFiles: ['C:\\Users\\you\\Music\\Demo Set.sscmap', 'C:\\Users\\you\\Music\\Live Rig.sscmap'],
  keepAwake: true,
  midiNoteChannel: 0,
  midiCcChannel: 0,
  accent: 'violet',
}

const listeners = new Map()

export function on(event, handler) {
  if (!listeners.has(event)) listeners.set(event, new Set())
  listeners.get(event).add(handler)
  return () => {
    const set = listeners.get(event)
    if (set) set.delete(handler)
  }
}

function emit(event, payload) {
  const set = listeners.get(event)
  if (!set) return
  for (const handler of Array.from(set)) handler(payload)
}

function toast(level, key, vars) {
  emit('toast', { level, text: t(key, vars) })
}

function clone(value) {
  return JSON.parse(JSON.stringify(value))
}

function makeSlot(file, label, color, lufs, duration) {
  return {
    file,
    label,
    color,
    volume: 1.0,
    pan: 0.0,
    speed: 0.0,
    start: 0.0,
    end: null,
    fadeIn: 0.0,
    fadeOut: 0.0,
    fadeOutToEnd: false,
    loop: false,
    keymode: 'sustain',
    shiftKeymode: 'kill',
    priority: 'normal',
    chokeGroup: null,
    duckPercent: 0,
    limitOnePlay: false,
    randPitch: 0,
    randGainDb: 0,
    lowpassHz: 0,
    highpassHz: 0,
    reverb: 0,
    echo: 0,
    loudnessAuto: true,
    lufs,
    playlist: null,
    midi: null,
    duration,
  }
}

function fileFor(name) {
  return 'sounds/' + name.toLowerCase().replace(/\s+/g, '-') + '.wav'
}

function defaultGlobal() {
  return {
    masterVolume: 0.82,
    limiter: { on: false, threshold: -1.0, ratio: 20, attack: 0.003, release: 0.01, knee: 0, gain: 1.0 },
    activeBank: 0,
    outputDevice: null,
    midiCC: [],
    reverbSize: 0.7,
    reverbDamp: 0.5,
    echoSecs: 0.35,
    echoFeedback: 0.35,
  }
}

function starterBank() {
  const rows = [
    [0x10, 'Kick', '#8b5cf6'],
    [0x11, 'Snare', '#ec4899'],
    [0x12, 'Hi-Hat', '#06b6d4'],
    [0x13, 'Clap', '#f59e0b'],
    [0x14, 'Bass Drop', '#ef4444'],
    [0x15, 'Vocal Chop', '#22c55e'],
    [0x16, 'Chord Pad', '#3b82f6'],
    [0x17, 'Riser', '#d946ef'],
    [0x1e, 'Impact', '#f97316'],
    [0x1f, 'Coin', '#eab308'],
    [0x2c, 'Laser', '#10b981'],
    [0x2d, 'Applause', '#a855f7'],
  ]
  const keys = {}
  rows.forEach(([id, label, color], i) => {
    const missing = id === 0x17
    const file = missing ? 'sounds/ghost.wav' : fileFor(label)
    keys[hex(id)] = makeSlot(file, label, color, -19.4 + i * 0.7, 1.2 + (i % 5) * 0.45)
  })
  return { name: 'Bank 1', keys }
}

function secondBank() {
  const rows = [
    [0x3b, 'Airhorn', '#f43f5e'],
    [0x3c, 'Siren', '#0ea5e9'],
    [0x3d, 'Buzzer', '#a8a29e'],
    [0x3e, 'Drum Roll', '#65a30d'],
  ]
  const keys = {}
  rows.forEach(([id, label, color], i) => {
    keys[hex(id)] = makeSlot(fileFor(label), label, color, -17.8 + i, 2.6 + i * 0.3)
  })
  return { name: 'Live Set', keys }
}

function initialKeymap() {
  return {
    format: 'samsoundcard',
    version: 1,
    global: defaultGlobal(), activeBank: 0,
    banks: [starterBank(), secondBank()],
  }
}

let keymap = initialKeymap()
let path = 'C:\\Users\\you\\Music\\Demo Set.sscmap'
let dirty = false
let prefs = clone(DEFAULT_PREFS)
let undoStack = []
let redoStack = []
let missing = ['sounds/ghost.wav']
let recording = { input: false, output: false }
let layout = 'th'

function snapshot() {
  return {
    keymap,
    path,
    dirty,
    prefs,
    canUndo: undoStack.length > 0,
    canRedo: redoStack.length > 0,
    missing,
    recording,
    layout,
  }
}

function applyState() {
  emit('state', snapshot())
}

function pushUndo() {
  undoStack.push(clone(keymap))
  if (undoStack.length > 100) undoStack.shift()
  redoStack = []
  dirty = true
}

function activeBank() {
  return keymap.activeBank
}

function slotAt(bank, key) {
  const b = keymap.banks[bank]
  return b ? b.keys[hex(key)] : undefined
}

function rememberRecent(p) {
  const list = [p, ...prefs.recentFiles.filter((x) => x !== p)]
  prefs = { ...prefs, recentFiles: list.slice(0, 24) }
}

function hashString(str) {
  let h = 2166136261
  for (let i = 0; i < str.length; i++) {
    h = Math.imul(h ^ str.charCodeAt(i), 16777619)
  }
  return h >>> 0
}

const peaksCache = new Map()

function peaksFor(bank, key) {
  const slot = slotAt(bank, key)
  if (!slot) return []
  const cacheKey = bank + ':' + key + ':' + slot.file
  if (peaksCache.has(cacheKey)) return peaksCache.get(cacheKey)
  const seed = hashString(slot.file) % 997
  const out = []
  for (let i = 0; i < 2048; i++) {
    const env = Math.sin((Math.PI * i) / 2047)
    const noise = Math.abs(Math.sin(i * 0.071 + seed) * 0.62 + Math.sin(i * 0.013 + seed * 2) * 0.38)
    const amp = Math.min(1, env * (0.35 + 0.65 * noise))
    const skew = 0.75 + 0.25 * Math.sin(i * 0.31 + seed)
    out.push([-amp * skew, amp])
  }
  peaksCache.set(cacheKey, out)
  return out
}

const voices = new Map()
let voiceSeq = 0
let lastMeterActive = false

const meterTimer = setInterval(() => {
  if (voices.size === 0) {
    if (lastMeterActive) {
      lastMeterActive = false
      emit('meter', { l: 0, r: 0 })
    }
    return
  }
  lastMeterActive = true
  const base = 0.18 + Math.random() * 0.5
  emit('meter', {
    l: Math.min(1, base + Math.random() * 0.22),
    r: Math.min(1, base + Math.random() * 0.22),
  })
}, 60)

function endVoice(voice) {
  const v = voices.get(voice)
  if (!v) return
  voices.delete(voice)
  emit('voice', { key: v.key, voice, kind: 'ended', pos: v.len, len: v.len })
}

function startVoice(key, slot) {
  const voice = ++voiceSeq
  const len = slot.duration || 2
  const v = { key, voice, len, pos: 0, startedAt: Date.now() }
  voices.set(voice, v)
  emit('voice', { key, voice, kind: 'started', pos: 0, len })
  emit('key-down', { key })
  setTimeout(() => emit('key-up', { key }), 90)
  const tick = setInterval(() => {
    const live = voices.get(voice)
    if (!live) {
      clearInterval(tick)
      return
    }
    let pos = (Date.now() - live.startedAt) / 1000
    if (slot.loop && len > 0) {
      pos = pos % len
      live.pos = pos
      emit('progress', [{ key, voice, pos, len }])
      return
    }
    live.pos = pos
    if (pos >= len) {
      clearInterval(tick)
      endVoice(voice)
      return
    }
    emit('progress', [{ key, voice, pos, len }])
  }, 33)
}

const commands = {
  async get_state() {
    return snapshot()
  },

  async new_keymap() {
    keymap = {
      format: 'samsoundcard',
      version: 1,
      global: defaultGlobal(), activeBank: 0,
      banks: [{ name: t('bank.defaultName', { n: 1 }), keys: {} }],
    }
    keymap.global.masterVolume = 1.0
    path = null
    dirty = false
    undoStack = []
    redoStack = []
    missing = []
    toast('info', 'toast.newMap')
    applyState()
  },

  async open_keymap(args) {
    const p = args.path
    pushUndo()
    if (p) path = p
    dirty = false
    rememberRecent(path)
    toast('info', 'toast.opened')
    applyState()
  },

  async save_keymap(args) {
    const p = args.path || path || 'Untitled.sscmap'
    path = p
    dirty = false
    rememberRecent(p)
    toast('info', 'toast.saved')
    applyState()
  },

  async save_with_sounds(args) {
    const dir = args.dir || ''
    path = (dir ? dir + '\\' : '') + 'SamSoundCard.sscmap'
    dirty = false
    rememberRecent(path)
    toast('info', 'toast.saved')
    applyState()
  },

  async import_soundplant(args) {
    const order = ALL_KEYS.map((entry) => entry.id)
    const bank = keymap.banks[activeBank()]
    const imported = [
      ['Imported Kick', '#8b5cf6'],
      ['Imported Snare', '#ec4899'],
      ['Imported Loop', '#22c55e'],
    ]
    const targets = order.filter((id) => !bank.keys[hex(id)]).slice(0, imported.length)
    if (targets.length > 0) pushUndo()
    targets.forEach((id, index) => {
      const [label, color] = imported[index]
      bank.keys[hex(id)] = makeSlot(fileFor(label), label, color, -18, 1.8)
    })
    if (targets.length > 0) {
      applyState()
      toast('info', 'toast.imported', { n: targets.length })
    }
    return { keys: targets.length, skipped: [] }
  },

  async assign_files(args) {
    const { bank, key, paths } = args
    if (!paths || paths.length === 0) {
      toast('warn', 'toast.noFiles')
      return
    }
    const order = ALL_KEYS.map((entry) => entry.id)
    let index = order.indexOf(key)
    if (index < 0) index = 0
    pushUndo()
    const target = keymap.banks[bank]
    paths.forEach((p, i) => {
      const id = order[index + i]
      if (id === undefined) return
      const name = p.split(/[\\/]/).pop().replace(/\.[^.]+$/, '')
      target.keys[hex(id)] = makeSlot(p, name, PALETTE[i % PALETTE.length], -20 + i, 1.6 + (i % 4) * 0.5)
    })
    missing = missing.filter((m) => !paths.includes(m))
    applyState()
    toast('info', 'toast.assigned')
  },

  async update_key(args) {
    const { bank, key, patch } = args
    const slot = slotAt(bank, key)
    if (!slot || !patch) return
    pushUndo()
    Object.assign(slot, patch)
    applyState()
  },

  async clear_key(args) {
    const { bank, key } = args
    const slot = slotAt(bank, key)
    if (!slot) return
    pushUndo()
    delete keymap.banks[bank].keys[hex(key)]
    applyState()
    toast('info', 'toast.cleared')
  },

  async move_key(args) {
    const { fromBank, fromKey, toBank, toKey, copy } = args
    if (fromBank === toBank && fromKey === toKey) return
    const from = slotAt(fromBank, fromKey)
    if (!from) return
    pushUndo()
    const to = slotAt(toBank, toKey)
    if (copy) {
      keymap.banks[toBank].keys[hex(toKey)] = clone(from)
    } else {
      delete keymap.banks[fromBank].keys[hex(fromKey)]
      if (to) keymap.banks[fromBank].keys[hex(fromKey)] = to
      keymap.banks[toBank].keys[hex(toKey)] = from
    }
    applyState()
    toast('info', 'toast.moved')
  },

  async set_global(args) {
    const patch = args.patch || {}
    if (Object.keys(patch).length === 0) return
    pushUndo()
    Object.assign(keymap.global, patch)
    applyState()
  },

  async add_bank(args) {
    pushUndo()
    const n = keymap.banks.length + 1
    keymap.banks.push({ name: args.name || t('bank.defaultName', { n }), keys: {} })
    keymap.activeBank = keymap.banks.length - 1
    applyState()
  },

  async rename_bank(args) {
    const bank = keymap.banks[args.idx]
    if (!bank || !args.name) return
    pushUndo()
    bank.name = args.name
    applyState()
  },

  async remove_bank(args) {
    if (keymap.banks.length <= 1) return
    const idx = args.idx
    if (!keymap.banks[idx]) return
    pushUndo()
    keymap.banks.splice(idx, 1)
    if (keymap.activeBank >= keymap.banks.length) {
      keymap.activeBank = keymap.banks.length - 1
    }
    applyState()
  },

  async reset_bank(args) {
    const bank = keymap.banks[args.bank]
    if (!bank) return
    pushUndo()
    bank.keys = {}
    applyState()
  },

  async set_active_bank(args) {
    if (!keymap.banks[args.idx]) return
    if (keymap.activeBank === args.idx) return
    keymap.activeBank = args.idx
    dirty = true
    applyState()
  },

  async press_key(args) {
    const bank = activeBank()
    const slot = slotAt(bank, args.key)
    if (!slot) return
    startVoice(args.key, slot)
  },

  async release_key(args) {
    for (const [voice, v] of Array.from(voices.entries())) {
      if (v.key === args.key) endVoice(voice)
    }
  },

  async stop_voice(args) {
    endVoice(args.voice)
  },

  async stop_all() {
    for (const voice of Array.from(voices.keys())) endVoice(voice)
  },

  async stop_normal() {
    for (const [voice, v] of Array.from(voices.entries())) {
      const slot = slotAt(activeBank(), v.key)
      const priority = slot ? slot.priority : 'normal'
      if (priority === 'normal' || priority === 'autokill' || priority === 'autofade' || priority === 'duck') {
        endVoice(voice)
      }
    }
  },

  async panic() {
    for (const voice of Array.from(voices.keys())) endVoice(voice)
    prefs = { ...prefs, backgroundInput: false }
    applyState()
  },

  async reset_limit_one_play() {},

  async undo() {
    if (undoStack.length === 0) return
    redoStack.push(clone(keymap))
    keymap = undoStack.pop()
    dirty = true
    applyState()
  },

  async redo() {
    if (redoStack.length === 0) return
    undoStack.push(clone(keymap))
    keymap = redoStack.pop()
    dirty = true
    applyState()
  },

  async get_peaks(args) {
    return peaksFor(args.bank, args.key)
  },

  async list_output_devices() {
    return ['Default (System)', 'Speakers (Realtek Audio)', 'CABLE Input (VB-Audio)', 'Headphones (USB)']
  },

  async list_input_devices() {
    return ['Default (System)', 'Microphone (Realtek Audio)', 'Line In (USB)', 'CABLE Output (VB-Audio)']
  },

  // The browser preview has no updater: always "up to date".
  async check_update() {
    return null
  },
  async install_update() {
    throw new Error('no update')
  },
  async set_prefs(args) {
    const patch = args.patch || {}
    if (patch.collapsed) {
      prefs = { ...prefs, ...patch, collapsed: { ...prefs.collapsed, ...patch.collapsed } }
    } else {
      prefs = { ...prefs, ...patch }
    }
    applyState()
  },

  async start_input_recording() {
    recording = { ...recording, input: true }
    applyState()
    toast('info', 'toast.recordingStarted')
  },

  async stop_input_recording(args) {
    recording = { ...recording, input: false }
    if (args.save && typeof args.bank === 'number' && typeof args.key === 'number') {
      const bank = keymap.banks[args.bank]
      if (bank) {
        pushUndo()
        const n = (bank.keys[hex(args.key)] && bank.keys[hex(args.key)].label) || 'Recording'
        bank.keys[hex(args.key)] = makeSlot(
          'Recordings\\take-' + (voiceSeq + 1) + '.wav',
          n === 'Recording' ? 'Take ' + (voiceSeq + 1) : n,
          '#f43f5e',
          -18,
          2.2,
        )
        toast('info', 'toast.recordingSaved')
      }
    } else {
      toast('info', 'toast.recordingStopped')
    }
    applyState()
  },

  async toggle_output_recording() {
    recording = { ...recording, output: !recording.output }
    applyState()
    if (recording.output) {
      toast('info', 'toast.recordingStarted')
      return null
    }
    toast('info', 'toast.recordingSaved')
    return 'Recordings\\output-' + Date.now() + '.wav'
  },

  async midi_list_inputs() {
    return ['Any', 'Launchkey Mini 25', 'nanoKONTROL2']
  },

  async midi_learn_note(args) {
    const slot = slotAt(args.bank, args.key)
    if (!slot) return
    pushUndo()
    slot.midi = { device: 'any', channel: 0, note: 60 }
    applyState()
    toast('info', 'toast.noteLearned')
  },

  async midi_learn_cc(args) {
    const rules = keymap.global.midiCC || []
    const rule = rules[args.ruleIndex]
    if (!rule) return
    pushUndo()
    rule.cc = 74
    applyState()
    toast('info', 'toast.ccLearned')
  },

  async open_in_editor() {
    toast('info', 'toast.openedEditor')
  },

  async reload_sound() {
    toast('info', 'toast.reloaded')
  },

  async export_selection_wav() {
    toast('info', 'toast.exported')
  },

  async reveal_in_explorer() {
    toast('info', 'toast.revealed')
  },

  // The browser preview has no network server: the remote stays off.
  async remote_info() {
    return { running: false, links: [], allowBanks: true, clients: [] }
  },
}

export async function call(cmd, args = {}) {
  const fn = commands[cmd]
  if (!fn) throw new Error('Unknown command: ' + cmd)
  return await fn(args)
}
