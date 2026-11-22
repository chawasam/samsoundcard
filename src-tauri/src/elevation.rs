// elevation.rs — Administrator (UAC) awareness for background keys.
//
// Windows UIPI never delivers keys typed into an elevated window (TikTok LIVE Studio runs
// elevated) to a non-elevated WH_KEYBOARD_LL hook, and the hook cannot even notice it: it is
// simply not called. So a watcher polls the foreground window and tells the user once per
// app, and the user can relaunch SamSoundCard elevated (UAC prompt each time).

use tauri::{AppHandle, Emitter};

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use windows::core::{w, HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HANDLE};
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
        WaitForSingleObject, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    };
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, SW_SHOWNORMAL};

    /// Some(true/false) when the token is readable; None when access is denied (a process of a
    /// higher integrity level than ours, which for UIPI is what matters).
    fn token_elevated(process: HANDLE) -> Option<bool> {
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
            let mut info = TOKEN_ELEVATION::default();
            let mut len = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                Some(&mut info as *mut _ as *mut c_void),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut len,
            )
            .is_ok();
            let _ = CloseHandle(token);
            ok.then_some(info.TokenIsElevated != 0)
        }
    }

    pub fn is_elevated() -> bool {
        token_elevated(unsafe { GetCurrentProcess() }).unwrap_or(false)
    }

    /// The exe name of the foreground window's process when it runs elevated.
    pub fn foreground_elevated() -> Option<String> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 || pid == GetCurrentProcessId() {
                return None;
            }
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let elevated = token_elevated(process).unwrap_or(true);
            let mut buf = [0u16; 520];
            let mut size = buf.len() as u32;
            let name = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut size)
                .ok()
                .map(|_| String::from_utf16_lossy(&buf[..size as usize]));
            let _ = CloseHandle(process);
            if !elevated {
                return None;
            }
            let name = name?;
            Some(name.rsplit('\\').next().unwrap_or(&name).to_string())
        }
    }

    pub fn relaunch_as_admin() -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let file = HSTRING::from(exe.as_os_str());
        let params = HSTRING::from(format!("--after {}", std::process::id()));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(params.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        unsafe { ShellExecuteExW(&mut info) }.map_err(|e| {
            if e.code() == ERROR_CANCELLED.to_hresult() {
                "cancelled".to_string()
            } else {
                e.to_string()
            }
        })
    }

    /// `--after <pid>`: wait (max 10 s) for the instance that relaunched us to exit, else the
    /// single-instance guard would hand this launch to it and quit.
    pub fn wait_for_parent() {
        let args: Vec<String> = std::env::args().collect();
        let Some(pid) = args
            .iter()
            .position(|a| a == "--after")
            .and_then(|i| args.get(i + 1))
            .and_then(|p| p.parse::<u32>().ok())
        else {
            return;
        };
        unsafe {
            if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                WaitForSingleObject(process, 10_000);
                let _ = CloseHandle(process);
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    pub fn is_elevated() -> bool {
        false
    }
    pub fn foreground_elevated() -> Option<String> {
        None
    }
    pub fn relaunch_as_admin() -> Result<(), String> {
        Err("Windows only".into())
    }
    pub fn wait_for_parent() {}
}

pub use imp::{is_elevated, relaunch_as_admin, wait_for_parent};

/// Poll the foreground window once a second while background keys are on; warn once per app.
pub fn start_watch(app: AppHandle) {
    if is_elevated() {
        return;
    }
    std::thread::spawn(move || {
        let mut warned = std::collections::HashSet::new();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            if !crate::keyhook::enabled() {
                continue;
            }
            if let Some(name) = imp::foreground_elevated() {
                if warned.insert(name.to_ascii_lowercase()) {
                    let _ = app.emit("elevated-focus", serde_json::json!({ "app": name.trim_end_matches(".exe") }));
                }
            }
        }
    });
}
