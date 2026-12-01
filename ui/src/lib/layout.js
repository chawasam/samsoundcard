// Physical ANSI 104-key layout in key units (1u = one letter key). x/y = top-left, w/h = size.
// b = block ('main' | 'nav' | 'numpad'); fixed = system key that cannot hold a sound (drawn dimmed).
const k = (id, label, x, y, w = 1, h = 1, b = 'main') => ({ id, label, x, y, w, h, b })
const f = (label, x, y, w = 1, h = 1, b = 'main', tip) => ({ id: 'fx-' + label + x + y, label, x, y, w, h, b, fixed: true, tip })

const R0 = 0
const R1 = 1.25
const R2 = 2.25
const R3 = 3.25
const R4 = 4.25
const R5 = 5.25

export const KEYS = [
  // Function row
  f('Esc', 0, R0, 1, 1, 'main', 'stopAll'),
  k(0x3b, 'F1', 2, R0), k(0x3c, 'F2', 3, R0), k(0x3d, 'F3', 4, R0), k(0x3e, 'F4', 5, R0),
  k(0x3f, 'F5', 6.5, R0), k(0x40, 'F6', 7.5, R0), k(0x41, 'F7', 8.5, R0), k(0x42, 'F8', 9.5, R0),
  k(0x43, 'F9', 11, R0), k(0x44, 'F10', 12, R0), k(0x57, 'F11', 13, R0), k(0x58, 'F12', 14, R0),
  f('PrtSc', 15.25, R0, 1, 1, 'nav'), f('ScrLk', 16.25, R0, 1, 1, 'nav'), f('Pause', 17.25, R0, 1, 1, 'nav'),
  // Number row
  k(0x29, '`', 0, R1), k(0x02, '1', 1, R1), k(0x03, '2', 2, R1), k(0x04, '3', 3, R1), k(0x05, '4', 4, R1),
  k(0x06, '5', 5, R1), k(0x07, '6', 6, R1), k(0x08, '7', 7, R1), k(0x09, '8', 8, R1), k(0x0a, '9', 9, R1),
  k(0x0b, '0', 10, R1), k(0x0c, '-', 11, R1), k(0x0d, '=', 12, R1), f('Backspace', 13, R1, 2, 1, 'main', 'stopAll'),
  // QWERTY row
  k(0x0f, 'Tab', 0, R2, 1.5), k(0x10, 'Q', 1.5, R2), k(0x11, 'W', 2.5, R2), k(0x12, 'E', 3.5, R2),
  k(0x13, 'R', 4.5, R2), k(0x14, 'T', 5.5, R2), k(0x15, 'Y', 6.5, R2), k(0x16, 'U', 7.5, R2),
  k(0x17, 'I', 8.5, R2), k(0x18, 'O', 9.5, R2), k(0x19, 'P', 10.5, R2), k(0x1a, '[', 11.5, R2),
  k(0x1b, ']', 12.5, R2), k(0x2b, '\\', 13.5, R2, 1.5),
  // Home row
  f('Caps', 0, R3, 1.75), k(0x1e, 'A', 1.75, R3), k(0x1f, 'S', 2.75, R3), k(0x20, 'D', 3.75, R3),
  k(0x21, 'F', 4.75, R3), k(0x22, 'G', 5.75, R3), k(0x23, 'H', 6.75, R3), k(0x24, 'J', 7.75, R3),
  k(0x25, 'K', 8.75, R3), k(0x26, 'L', 9.75, R3), k(0x27, ';', 10.75, R3), k(0x28, "'", 11.75, R3),
  k(0x1c, 'Enter', 12.75, R3, 2.25),
  // Shift row
  f('Shift', 0, R4, 2.25, 1, 'main', 'shift'), k(0x2c, 'Z', 2.25, R4), k(0x2d, 'X', 3.25, R4),
  k(0x2e, 'C', 4.25, R4), k(0x2f, 'V', 5.25, R4), k(0x30, 'B', 6.25, R4), k(0x31, 'N', 7.25, R4),
  k(0x32, 'M', 8.25, R4), k(0x33, ',', 9.25, R4), k(0x34, '.', 10.25, R4), k(0x35, '/', 11.25, R4),
  f('Shift ', 12.25, R4, 2.75, 1, 'main', 'shift'),
  // Bottom row
  f('Ctrl', 0, R5, 1.25), f('Win', 1.25, R5, 1.25), f('Alt', 2.5, R5, 1.25),
  k(0x39, 'Space', 3.75, R5, 6.25),
  f('Alt ', 10, R5, 1.25), f('Win ', 11.25, R5, 1.25), f('Menu', 12.5, R5, 1.25), f('Ctrl ', 13.75, R5, 1.25),
  // Navigation cluster
  k(0x152, 'Insert', 15.25, R1, 1, 1, 'nav'), k(0x147, 'Home', 16.25, R1, 1, 1, 'nav'),
  k(0x149, 'PgUp', 17.25, R1, 1, 1, 'nav'),
  k(0x153, 'Delete', 15.25, R2, 1, 1, 'nav'), k(0x14f, 'End', 16.25, R2, 1, 1, 'nav'),
  k(0x151, 'PgDn', 17.25, R2, 1, 1, 'nav'),
  k(0x148, '↑', 16.25, R4, 1, 1, 'nav'),
  k(0x14b, '←', 15.25, R5, 1, 1, 'nav'), k(0x150, '↓', 16.25, R5, 1, 1, 'nav'), k(0x14d, '→', 17.25, R5, 1, 1, 'nav'),
  // Numpad
  k(0x145, 'Num', 18.5, R1, 1, 1, 'numpad'), k(0x135, '/', 19.5, R1, 1, 1, 'numpad'),
  k(0x37, '*', 20.5, R1, 1, 1, 'numpad'), k(0x4a, '-', 21.5, R1, 1, 1, 'numpad'),
  k(0x47, '7', 18.5, R2, 1, 1, 'numpad'), k(0x48, '8', 19.5, R2, 1, 1, 'numpad'),
  k(0x49, '9', 20.5, R2, 1, 1, 'numpad'), k(0x4e, '+', 21.5, R2, 1, 2, 'numpad'),
  k(0x4b, '4', 18.5, R3, 1, 1, 'numpad'), k(0x4c, '5', 19.5, R3, 1, 1, 'numpad'), k(0x4d, '6', 20.5, R3, 1, 1, 'numpad'),
  k(0x4f, '1', 18.5, R4, 1, 1, 'numpad'), k(0x50, '2', 19.5, R4, 1, 1, 'numpad'),
  k(0x51, '3', 20.5, R4, 1, 1, 'numpad'), k(0x11c, 'Enter', 21.5, R4, 1, 2, 'numpad'),
  k(0x52, '0', 18.5, R5, 2, 1, 'numpad'), k(0x53, '.', 20.5, R5, 1, 1, 'numpad'),
]

