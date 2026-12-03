// keyhook.rs — background key input (window NOT focused).
//
// A WH_KEYBOARD_LL hook observes every key on the machine and always passes it on
// (CallNextHookEx, never consumes), so other apps still receive the key.
//
// Known upstream limit (tauri-apps/tauri#13919, measured in TTplus App PC 2026-07-20):
// the hook is never called while one of our own WebView2 windows has focus. The UI
// handles keys in that case (docs/CONTRACT.md §A). As a second guard the hook also
// ignores events while our own process owns the foreground window, so one press can
// never fire twice.
//
// Safety rules (a slow hook lags every keystroke on the machine and Windows silently
// removes it): the callback only filters and try_sends into a bounded channel; a
// worker thread does the real work. Injected events are ignored. Auto-repeat is
// suppressed with a per-scan-code "down" table of atomics (no locks in the callback).
//
// Panic (Ctrl+Win+Shift+Esc) works even while background input is off.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy)]
pub enum HookEvent {
    Key { key: u16, down: bool, shift: bool },
    Panic,
    BankPrev,
    BankNext,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Combo {
    None = 0,
    Ctrl = 1,
    Alt = 2,
    CtrlAlt = 3,
}

impl Combo {
    pub fn parse(s: Option<&str>) -> Combo {
        match s {
            Some("ctrl") => Combo::Ctrl,
            Some("alt") => Combo::Alt,
            Some("ctrl+alt") => Combo::CtrlAlt,
            _ => Combo::None,
        }
    }
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static COMBO: AtomicU8 = AtomicU8::new(0);
static TX: OnceLock<SyncSender<HookEvent>> = OnceLock::new();

/// Install the hook once and start the worker that calls `on_event`.
pub fn init(on_event: impl Fn(HookEvent) + Send + 'static) -> Result<(), String> {
    if TX.get().is_some() {
        return Ok(());
    }
    // Room for seconds of typing: the worker can wait on the app lock (a slow command, a
    // first decode), and a dropped key-up would leave a hold-mode sound ringing.
    let (tx, rx) = sync_channel::<HookEvent>(4096);
    let _ = TX.set(tx);
    std::thread::spawn(move || {
        while let Ok(ev) = rx.recv() {
            on_event(ev);
        }
    });
    imp::install()
}

pub fn set(enabled: bool, combo: Combo) {
    COMBO.store(combo as u8, Ordering::SeqCst);
    ENABLED.store(enabled, Ordering::SeqCst);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::SeqCst)
}

fn send(ev: HookEvent) {
    if let Some(tx) = TX.get() {
        let _ = tx.try_send(ev);
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId,
        SetWindowsHookExW, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL,
        WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    const ESC: u16 = 0x01;
    const PGUP: u16 = 0x149;
    const PGDN: u16 = 0x151;

    static DOWN: [AtomicBool; 512] = [const { AtomicBool::new(false) }; 512];

    fn held(vk: u16) -> bool {
        unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
    }

    fn our_window_focused() -> bool {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            pid == GetCurrentProcessId()
        }
    }

    fn combo_ok(ctrl: bool, alt: bool) -> bool {
        match COMBO.load(Ordering::SeqCst) {
            1 => ctrl && !alt,
            2 => alt && !ctrl,
            3 => ctrl && alt,
            _ => !ctrl && !alt,
        }
    }

    unsafe extern "system" fn ll_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 {
            let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
            let injected = (kb.flags.0 & LLKHF_INJECTED.0) != 0;
            let ext = if (kb.flags.0 & LLKHF_EXTENDED.0) != 0 { 0x100 } else { 0 };
            let key = ((kb.scanCode as u16) & 0xFF) | ext;
            let idx = (key as usize) & 0x1FF;
            match wparam.0 as u32 {
                WM_KEYDOWN | WM_SYSKEYDOWN if !injected => {
                    // A key-up that happens while our window has focus never reaches
                    // the hook, which would leave DOWN stuck. Inside an LL hook the async
                    // state does not yet include this event: an auto-repeat reads "held",
                    // a new press after a lost key-up reads "not held".
                    let was_down = DOWN[idx].swap(true, Ordering::Relaxed);
                    let fresh = !was_down || !held(kb.vkCode as u16);
                    if fresh {
                        let ctrl = held(VK_CONTROL.0);
                        let alt = held(VK_MENU.0);
                        let win = held(VK_LWIN.0) || held(VK_RWIN.0);
                        let shift = held(VK_SHIFT.0);
                        if key == ESC && ctrl && win && shift {
                            send(HookEvent::Panic);
                        } else if ENABLED.load(Ordering::SeqCst) && !win && !our_window_focused() {
                            if ctrl && !alt && key == PGUP {
                                send(HookEvent::BankPrev);
                            } else if ctrl && !alt && key == PGDN {
                                send(HookEvent::BankNext);
                            } else if combo_ok(ctrl, alt) {
                                send(HookEvent::Key { key, down: true, shift });
                            }
                        }
                    }
                }
                WM_KEYUP | WM_SYSKEYUP => {
                    let was_down = DOWN[idx].swap(false, Ordering::Relaxed);
                    if was_down && !injected && ENABLED.load(Ordering::SeqCst) && !our_window_focused() {
                        send(HookEvent::Key { key, down: false, shift: false });
                    }
                }
                _ => {}
            }
        }
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }

    pub fn install() -> Result<(), String> {
        // The hook is serviced by the thread that installed it; give it a thread
        // that does nothing else so it always answers within LowLevelHooksTimeout.
        let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
        std::thread::spawn(move || {
            let res = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_proc), None, 0) };
            match res {
                Ok(_) => {
                    let _ = tx.send(Ok(()));
                }
                Err(e) => {
                    let _ = tx.send(Err(format!("keyboard hook install failed: {e}")));
                    return;
                }
            }
            let mut msg = MSG::default();
            unsafe { while GetMessageW(&mut msg, None, 0, 0).as_bool() {} }
        });
        rx.recv().map_err(|e| e.to_string())?
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    pub fn install() -> Result<(), String> {
        Err("background key input is Windows-only".into())
    }
}
