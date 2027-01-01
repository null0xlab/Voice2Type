use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND, PostQuitMessage,
    PostThreadMessageW, RegisterClassW, TranslateMessage, WM_DEVICECHANGE, WM_ENDSESSION,
    WM_POWERBROADCAST, WM_QUERYENDSESSION, WM_WTSSESSION_CHANGE, WNDCLASSW,
};

use crate::error::PlatformError;

const WTS_SESSION_LOCK: usize = 7;
const WTS_SESSION_UNLOCK: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemEvent {
    Locked,
    Unlocked,
    Suspended,
    Resumed,
    DeviceChanged,
    SessionEnding,
}

type Callback = Box<dyn Fn(SystemEvent) + Send + 'static>;

static CALLBACK: OnceLock<Mutex<Option<Callback>>> = OnceLock::new();

fn callback_slot() -> &'static Mutex<Option<Callback>> {
    CALLBACK.get_or_init(|| Mutex::new(None))
}

const CLASS_NAME: [u16; 26] = [
    'V' as u16, '2' as u16, 'T' as u16, 'W' as u16, 'a' as u16, 't' as u16, 'c' as u16, 'h' as u16,
    'e' as u16, 'r' as u16, 'M' as u16, 'e' as u16, 's' as u16, 's' as u16, 'a' as u16, 'g' as u16,
    'e' as u16, 'H' as u16, 'o' as u16, 's' as u16, 't' as u16, 0, 0, 0, 0, 0,
];

unsafe extern "system" fn watcher_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_WTSSESSION_CHANGE => {
            match wparam.0 {
                WTS_SESSION_LOCK => dispatch(SystemEvent::Locked),
                WTS_SESSION_UNLOCK => dispatch(SystemEvent::Unlocked),
                _ => {}
            }
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            match wparam.0 as u32 {
                PBT_APMSUSPEND => dispatch(SystemEvent::Suspended),
                PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => dispatch(SystemEvent::Resumed),
                _ => {}
            }
            LRESULT(1)
        }
        WM_DEVICECHANGE => {
            dispatch(SystemEvent::DeviceChanged);
            LRESULT(0)
        }
        WM_QUERYENDSESSION => {
            dispatch(SystemEvent::SessionEnding);
            LRESULT(1)
        }
        WM_ENDSESSION => LRESULT(0),
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn dispatch(event: SystemEvent) {
    if let Ok(guard) = callback_slot().lock()
        && let Some(callback) = guard.as_ref()
    {
        callback(event);
    }
}

pub struct SystemWatcher {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

impl SystemWatcher {
    pub fn start(callback: impl Fn(SystemEvent) + Send + 'static) -> Result<Self, PlatformError> {
        if let Ok(mut guard) = callback_slot().lock() {
            *guard = Some(Box::new(callback));
        }
        let (ready_sender, ready_receiver) = mpsc::channel::<Result<u32, String>>();
        let join = thread::Builder::new()
            .name("voice2type-watcher".to_string())
            .spawn(move || watcher_thread(ready_sender))
            .map_err(|error| PlatformError::os("spawn system watcher", error))?;
        match ready_receiver.recv() {
            Ok(Ok(thread_id)) => Ok(Self {
                thread_id,
                join: Some(join),
            }),
            Ok(Err(message)) => {
                let _ = join.join();
                Err(PlatformError::message(message))
            }
            Err(error) => Err(PlatformError::os("system watcher startup", error)),
        }
    }
}

impl Drop for SystemWatcher {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.thread_id, 0x0012, WPARAM(0), LPARAM(0)) };
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        if let Ok(mut guard) = callback_slot().lock() {
            *guard = None;
        }
    }
}

fn watcher_thread(ready: mpsc::Sender<Result<u32, String>>) {
    unsafe {
        let instance: HINSTANCE = match GetModuleHandleW(None) {
            Ok(module) => HINSTANCE(module.0),
            Err(error) => {
                let _ = ready.send(Err(format!("module handle: {error}")));
                return;
            }
        };
        let class = WNDCLASSW {
            lpfnWndProc: Some(watcher_proc),
            hInstance: instance,
            lpszClassName: windows::core::PCWSTR(CLASS_NAME.as_ptr()),
            ..std::mem::zeroed()
        };
        RegisterClassW(&class);
        let hwnd = match CreateWindowExW(
            windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(0),
            windows::core::PCWSTR(CLASS_NAME.as_ptr()),
            windows::core::PCWSTR::null(),
            windows::Win32::UI::WindowsAndMessaging::WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        ) {
            Ok(hwnd) if !hwnd.0.is_null() => hwnd,
            Ok(_) => {
                let _ = ready.send(Err("system watcher window was not created".to_string()));
                return;
            }
            Err(error) => {
                let _ = ready.send(Err(format!("system watcher window: {error}")));
                return;
            }
        };
        let registered = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        let thread_id = windows::Win32::System::Threading::GetCurrentThreadId();
        let _ = ready.send(Ok(thread_id));
        if registered.is_err() {
            dispatch(SystemEvent::DeviceChanged);
        }
        let mut message = windows::Win32::UI::WindowsAndMessaging::MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let _ = WTSUnRegisterSessionNotification(hwnd);
        let _ = DestroyWindow(hwnd);
        PostQuitMessage(0);
    }
}
