import en from '../i18n/en.json'
import th from '../i18n/th.json'

const dicts = { en, th }
let language = 'en'

export function setLanguage(pref) {
  if (pref === 'th') {
    language = 'th'
  } else if (pref === 'en') {
    language = 'en'
  } else if (typeof navigator !== 'undefined' && navigator.language) {
    language = navigator.language.toLowerCase().startsWith('th') ? 'th' : 'en'
  } else {
    language = 'en'
  }
  return language
}

export function getLanguage() {
  return language
}

export function t(key, vars) {
  const dict = dicts[language] || en
  let text = dict[key]
  if (text === undefined) text = en[key]
  if (text === undefined) return key
  if (vars) {
    for (const name of Object.keys(vars)) {
      text = text.split('{' + name + '}').join(String(vars[name]))
    }
  }
  return text
}

/** A bank still on its default name ("Bank 2" / "แบงก์ 2") shows in the current language. */
export function bankName(name) {
  const m = /^(?:Bank|แบงก์) (\d+)$/.exec(name || '')
  return m ? t('bank.defaultName', { n: m[1] }) : name
}