// Left edge and width of each block, used to close up the gap when a block is hidden.
export const BLOCKS = { main: { x: 0, w: 15 }, nav: { x: 15.25, w: 3 }, numpad: { x: 18.5, w: 4 } }
export const BOARD_H = 6.25

export const ALL_KEYS = KEYS.filter((entry) => !entry.fixed)

export function hex(id) {
  return '0x' + id.toString(16).toUpperCase().padStart(2, '0')
}

export const THAI = {
  0x29: 'ๅ',
  0x02: 'ๅ',
  0x03: '/',
  0x04: '_',
  0x05: 'ภ',
  0x06: 'ถ',
  0x07: 'ุ',
  0x08: 'ู',
  0x09: 'ค',
  0x0a: 'ต',
  0x0b: 'จ',
  0x0c: 'ข',
  0x0d: 'ช',
  0x10: 'ๆ',
  0x11: 'ไ',
  0x12: 'ำ',
  0x13: 'พ',
  0x14: 'ะ',
  0x15: 'ั',
  0x16: 'ี',
  0x17: 'ร',
  0x18: 'น',
  0x19: 'ย',
  0x1a: 'บ',
  0x1b: 'ล',
  0x2b: 'ฃ',
  0x1e: 'ฟ',
  0x1f: 'ห',
  0x20: 'ก',
  0x21: 'ด',
  0x22: 'เ',
  0x23: '้',
  0x24: '่',
  0x25: 'า',
  0x26: 'ส',
  0x27: 'ว',
  0x28: 'ง',
  0x2c: 'ผ',
  0x2d: 'ป',
  0x2e: 'แ',
  0x2f: 'อ',
  0x30: 'ิ',
  0x31: 'ื',
  0x32: 'ท',
  0x33: 'ม',
  0x34: 'ใ',
  0x35: 'ฝ',
}
