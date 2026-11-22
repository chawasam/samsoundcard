// KeyboardEvent.code → PC scan code (extended keys | 0x100). `code` names the physical key,
// so Thai/AZERTY layouts trigger the same slot. Used only while our window has focus;
// the backend hook covers the background (docs/CONTRACT.md §A).
const SCAN = {
  Escape: 0x01, Backspace: 0x0e, Space: 0x39,
  F1: 0x3b, F2: 0x3c, F3: 0x3d, F4: 0x3e, F5: 0x3f, F6: 0x40, F7: 0x41, F8: 0x42, F9: 0x43, F10: 0x44,
  F11: 0x57, F12: 0x58,
  Backquote: 0x29, Digit1: 0x02, Digit2: 0x03, Digit3: 0x04, Digit4: 0x05, Digit5: 0x06, Digit6: 0x07,
  Digit7: 0x08, Digit8: 0x09, Digit9: 0x0a, Digit0: 0x0b, Minus: 0x0c, Equal: 0x0d,
  Tab: 0x0f, KeyQ: 0x10, KeyW: 0x11, KeyE: 0x12, KeyR: 0x13, KeyT: 0x14, KeyY: 0x15, KeyU: 0x16,
  KeyI: 0x17, KeyO: 0x18, KeyP: 0x19, BracketLeft: 0x1a, BracketRight: 0x1b, Backslash: 0x2b,
  KeyA: 0x1e, KeyS: 0x1f, KeyD: 0x20, KeyF: 0x21, KeyG: 0x22, KeyH: 0x23, KeyJ: 0x24, KeyK: 0x25,
  KeyL: 0x26, Semicolon: 0x27, Quote: 0x28, Enter: 0x1c,
  KeyZ: 0x2c, KeyX: 0x2d, KeyC: 0x2e, KeyV: 0x2f, KeyB: 0x30, KeyN: 0x31, KeyM: 0x32,
  Comma: 0x33, Period: 0x34, Slash: 0x35,
  Insert: 0x152, Home: 0x147, PageUp: 0x149, Delete: 0x153, End: 0x14f, PageDown: 0x151,
  ArrowUp: 0x148, ArrowLeft: 0x14b, ArrowDown: 0x150, ArrowRight: 0x14d,
  NumLock: 0x145, NumpadDivide: 0x135, NumpadMultiply: 0x37, NumpadSubtract: 0x4a,
  Numpad7: 0x47, Numpad8: 0x48, Numpad9: 0x49, NumpadAdd: 0x4e, Numpad4: 0x4b, Numpad5: 0x4c,
  Numpad6: 0x4d, Numpad1: 0x4f, Numpad2: 0x50, Numpad3: 0x51, NumpadEnter: 0x11c, Numpad0: 0x52,
  NumpadDecimal: 0x53,
}

export function scanCode(code) {
  return SCAN[code]
}

/** Text-entry targets keep their keys; sliders, checkboxes and buttons do not. */
export function isTextEntry(target) {
  if (!target) return false
  if (target.isContentEditable || target.tagName === 'TEXTAREA') return true
  if (target.tagName !== 'INPUT') return false
  return ['text', 'number', 'search', 'email', 'url', 'password'].includes(target.type)
}
