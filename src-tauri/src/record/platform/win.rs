//! Windows backend: low-level mouse and keyboard hooks on a thread of their own.
//! The hooks only read: every event is passed on unchanged, nothing is ever sent,
//! and a recording ignores events injected by other programs (`LLMHF_INJECTED`,
//! `LLKHF_INJECTED`). Typed characters are reported only as "something was typed".

use std::sync::Mutex;
use std::sync::mpsc::{self, Sender};

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F24,
    VK_HOME, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR,
    VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB,
    VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_INJECTED, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_QUIT, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
};

use super::{Button, Input, InputWatcher, OnPress, WatchError, Watching};

/// Where the hooks report. Hook procedures are plain functions, so this is global;
/// only one recording or guide runs at a time.
static SINK: Mutex<Option<Sink>> = Mutex::new(None);

enum Sink {
    Recording(Sender<Input>),
    Presses(OnPress),
}

pub struct Backend;

impl Sink {
    /// A guide takes injected presses too: over remote desktop, and with some
    /// accessibility tools, that is how the person's own presses arrive. It only looks for
    /// the next step after one. A lesson must be what a person did, so a recording doesn't.
    fn takes(&self, injected: bool) -> bool {
        !injected || matches!(self, Sink::Presses(_))
    }
}

fn send(input: Input, injected: bool) {
    if let Ok(slot) = SINK.lock()
        && let Some(sink) = slot.as_ref().filter(|s| s.takes(injected))
    {
        match (sink, input) {
            (Sink::Recording(tx), input) => {
                let _ = tx.send(input);
            }
            (Sink::Presses(on_press), Input::Click { x, y, .. }) => on_press(x, y),
            (Sink::Presses(_), _) => {}
        }
    }
}

fn down(vk: u16) -> bool {
    // SAFETY: reads the key state only.
    (unsafe { GetAsyncKeyState(i32::from(vk)) } as u16 & 0x8000) != 0
}

const MODIFIERS: [u16; 12] = [
    VK_SHIFT,
    VK_LSHIFT,
    VK_RSHIFT,
    VK_CONTROL,
    VK_LCONTROL,
    VK_RCONTROL,
    VK_MENU,
    VK_LMENU,
    VK_RMENU,
    VK_LWIN,
    VK_RWIN,
    0,
];

/// Name of a key that means something on its own, or a letter, digit or F-key for
/// a shortcut. `None` for anything else.
fn key_name(vk: u16, with_modifier: bool) -> Option<String> {
    // Keys that move or edit inside a field count as typing unless held with Ctrl,
    // Alt or Win; Enter, Tab, Esc and Delete are steps of their own.
    let named = match vk {
        VK_RETURN => "Enter",
        VK_TAB => "Tab",
        VK_ESCAPE => "Esc",
        VK_DELETE => "Delete",
        VK_BACK if with_modifier => "Backspace",
        VK_UP if with_modifier => "Up",
        VK_DOWN if with_modifier => "Down",
        VK_LEFT if with_modifier => "Left",
        VK_RIGHT if with_modifier => "Right",
        VK_HOME if with_modifier => "Home",
        VK_END if with_modifier => "End",
        VK_PRIOR if with_modifier => "PageUp",
        VK_NEXT if with_modifier => "PageDown",
        VK_SPACE if with_modifier => "Space",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.to_owned());
    }
    if (VK_F1..=VK_F24).contains(&vk) {
        return Some(format!("F{}", vk - VK_F1 + 1));
    }
    if with_modifier && (u16::from(b'A')..=u16::from(b'Z')).contains(&vk)
        || with_modifier && (u16::from(b'0')..=u16::from(b'9')).contains(&vk)
    {
        return Some(char::from(vk as u8).to_string());
    }
    None
}

/// The key as a step: a shortcut, a named key, or just "typed".
fn classify(vk: u16) -> Option<Input> {
    if MODIFIERS.contains(&vk) {
        return None;
    }
    // AltGr (right Alt) types characters such as @ on many layouts; Windows reports it
    // as Ctrl+Alt. It is typing, never a shortcut, so nothing about the key is kept.
    if down(VK_RMENU) {
        return Some(Input::Typed);
    }
    let ctrl = down(VK_CONTROL);
    let alt = down(VK_MENU);
    let win = down(VK_LWIN) || down(VK_RWIN);
    let shift = down(VK_SHIFT);
    let with_modifier = ctrl || alt || win;
    match key_name(vk, with_modifier) {
        Some(name) => {
            let mut parts: Vec<&str> = Vec::new();
            if ctrl {
                parts.push("Ctrl");
            }
            if alt {
                parts.push("Alt");
            }
            if win {
                parts.push("Win");
            }
            if shift && (with_modifier || name.len() > 1) {
                parts.push("Shift");
            }
            parts.push(&name);
            Some(Input::Key {
                chord: parts.join("+"),
            })
        }
        None if with_modifier => None, // e.g. Ctrl+[: not worth a step
        None => Some(Input::Typed),
    }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, lparam points to an MSLLHOOKSTRUCT for this call.
        let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        let button = match wparam as u32 {
            WM_LBUTTONDOWN => Some(Button::Left),
            WM_RBUTTONDOWN => Some(Button::Right),
            _ => None,
        };
        if let Some(button) = button {
            let click = Input::Click {
                x: info.pt.x,
                y: info.pt.y,
                button,
                time_ms: info.time,
            };
            send(click, info.flags & LLMHF_INJECTED != 0);
        }
    }
    // SAFETY: passes the event on unchanged.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn key_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        // SAFETY: for HC_ACTION, lparam points to a KBDLLHOOKSTRUCT for this call.
        let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        if let Some(input) = classify(info.vkCode as u16) {
            send(input, info.flags & LLKHF_INJECTED != 0);
        }
    }
    // SAFETY: passes the event on unchanged.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

