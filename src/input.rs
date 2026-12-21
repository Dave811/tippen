//! Keystroke capture on a dedicated Win32 Raw-Input thread.
//!
//! Every WM_INPUT is stamped with `Instant::now()` the moment it is received, independent of
//! the GUI frame loop. Events are only forwarded while a window of *this* process is in the
//! foreground - keystrokes typed into other applications are dropped before they leave the
//! capture thread and are never stored.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

#[derive(Clone, Copy, Debug)]
pub struct KeyEvent {
    /// Set-1 make code, 0xE000 added for E0-extended keys.
    pub sc: u16,
    pub down: bool,
    /// Down event for a key that was already held (auto repeat).
    pub repeat: bool,
    pub t: Instant,
}

pub struct Capture {
    pub rx: Receiver<KeyEvent>,
    pub ok: bool,
    pub error: Option<String>,
}

pub fn start(ctx: egui::Context) -> Capture {
    let (tx, rx) = channel();
    let (ready_tx, ready_rx) = channel::<Result<(), String>>();
    std::thread::Builder::new()
        .name("tippen-raw-input".into())
        .spawn(move || imp::run(tx, ready_tx, ctx))
        .expect("spawn input thread");
    match ready_rx.recv() {
        Ok(Ok(())) => Capture { rx, ok: true, error: None },
        Ok(Err(e)) => Capture { rx, ok: false, error: Some(e) },
        Err(_) => Capture { rx, ok: false, error: Some("Erfassungs-Thread beendet".into()) },
    }
}

/// System state checks (called from the UI thread).
pub fn caps_lock_on() -> bool {
    imp::caps_lock_on()
}
pub fn german_layout() -> (bool, u32) {
    imp::german_layout()
}

mod imp {
    use super::KeyEvent;
    use std::cell::RefCell;
    use std::collections::HashSet;
    use std::sync::mpsc::Sender;
    use std::time::Instant;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, GetKeyboardLayout, VK_CAPITAL};
    use windows::Win32::UI::Input::{
        GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK,
        RIM_TYPEKEYBOARD, RegisterRawInputDevices,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetMessageW,
        GetWindowThreadProcessId, HWND_MESSAGE, MSG, RegisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_INPUT,
        WNDCLASSW,
    };
    use windows::core::w;

    const RI_KEY_BREAK: u16 = 1;
    const RI_KEY_E0: u16 = 2;
    const RI_KEY_E1: u16 = 4;

    struct State {
        tx: Sender<KeyEvent>,
        held: HashSet<u16>,
        ctx: egui::Context,
        pid: u32,
    }

    thread_local! {
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    }

    pub fn caps_lock_on() -> bool {
        unsafe { (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 }
    }

    pub fn german_layout() -> (bool, u32) {
        // HKL: low word = language id, high word = device/layout id. The German layout is 0x0407
        // (also used by de-AT, de-LU, ...).
        let hkl = unsafe { GetKeyboardLayout(0) }.0 as usize as u32;
        let layout = hkl >> 16;
        let lang = hkl & 0xFFFF;
        let ok = layout == 0x0407 || (layout == lang && lang == 0x0407);
        (ok, hkl)
    }

    fn foreground_is_ours(pid: u32) -> bool {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null() {
                return false;
            }
            let mut p = 0u32;
            GetWindowThreadProcessId(fg, Some(&mut p));
            p == pid
        }
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if msg == WM_INPUT {
            let t = Instant::now();
            let mut raw = RAWINPUT::default();
            let mut size = std::mem::size_of::<RAWINPUT>() as u32;
            let n = unsafe {
                GetRawInputData(
                    HRAWINPUT(lparam.0 as *mut _),
                    RID_INPUT,
                    Some(&mut raw as *mut RAWINPUT as *mut _),
                    &mut size,
                    std::mem::size_of::<RAWINPUTHEADER>() as u32,
                )
            };
            if n != u32::MAX && n as usize >= std::mem::size_of::<RAWINPUTHEADER>() && raw.header.dwType == RIM_TYPEKEYBOARD.0
            {
                let kb = unsafe { raw.data.keyboard };
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        handle(st, kb.MakeCode, kb.Flags, t);
                    }
                });
            }
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    fn handle(st: &mut State, make: u16, flags: u16, t: Instant) {
        if flags & RI_KEY_E1 != 0 || make == 0 || make == 0xFF {
            return; // Pause key / overrun
        }
        // Fake shift that some keyboards emit around E0 navigation keys.
        if flags & RI_KEY_E0 != 0 && make == 0x2A {
            return;
        }
        let sc = if flags & RI_KEY_E0 != 0 { 0xE000 | make } else { make };
        let down = flags & RI_KEY_BREAK == 0;
        let ours = foreground_is_ours(st.pid);
        if !ours {
            // Never forward foreign keystrokes; just keep the held-set honest.
            st.held.clear();
            return;
        }
        let repeat = if down { !st.held.insert(sc) } else {
            st.held.remove(&sc);
            false
        };
        let _ = st.tx.send(KeyEvent { sc, down, repeat, t });
        st.ctx.request_repaint();
    }

    pub fn run(tx: Sender<KeyEvent>, ready: Sender<Result<(), String>>, ctx: egui::Context) {
        unsafe {
            let hinst = match GetModuleHandleW(None) {
                Ok(h) => h,
                Err(e) => {
                    let _ = ready.send(Err(format!("GetModuleHandle: {e}")));
                    return;
                }
            };
            let class = w!("TippenRawInput");
            let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinst.into(), lpszClassName: class, ..Default::default() };
            RegisterClassW(&wc);
            let hwnd = match CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!("tippen-input"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(hinst.into()),
                None,
            ) {
                Ok(h) => h,
                Err(e) => {
                    let _ = ready.send(Err(format!("CreateWindowEx: {e}")));
                    return;
                }
            };
            let dev = RAWINPUTDEVICE { usUsagePage: 0x01, usUsage: 0x06, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
            if let Err(e) = RegisterRawInputDevices(&[dev], std::mem::size_of::<RAWINPUTDEVICE>() as u32) {
                let _ = ready.send(Err(format!("RegisterRawInputDevices: {e}")));
                return;
            }
            STATE.with(|s| {
                *s.borrow_mut() = Some(State { tx, held: HashSet::new(), ctx, pid: GetCurrentProcessId() })
            });
            let _ = ready.send(Ok(()));
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                DispatchMessageW(&msg);
            }
        }
    }
}

#[allow(dead_code)]
pub type Tx = Sender<KeyEvent>;
