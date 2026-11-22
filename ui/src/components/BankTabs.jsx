import { useState } from 'react'
import clsx from 'clsx'
import { call } from '../lib/api'
import { bankName, t } from '../lib/i18n'

export default function BankTabs({ state }) {
  const banks = state.keymap.banks
  const active = state.keymap.activeBank
  const [editing, setEditing] = useState(null)
  const [draft, setDraft] = useState('')
  const [menu, setMenu] = useState(null)
  const [confirmRemove, setConfirmRemove] = useState(null)
  const [confirmReset, setConfirmReset] = useState(null)

  function commit() {
    if (editing == null) return
    const name = draft.trim()
    if (name) call('rename_bank', { idx: editing, name })
    setEditing(null)
  }

  function select(idx) {
    call('set_active_bank', { idx })
  }

  function closeMenu() {
    setMenu(null)
    setConfirmRemove(null)
    setConfirmReset(null)
  }

  function removeBank(idx) {
    if (confirmRemove === idx) {
      closeMenu()
      call('remove_bank', { idx })
      return
    }
    setConfirmReset(null)
    setConfirmRemove(idx)
  }

  function resetBank(idx) {
    if (confirmReset === idx) {
      closeMenu()
      call('reset_bank', { bank: idx })
      return
    }
    setConfirmRemove(null)
    setConfirmReset(idx)
  }

  return (
    <div className="flex items-center gap-2 border-b border-zinc-300/70 px-3 py-1.5 dark:border-zinc-800">
      <div className="flex flex-1 items-center gap-1 overflow-x-auto">
        {banks.map((bank, idx) => {
          if (editing === idx) {
            return (
              <input
                key={idx}
                autoFocus
                value={draft}
                onChange={(event) => setDraft(event.target.value)}
                onBlur={commit}
                onKeyDown={(event) => {
                  if (event.key === 'Enter') commit()
                  if (event.key === 'Escape') setEditing(null)
                }}
                className="h-7 w-32 rounded-md border border-violet-400 bg-white px-2 text-xs text-zinc-900 outline-none dark:bg-zinc-900 dark:text-zinc-100"
              />
            )
          }
          return (
            <button
              key={idx}
              type="button"
              onClick={() => select(idx)}
              onDoubleClick={() => {
                setEditing(idx)
                setDraft(bankName(bank.name))
              }}
              onContextMenu={(event) => {
                event.preventDefault()
                setConfirmRemove(null)
                setConfirmReset(null)
                setMenu({ idx, name: bankName(bank.name), x: event.clientX, y: event.clientY })
              }}
              title={t('bank.rename') + ' / ' + t('bank.remove') + ' / ' + t('bank.reset')}
              className={clsx(
                'h-7 shrink-0 rounded-md px-3 text-xs font-medium transition-colors duration-150',
                idx === active
                  ? 'bg-violet-500 text-white'
                  : 'bg-zinc-200/70 text-zinc-600 hover:bg-zinc-300/80 dark:bg-zinc-800 dark:text-zinc-300 dark:hover:bg-zinc-700',
              )}
            >
              {bankName(bank.name)}
            </button>
          )
        })}
        <button
          type="button"
          onClick={() => call('add_bank', { name: t('bank.defaultName', { n: banks.length + 1 }) })}
          title={t('bank.add')}
          className="h-7 w-7 shrink-0 rounded-md border border-dashed border-zinc-400/70 text-sm leading-none text-zinc-500 transition-colors duration-150 hover:border-violet-400 hover:text-violet-500 dark:border-zinc-600"
        >
          +
        </button>
      </div>
      <span className="hidden shrink-0 text-[length:calc(10px*var(--ts))] text-zinc-500 sm:block">{t('bank.hint')}</span>

      {menu && (
        <>
          <div className="fixed inset-0 z-40" onClick={closeMenu} onContextMenu={(event) => event.preventDefault()} />
          <div
            className="fixed z-50 w-52 rounded-md border border-zinc-300/80 bg-white p-1 shadow-xl dark:border-zinc-700 dark:bg-zinc-900"
            style={{ left: menu.x, top: menu.y }}
            onClick={(event) => event.stopPropagation()}
          >
            <div className="px-2 py-1 text-[length:calc(10px*var(--ts))] uppercase tracking-wider text-zinc-500">
              {menu.name}
            </div>
            <button
              type="button"
              onClick={() => {
                setEditing(menu.idx)
                setDraft(menu.name)
                closeMenu()
              }}
              className="block w-full rounded px-2 py-1.5 text-left text-xs text-zinc-700 transition-colors duration-150 hover:bg-violet-500/10 hover:text-violet-600 dark:text-zinc-200 dark:hover:text-violet-300"
            >
              {t('bank.rename')}
            </button>
            <button
              type="button"
              onClick={() => removeBank(menu.idx)}
              className={clsx(
                'block w-full rounded px-2 py-1.5 text-left text-xs transition-colors duration-150',
                confirmRemove === menu.idx
                  ? 'bg-red-500/90 text-white'
                  : 'text-zinc-700 hover:bg-violet-500/10 hover:text-violet-600 dark:text-zinc-200 dark:hover:text-violet-300',
              )}
            >
              {confirmRemove === menu.idx ? t('bank.confirmRemove') : t('bank.remove')}
            </button>
            <button
              type="button"
              onClick={() => resetBank(menu.idx)}
              className={clsx(
                'block w-full rounded px-2 py-1.5 text-left text-xs transition-colors duration-150',
                confirmReset === menu.idx
                  ? 'bg-amber-500/90 text-white'
                  : 'text-zinc-700 hover:bg-violet-500/10 hover:text-violet-600 dark:text-zinc-200 dark:hover:text-violet-300',
              )}
            >
              {confirmReset === menu.idx ? t('bank.confirmReset') : t('bank.reset')}
            </button>
          </div>
        </>
      )}
    </div>
  )
}
