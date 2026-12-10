//! The Windows half of the QSPICE link: a hidden window that QSPICE posts its messages to,
//! and the processes themselves. Everything about the protocol is in `mod.rs`.
//!
//! The window is message-only (no screen presence) and lives on its own thread, because
//! messages are delivered to the thread that made the window and need a running message loop.
use super::{Hwnd, Msg, Os};
use std::{
    io::Write,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    ptr::{null, null_mut},
    sync::{
        mpsc::{self, Receiver, Sender},
        Mutex,
    },
    thread::{self, JoinHandle},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
        PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage, UnregisterClassW,
        HWND_MESSAGE, MSG, WM_DESTROY, WNDCLASSW,
    },
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Application-defined messages, which is where every QSPICE message number falls.
const WM_APP: u32 = 0x8000;
const WM_APP_LAST: u32 = 0xBFFF;
/// Sent to our window to make its thread close it.
const WM_STOP: u32 = 0x8FFF;

/// The window procedure has no user data of its own here; there is one window per process.
static INBOX: Mutex<Option<Sender<Msg>>> = Mutex::new(None);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if (WM_APP..=WM_APP_LAST).contains(&msg) {
        if msg == WM_STOP {
            DestroyWindow(hwnd);
            return 0;
        }
        if let Ok(guard) = INBOX.lock() {
            if let Some(tx) = guard.as_ref() {
                let _ = tx.send((msg, w, l));
            }
        }
        // Every message we answer with 0: not stepped data, nothing to report, no error.
        return 0;
    }
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    DefWindowProcW(hwnd, msg, w, l)
}

pub struct WinOs {
    simulator: PathBuf,
    window: Hwnd,
    inbox: Receiver<Msg>,
    thread: Option<JoinHandle<()>>,
    child: Option<Child>,
    viewer: Option<Child>,
}

impl WinOs {
    pub fn new(simulator: PathBuf) -> Result<Self, String> {
        let (msg_tx, msg_rx) = mpsc::channel();
        *INBOX.lock().map_err(|e| e.to_string())? = Some(msg_tx);
        let (ready_tx, ready_rx) = mpsc::channel::<Result<Hwnd, String>>();

        let thread = thread::spawn(move || unsafe {
            let class = wide("RcLabQspiceLink");
            let instance = GetModuleHandleW(null());
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(window_proc);
            wc.hInstance = instance;
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::mem::zeroed(),
                instance,
                null(),
            );
            if hwnd as isize == 0 {
                let _ = ready_tx.send(Err("Could not create the QSPICE message window.".into()));
                return;
            }
            let _ = ready_tx.send(Ok(hwnd as isize));
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            UnregisterClassW(class.as_ptr(), instance);
        });

        let window = ready_rx
            .recv()
            .map_err(|_| "The QSPICE message window thread stopped.".to_string())??;
        Ok(Self {
            simulator,
            window,
            inbox: msg_rx,
            thread: Some(thread),
            child: None,
            viewer: None,
        })
    }
}

impl Os for WinOs {
    fn window(&self) -> Hwnd {
        self.window
    }

    fn start_simulator(&mut self, args: &[String], netlist: &str) -> Result<u32, String> {
        let mut child = Command::new(&self.simulator)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Could not start {}: {e}", self.simulator.display()))?;
        if let Some(mut stdin) = child.stdin.take() {
            // The simulator reads the netlist until the pipe closes.
            stdin
                .write_all(netlist.as_bytes())
                .map_err(|e| format!("Could not send the netlist to QSPICE: {e}"))?;
        }
        let pid = child.id();
        self.child = Some(child);
        Ok(pid)
    }

    fn simulator_running(&mut self) -> bool {
        match self.child.as_mut() {
            Some(c) => matches!(c.try_wait(), Ok(None)),
            None => false,
        }
    }

    fn kill_simulator(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    fn start_viewer(&mut self, args: &[String]) -> Result<(), String> {
        let exe = super::viewer_exe(&self.simulator);
        let child = Command::new(&exe)
            .args(args)
            .spawn()
            .map_err(|e| format!("Could not start {}: {e}", exe.display()))?;
        self.viewer = Some(child);
        Ok(())
    }

    fn kill_viewer(&mut self) {
        if let Some(mut c) = self.viewer.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    fn post(&mut self, to: Hwnd, msg: u32, wparam: usize, lparam: isize) {
        unsafe {
            PostMessageW(to as HWND, msg, wparam, lparam);
        }
    }

    fn waveform_ready(&self, path: &Path) -> bool {
        // The file starts with a text header ending in "Binary:"; data follows it.
        let Ok(bytes) = std::fs::read(path) else {
            return false;
        };
        const MARK: &[u8] = b"Binary:\n";
        bytes
            .windows(MARK.len())
            .position(|w| w == MARK)
            .is_some_and(|at| bytes.len() > at + MARK.len())
    }

    fn remove(&mut self, path: &Path) {
        let _ = std::fs::remove_file(path);
    }

    fn drain(&mut self) -> Vec<Msg> {
        self.inbox.try_iter().collect()
    }
}

impl Drop for WinOs {
    fn drop(&mut self) {
        self.kill_simulator();
        unsafe {
            PostMessageW(self.window as HWND, WM_STOP, 0, 0);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        if let Ok(mut g) = INBOX.lock() {
            *g = None;
        }
    }
}
