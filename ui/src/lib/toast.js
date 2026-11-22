// UI-side toasts (the backend has its own 'toast' event). `path` makes the toast clickable:
// clicking reveals the file in Explorer.
export function toast(text, { level = 'info', path } = {}) {
  window.dispatchEvent(new CustomEvent('ssc-toast', { detail: { level, text, path } }))
}