impl InputWatcher for Backend {
    fn platform(&self) -> &'static str {
        "windows"
    }

    fn watch(&self, tx: Sender<Input>) -> Result<Watching, WatchError> {
        start(Sink::Recording(tx))
    }

    fn watch_presses(&self, on_press: OnPress) -> Result<Watching, WatchError> {
        start(Sink::Presses(on_press))
    }
}

/// Sets the hooks `sink` needs: mouse and keyboard for a recording, mouse only for a guide.
fn start(sink: Sink) -> Result<Watching, WatchError> {
    let with_keys = matches!(sink, Sink::Recording(_));
    {
        {
            let mut slot = SINK.lock().map_err(|_| WatchError::Os("lock".into()))?;
            if slot.is_some() {
                return Err(WatchError::Os("already watching".into()));
            }
            *slot = Some(sink);
        }
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let spawned = std::thread::Builder::new()
            .name("isensei-input-hooks".into())
            .spawn(move || {
                // SAFETY: hooks are set and removed on this thread, which runs the
                // message loop they need. The procedures only read their input.
                unsafe {
                    let module = GetModuleHandleW(std::ptr::null());
                    let mouse: HHOOK = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0);
                    let keys: HHOOK = if with_keys {
                        SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), module, 0)
                    } else {
                        std::ptr::null_mut()
                    };
                    if mouse.is_null() || (with_keys && keys.is_null()) {
                        if !mouse.is_null() {
                            UnhookWindowsHookEx(mouse);
                        }
                        if !keys.is_null() {
                            UnhookWindowsHookEx(keys);
                        }
                        let _ = ready_tx.send(Err("SetWindowsHookExW failed".into()));
                        return;
                    }
                    let _ = ready_tx.send(Ok(GetCurrentThreadId()));
                    let mut msg: MSG = std::mem::zeroed();
                    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    UnhookWindowsHookEx(mouse);
                    if !keys.is_null() {
                        UnhookWindowsHookEx(keys);
                    }
                }
            });
        let clear = || {
            if let Ok(mut slot) = SINK.lock() {
                slot.take();
            }
        };
        if spawned.is_err() {
            clear();
            return Err(WatchError::Os("cannot start the watcher thread".into()));
        }
        match ready_rx.recv() {
            Ok(Ok(thread_id)) => Ok(Watching::new(move || {
                // SAFETY: asks the hook thread to leave its message loop.
                unsafe { PostThreadMessageW(thread_id, WM_QUIT, 0, 0) };
                if let Ok(mut slot) = SINK.lock() {
                    slot.take();
                }
            })),
            Ok(Err(e)) => {
                clear();
                Err(WatchError::Os(e))
            }
            Err(_) => {
                clear();
                Err(WatchError::Os("watcher thread stopped".into()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_named_without_revealing_text() {
        assert_eq!(key_name(VK_RETURN, false).as_deref(), Some("Enter"));
        assert_eq!(key_name(u16::from(b'S'), true).as_deref(), Some("S"));
        assert_eq!(key_name(u16::from(b'S'), false), None);
        assert_eq!(key_name(VK_F1 + 4, false).as_deref(), Some("F5"));
        assert_eq!(key_name(VK_SPACE, false), None);
        assert_eq!(key_name(VK_LEFT, false), None);
        assert_eq!(key_name(VK_LEFT, true).as_deref(), Some("Left"));
    }

    #[test]
    fn injected_presses_count_in_a_guide_and_not_in_a_recording() {
        let guide = Sink::Presses(Box::new(|_, _| {}));
        let recording = Sink::Recording(mpsc::channel().0);
        assert!(guide.takes(false) && guide.takes(true));
        assert!(recording.takes(false) && !recording.takes(true));
    }

    #[test]
    fn one_watcher_at_a_time_and_stopping_frees_it() {
        let presses = || Backend.watch_presses(Box::new(|_, _| {}));
        let first = presses().expect("watch presses");
        assert!(presses().is_err());
        assert!(Backend.watch(mpsc::channel().0).is_err());
        drop(first);
        presses().expect("watch again").stop();
        Backend
            .watch(mpsc::channel().0)
            .expect("record after a guide")
            .stop();
    }
}
