import { askUnsaved, call, callQuiet, openUrl, pickSavePath } from './api'
import { t } from './i18n'

export const RELEASES_URL = 'https://github.com/chawasam/samsoundcard/releases/latest'
/** Every version ever released: the way back if a new version misbehaves (install an old one over it). */
export const ALL_RELEASES_URL = 'https://github.com/chawasam/samsoundcard/releases'

function toast(detail) {
  window.dispatchEvent(new CustomEvent('ssc-toast', { detail }))
}

/** Save / Don't save / Cancel when the keymap has unsaved changes. True = go on. */
export async function resolveUnsaved(state) {
  if (!state || !state.dirty) return true
  const choice = await askUnsaved()
  if (choice === 'cancel') return false
  if (choice === 'save') {
    const path = state.path || (await pickSavePath())
    if (!path) return false
    return call('save_keymap', { path }).then(() => true, () => false)
  }
  return true
}

/** Null when up to date or the check failed (offline, GitHub down): never bothers the user. */
export async function checkUpdate() {
  try {
    return await callQuiet('check_update')
  } catch {
    return null
  }
}

/** On success Windows closes the app and the installer reopens it; returns only on failure. */
export async function installUpdate(state) {
  if (!(await resolveUnsaved(state))) return
  try {
    await callQuiet('install_update')
  } catch (error) {
    // A second click while the first download runs: that one carries on, nothing to report.
    if (String(error).includes('already installing')) return
    const busy = String(error).includes('busy')
    const others = String(error).includes('other windows')
    toast({
      level: busy || others ? 'warn' : 'error',
      key: others ? 'update.otherWindows' : busy ? 'update.busy' : 'update.failed',
      ms: 12000,
      action: busy ? undefined : { label: t('update.manual'), run: () => openUrl(RELEASES_URL) },
    })
  }
}
