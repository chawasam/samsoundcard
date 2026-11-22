export const ACCENTS = {
  violet: {
    50: '245 243 255',
    100: '237 233 254',
    200: '221 214 254',
    300: '196 181 253',
    400: '167 139 250',
    500: '139 92 246',
    600: '124 58 237',
    700: '109 40 217',
    800: '91 33 182',
    900: '76 29 149',
    950: '46 16 101',
  },
  blue: {
    50: '239 246 255',
    100: '219 234 254',
    200: '191 219 254',
    300: '147 197 253',
    400: '96 165 250',
    500: '59 130 246',
    600: '37 99 235',
    700: '29 78 216',
    800: '30 64 175',
    900: '30 58 138',
    950: '23 37 84',
  },
  emerald: {
    50: '236 253 245',
    100: '209 250 229',
    200: '167 243 208',
    300: '110 231 183',
    400: '52 211 153',
    500: '16 185 129',
    600: '5 150 105',
    700: '4 120 87',
    800: '6 95 70',
    900: '6 78 59',
    950: '2 44 34',
  },
  amber: {
    50: '255 251 235',
    100: '254 243 199',
    200: '253 230 138',
    300: '252 211 77',
    400: '251 191 36',
    500: '245 158 11',
    600: '217 119 6',
    700: '180 83 9',
    800: '146 64 14',
    900: '120 53 15',
    950: '69 26 3',
  },
  rose: {
    50: '255 241 242',
    100: '255 228 230',
    200: '254 205 211',
    300: '253 164 175',
    400: '251 113 133',
    500: '244 63 94',
    600: '225 29 72',
    700: '190 18 60',
    800: '159 18 57',
    900: '136 19 55',
    950: '76 5 25',
  },
  cyan: {
    50: '236 254 255',
    100: '207 250 254',
    200: '165 243 252',
    300: '103 232 249',
    400: '34 211 238',
    500: '6 182 212',
    600: '8 145 178',
    700: '14 116 144',
    800: '21 94 117',
    900: '22 78 99',
    950: '8 51 68',
  },
}

const SHADES = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950]
const WHITE_MIX = { 50: 0.95, 100: 0.9, 200: 0.8, 300: 0.6, 400: 0.3 }
const BLACK_MIX = { 600: 0.15, 700: 0.3, 800: 0.45, 900: 0.6, 950: 0.75 }

function hexToShades(hex) {
  const raw = hex.replace('#', '')
  const full =
    raw.length === 3
      ? raw
          .split('')
          .map((c) => c + c)
          .join('')
      : raw.slice(0, 6)
  const r = parseInt(full.slice(0, 2), 16)
  const g = parseInt(full.slice(2, 4), 16)
  const b = parseInt(full.slice(4, 6), 16)
  const base = [r, g, b]

  const shades = {}
  for (const shade of SHADES) {
    if (shade === 500) {
      shades[shade] = base.join(' ')
    } else if (WHITE_MIX[shade] != null) {
      const w = WHITE_MIX[shade]
      shades[shade] = base.map((c) => Math.round(c * (1 - w) + 255 * w)).join(' ')
    } else {
      const bl = BLACK_MIX[shade]
      shades[shade] = base.map((c) => Math.round(c * (1 - bl))).join(' ')
    }
  }
  return shades
}

export function applyAccent(name) {
  let palette
  if (typeof name === 'string' && name.startsWith('#')) {
    palette = hexToShades(name)
  } else {
    palette = ACCENTS[name] || ACCENTS.violet
  }
  const root = document.documentElement.style
  for (const shade of SHADES) {
    root.setProperty(`--accent-${shade}`, palette[shade])
  }
}

// Whole-app themes: each swaps the grey scale behind Tailwind's `zinc-*` classes and picks
// light or dark mode. bg/fg are only used to draw the preview swatch in the picker.
export const THEMES = {
  "dark": {
    "mode": "dark",
    "gray": {
      "50": "250 250 250",
      "100": "244 244 245",
      "200": "228 228 231",
      "300": "212 212 216",
      "400": "161 161 170",
      "500": "113 113 122",
      "600": "82 82 91",
      "700": "63 63 70",
      "800": "39 39 42",
      "900": "24 24 27",
      "950": "9 9 11"
    },
    "bg": "9 9 11",
    "fg": "244 244 245",
    "white": "255 255 255"
  },
  "light": {
    "mode": "light",
    "gray": {
      "50": "251 246 232",
      "100": "244 236 214",
      "200": "232 221 193",
      "300": "213 199 166",
      "400": "158 143 113",
      "500": "112 99 76",
      "600": "86 75 58",
      "700": "64 55 42",
      "800": "44 38 29",
      "900": "29 25 19",
      "950": "17 14 10"
    },
    "bg": "244 236 214",
    "fg": "29 25 19",
    "white": "252 248 236"
  },
  "midnight": {
    "mode": "dark",
    "gray": {
      "50": "248 250 252",
      "100": "241 245 249",
      "200": "226 232 240",
      "300": "203 213 225",
      "400": "148 163 184",
      "500": "100 116 139",
      "600": "71 85 105",
      "700": "51 65 85",
      "800": "30 41 59",
      "900": "15 23 42",
      "950": "2 6 23"
    },
    "bg": "2 6 23",
    "fg": "241 245 249",
    "white": "255 255 255"
  },
  "contrast": {
    "mode": "dark",
    "gray": {
      "50": "255 255 255",
      "100": "252 252 252",
      "200": "242 242 244",
      "300": "232 232 236",
      "400": "212 212 218",
      "500": "178 178 186",
      "600": "120 120 128",
      "700": "78 78 86",
      "800": "40 40 44",
      "900": "18 18 20",
      "950": "0 0 0"
    },
    "bg": "0 0 0",
    "fg": "255 255 255",
    "white": "255 255 255"
  },
  "paper": {
    "mode": "light",
    "gray": {
      "50": "246 237 211",
      "100": "238 226 192",
      "200": "225 210 168",
      "300": "205 187 141",
      "400": "154 136 98",
      "500": "110 95 68",
      "600": "84 72 52",
      "700": "62 53 38",
      "800": "43 36 26",
      "900": "28 24 17",
      "950": "16 13 9"
    },
    "bg": "238 226 192",
    "fg": "28 24 17",
    "white": "248 240 220"
  }
}

export function applyTheme(name) {
  const theme = THEMES[name] || THEMES.dark
  const root = document.documentElement
  for (const shade of Object.keys(theme.gray)) {
    root.style.setProperty(`--gray-${shade}`, theme.gray[shade])
  }
  // Tailwind's `white` is themed too, so light themes have no pure-white surfaces.
  root.style.setProperty('--white', theme.white)
  root.classList.toggle('dark', theme.mode === 'dark')
}
