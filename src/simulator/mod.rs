//! Runs a netlist in QSPICE and shows its waveform viewer, following QSPICE's
//! "Appendix I: Inter-Process Communication".
//!
//! We play the SCHEMATIC role: launch the SIMULATOR (`QSPICE64.exe -pipe ... -hWnd=<ours>`),
//! watch for the waveform file, launch the WAVEFORM viewer (`QUX.exe -viewer ...`), and trade
//! window messages with both.
//!
//! [`Session`] holds the whole protocol and touches the machine only through [`Os`], so it is
//! tested here with a fake. The real `Os` (a hidden message window plus process launching) is
//! in `win.rs`, Windows only; elsewhere [`open`] reports that QSPICE is unavailable.
use std::path::{Path, PathBuf};

pub mod netlister;
#[cfg(windows)]
mod win;

/// A window handle, as the integer the messages carry.
pub type Hwnd = isize;

/// A message that reached our window: (message, wParam, lParam).
pub type Msg = (u32, usize, isize);

/// Message numbers from the appendix.
pub mod m {
    // WAVEFORM -> us
    pub const WAVE_FILE_ERROR: u32 = 0x8401;
    pub const WAVE_CHECK_IN: u32 = 0x8402;
    pub const WAVE_RERUN: u32 = 0x8403;
    pub const WAVE_RERUN_2: u32 = 0x8404;
    pub const WAVE_EXITED: u32 = 0x8405;
    pub const WAVE_ABORT: u32 = 0x8406;
    pub const WAVE_CLEAR_DATA: u32 = 0x8439;
    // us -> WAVEFORM
    pub const WAVE_CLOSE: u32 = 0x840F;
    pub const WAVE_INVALID: u32 = 0x8412;
    pub const WAVE_REOPEN: u32 = 0x8413;
    pub const WAVE_SIM_DONE: u32 = 0x8414;
    pub const WAVE_TO_TOP: u32 = 0x8415;
    // Pause / resume / clear: WAVEFORM -> us, and us -> SIMULATOR. wParam 0 = clear, 1 = pause,
    // 2 = resume.
    pub const SIM_CONTROL: u32 = 0x80F0;
    // SIMULATOR -> us. wParam 0 and lParam = its window handle checks in; otherwise the two
    // parameters are two characters of status-bar text, and 0, 0 ends the line.
    pub const SIM_STATUS: u32 = 0x80FF;
    // SIMULATOR -> us: console text, same encoding.
    pub const SIM_CONSOLE: u32 = 0x8100;
}

/// Characters arrive two at a time in wParam and lParam; (0, 0) ends the line.
#[derive(Default)]
struct Text {
    buf: String,
}

impl Text {
    /// Returns the finished line when `(0, 0)` arrives.
    fn push(&mut self, a: usize, b: isize) -> Option<String> {
        if a == 0 && b == 0 {
            return Some(std::mem::take(&mut self.buf));
        }
        for c in [a as u32, b as u32] {
            if c != 0 {
                if let Some(ch) = char::from_u32(c) {
                    self.buf.push(ch);
                }
            }
        }
        None
    }
}

/// What the session needs from the machine.
pub trait Os {
    /// Our message window, which both programs post to.
    fn window(&self) -> Hwnd;
    /// Start the simulator with `args`, feed it `netlist` on stdin, return its process id.
    fn start_simulator(&mut self, args: &[String], netlist: &str) -> Result<u32, String>;
    fn simulator_running(&mut self) -> bool;
    fn kill_simulator(&mut self);
    fn start_viewer(&mut self, args: &[String]) -> Result<(), String>;
    fn kill_viewer(&mut self);
    /// Post a message to another program's window.
    fn post(&mut self, to: Hwnd, msg: u32, wparam: usize, lparam: isize);
    /// Does the waveform file hold data yet?
    fn waveform_ready(&self, path: &Path) -> bool;
    fn remove(&mut self, path: &Path);
    /// Messages received since the last call, in order.
    fn drain(&mut self) -> Vec<Msg>;
}

/// Command line for the simulator, from the appendix: the netlist comes over stdin (`-pipe`),
/// the schematic path only fixes where `.inc` / `.lib` are looked for.
pub fn simulator_args(schematic: &Path, waveform: &Path, window: Hwnd) -> Vec<String> {
    vec![
        "-pipe".into(),
        "-QUX".into(),
        "-Op".into(),
        schematic.display().to_string(),
        "-r".into(),
        waveform.display().to_string(),
        format!("-hWnd={window}"),
    ]
}

/// Command line for the waveform viewer: our window, where to put its window
/// (`left,top,right,bottom`), the waveform file and the simulator's process id.
pub fn viewer_args(window: Hwnd, rect: [i32; 4], waveform: &Path, sim_pid: u32) -> Vec<String> {
    vec![
        "-viewer".into(),
        window.to_string(),
        format!("{},{},{},{}", rect[0], rect[1], rect[2], rect[3]),
        waveform.display().to_string(),
        "-simProcessID".into(),
        sim_pid.to_string(),
    ]
}

/// `QUX.exe` sits beside `QSPICE64.exe`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn viewer_exe(simulator: &Path) -> PathBuf {
    simulator.with_file_name("QUX.exe")
}

const DEFAULT_RECT: [i32; 4] = [80, 80, 1080, 640];

pub struct Session {
    os: Box<dyn Os>,
    schematic: PathBuf,
    waveform: PathBuf,
    netlist: Option<String>,
    sim_pid: Option<u32>,
    sim_hwnd: Option<Hwnd>,
    sim_finished: bool,
    viewer_started: bool,
    viewer_hwnd: Option<Hwnd>,
    /// New data is coming for a viewer that is already open.
    reopen: bool,
    status_text: Text,
    console_text: Text,
    console: Vec<String>,
    status: String,
    /// Start the viewer with `-viewer <our window> ...` and talk to it, or just open the file
    /// in it. See [`Session::with_viewer_ipc`].
    viewer_ipc: bool,
    log: Option<PathBuf>,
}

// Only the Windows build opens a real session; other platforms still compile and test it.
#[cfg_attr(not(windows), allow(dead_code))]
impl Session {
    pub fn new(os: Box<dyn Os>, work_dir: &Path) -> Self {
        Self {
            os,
            schematic: work_dir.join("rc_lab.qsch"),
            waveform: work_dir.join("rc_lab.qraw"),
            netlist: None,
            sim_pid: None,
            sim_hwnd: None,
            sim_finished: true,
            viewer_started: false,
            viewer_hwnd: None,
            reopen: false,
            status_text: Text::default(),
            console_text: Text::default(),
            console: Vec::new(),
            status: String::new(),
            viewer_ipc: true,
            log: None,
        }
    }

    /// `true`: the viewer is started as the appendix describes (`-viewer <window> ...`), and it
    /// then reports back to our window. `false`: it is started as `QUX.exe <file>`, which is
    /// what double-clicking a `.qraw` does. That shows the waveform but has no messages, so
    /// each new run closes the viewer and opens another, after the simulator has finished.
    pub fn with_viewer_ipc(mut self, on: bool) -> Self {
        self.viewer_ipc = on;
        self
    }

    /// Append every command line and window message to this file, to debug the link.
    pub fn with_log(mut self, path: Option<PathBuf>) -> Self {
        self.log = path;
        self
    }

    fn log(&self, line: &str) {
        if let Some(p) = &self.log {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
            {
                let _ = writeln!(f, "{line}");
            }
        }
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    /// Everything the simulator has printed to its console. Only the tests read it so far.
    #[cfg(test)]
    pub fn console(&self) -> &[String] {
        &self.console
    }

    /// Simulate `netlist`. If a viewer is already open it is told its data is stale and is
    /// reopened on the new file.
    pub fn run(&mut self, netlist: String) -> Result<(), String> {
        self.stop_simulator();
        if !self.viewer_ipc {
            // Anything still queued is from the last run, which nothing is polling for now.
            self.os.drain();
            // No way to tell this viewer its data changed: close it, and open a new one.
            if self.viewer_started {
                self.os.kill_viewer();
                self.viewer_started = false;
            }
            self.reopen = false;
        } else if let Some(v) = self.viewer_hwnd {
            self.os.post(v, m::WAVE_INVALID, 0, 0);
            self.reopen = true;
        } else {
            self.reopen = self.viewer_started;
        }
        self.os.remove(&self.waveform);
        self.console.clear();
        self.sim_hwnd = None;
        let args = simulator_args(&self.schematic, &self.waveform, self.os.window());
        self.log(&format!("simulator: {args:?}"));
        let pid = self.os.start_simulator(&args, &netlist).inspect_err(|e| {
            self.status = e.clone();
        })?;
        self.netlist = Some(netlist);
        self.sim_pid = Some(pid);
        self.sim_finished = false;
        self.status = "Simulating in QSPICE...".into();
        Ok(())
    }

    /// Call every so often (a tenth of a second is plenty): reads messages, opens the viewer
    /// once there is data, and notices the simulator finishing.
    pub fn poll(&mut self) {
        for (msg, w, l) in self.os.drain() {
            self.log(&format!("message {msg:#06x} wparam={w} lparam={l}"));
            self.on_message(msg, w, l);
        }

        if !self.sim_finished && self.sim_pid.is_some() && !self.os.simulator_running() {
            self.sim_finished = true;
            self.tell_viewer_done();
            if self.os.waveform_ready(&self.waveform) {
                self.status = "Simulation finished.".into();
            } else {
                // No more data is coming, so stop looking for it.
                self.sim_pid = None;
                self.status = format!(
                    "QSPICE produced no waveform.{}",
                    self.console
                        .last()
                        .map(|l| format!(" Last output: {l}"))
                        .unwrap_or_default()
                );
            }
        }

        // The viewer opens once there is data. Without messages it cannot follow a file that
        // is still being written, so then it waits for the simulator to finish.
        // Checking reads the whole file, so only look while the viewer is waiting for it.
        let ready = self.awaiting_viewer()
            && self.os.waveform_ready(&self.waveform)
            && (self.viewer_ipc || self.sim_finished);
        if ready {
            if !self.viewer_started {
                let args = if self.viewer_ipc {
                    let pid = self.sim_pid.unwrap_or(0);
                    viewer_args(self.os.window(), DEFAULT_RECT, &self.waveform, pid)
                } else {
                    vec![self.waveform.display().to_string()]
                };
                self.log(&format!("viewer: {args:?}"));
                match self.os.start_viewer(&args) {
                    Ok(()) => self.viewer_started = true,
                    Err(e) => {
                        self.status = e;
                        self.sim_pid = None;
                    }
                }
            } else if self.reopen {
                if let Some(v) = self.viewer_hwnd {
                    self.os.post(v, m::WAVE_REOPEN, 0, 0);
                    self.os.post(v, m::WAVE_TO_TOP, 0, 0);
                    self.reopen = false;
                }
            }
        }
    }

    /// Whether a run has data the viewer has yet to open.
    fn awaiting_viewer(&self) -> bool {
        self.sim_pid.is_some() && (!self.viewer_started || self.reopen)
    }

    /// Whether [`poll`](Self::poll) still has something to do. A viewer that talks to us can
    /// send a message at any time, so it has to be listened to for as long as it is open.
    pub fn needs_polling(&self) -> bool {
        !self.sim_finished
            || self.awaiting_viewer()
            || (self.viewer_ipc && (self.viewer_started || self.viewer_hwnd.is_some()))
    }

    fn tell_viewer_done(&mut self) {
        if let Some(v) = self.viewer_hwnd {
            self.os.post(v, m::WAVE_SIM_DONE, 0, 0);
        }
    }

    fn stop_simulator(&mut self) {
        if self.sim_pid.is_some() && !self.sim_finished {
            self.os.kill_simulator();
        }
        self.sim_pid = None;
        self.sim_finished = true;
    }

    fn on_message(&mut self, msg: u32, w: usize, l: isize) {
        match msg {
            m::SIM_STATUS if w == 0 && l != 0 => self.sim_hwnd = Some(l),
            m::SIM_STATUS => {
                if let Some(line) = self.status_text.push(w, l) {
                    if !line.trim().is_empty() {
                        self.status = line;
                    }
                }
            }
            m::SIM_CONSOLE => {
                if let Some(line) = self.console_text.push(w, l) {
                    self.console.push(line);
                }
            }
            m::WAVE_CHECK_IN => {
                self.viewer_hwnd = Some(w as Hwnd);
                if self.sim_finished {
                    self.tell_viewer_done();
                }
            }
            m::WAVE_FILE_ERROR => {
                self.status = "The waveform viewer could not open the file.".into()
            }
            m::WAVE_RERUN | m::WAVE_RERUN_2 => {
                if let Some(n) = self.netlist.clone() {
                    let _ = self.run(n);
                }
            }
            m::WAVE_ABORT => {
                self.stop_simulator();
                self.tell_viewer_done();
                self.status = "Simulation aborted.".into();
            }
            m::WAVE_EXITED => {
                self.viewer_hwnd = None;
                self.viewer_started = false;
                self.reopen = false;
            }
            // Pause and resume go on to the simulator; "clear data" is its wParam 0.
            m::SIM_CONTROL => {
                if let Some(s) = self.sim_hwnd {
                    self.os.post(s, m::SIM_CONTROL, w, 0);
                }
            }
            m::WAVE_CLEAR_DATA => {
                if let Some(s) = self.sim_hwnd {
                    self.os.post(s, m::SIM_CONTROL, 0, 0);
                }
            }
            _ => {}
        }
    }

    /// Close the viewer and stop the simulator. Called when the app exits.
    pub fn shutdown(&mut self) {
        if let Some(v) = self.viewer_hwnd {
            self.os.post(v, m::WAVE_CLOSE, 0, 0);
        }
        self.stop_simulator();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// A session wired to the real QSPICE at `simulator`.
pub fn open(simulator: &Path) -> Result<Session, String> {
    let dir = std::env::temp_dir().join("rc_lab_qspice");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    #[cfg(windows)]
    {
        let os = win::WinOs::new(simulator.to_path_buf())?;
        // The viewer's own messages (`-viewer`) are opt-in until they are known to work:
        // set RC_LAB_VIEWER_IPC=1. RC_LAB_QSPICE_LOG=<file> records what is sent and received.
        let ipc = std::env::var_os("RC_LAB_VIEWER_IPC").is_some_and(|v| v != "0");
        let log = std::env::var_os("RC_LAB_QSPICE_LOG").map(PathBuf::from);
        Ok(Session::new(Box::new(os), &dir)
            .with_viewer_ipc(ipc)
            .with_log(log))
    }
    #[cfg(not(windows))]
    {
        let _ = simulator;
        Err("QSPICE's waveform viewer is only available on Windows.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    #[derive(Default)]
    struct World {
        inbox: Vec<Msg>,
        posted: Vec<(Hwnd, u32, usize, isize)>,
        sim_args: Vec<Vec<String>>,
        netlists: Vec<String>,
        viewer_args: Vec<Vec<String>>,
        sim_running: bool,
        data: bool,
        /// How often the waveform file was looked at.
        checks: std::cell::Cell<u32>,
        killed: u32,
        viewer_killed: u32,
    }

    struct Fake(Rc<RefCell<World>>);

    impl Os for Fake {
        fn window(&self) -> Hwnd {
            1000
        }
        fn start_simulator(&mut self, args: &[String], netlist: &str) -> Result<u32, String> {
            let mut w = self.0.borrow_mut();
            w.sim_args.push(args.to_vec());
            w.netlists.push(netlist.to_string());
            w.sim_running = true;
            Ok(4242)
        }
        fn simulator_running(&mut self) -> bool {
            self.0.borrow().sim_running
        }
        fn kill_simulator(&mut self) {
            let mut w = self.0.borrow_mut();
            w.killed += 1;
            w.sim_running = false;
        }
        fn start_viewer(&mut self, args: &[String]) -> Result<(), String> {
            self.0.borrow_mut().viewer_args.push(args.to_vec());
            Ok(())
        }
        fn kill_viewer(&mut self) {
            self.0.borrow_mut().viewer_killed += 1;
        }
        fn post(&mut self, to: Hwnd, msg: u32, w: usize, l: isize) {
            self.0.borrow_mut().posted.push((to, msg, w, l));
        }
        fn waveform_ready(&self, _: &Path) -> bool {
            let w = self.0.borrow();
            w.checks.set(w.checks.get() + 1);
            w.data
        }
        fn remove(&mut self, _: &Path) {
            self.0.borrow_mut().data = false;
        }
        fn drain(&mut self) -> Vec<Msg> {
            std::mem::take(&mut self.0.borrow_mut().inbox)
        }
    }

    fn session() -> (Session, Rc<RefCell<World>>) {
        let world = Rc::new(RefCell::new(World::default()));
        let s = Session::new(Box::new(Fake(world.clone())), Path::new("/w"));
        (s, world)
    }

    fn plain_session() -> (Session, Rc<RefCell<World>>) {
        let world = Rc::new(RefCell::new(World::default()));
        let s = Session::new(Box::new(Fake(world.clone())), Path::new("/w")).with_viewer_ipc(false);
        (s, world)
    }

    #[test]
    fn plain_mode_opens_the_file_only_after_the_simulator_finishes() {
        let (mut s, w) = plain_session();
        s.run("n".into()).unwrap();
        w.borrow_mut().data = true;
        s.poll();
        assert!(w.borrow().viewer_args.is_empty(), "still simulating");
        w.borrow_mut().sim_running = false;
        s.poll();
        s.poll();
        // Built with `join`, so the separator is the platform's (`/w\rc_lab.qraw` on Windows).
        let waveform = Path::new("/w").join("rc_lab.qraw");
        assert_eq!(
            w.borrow().viewer_args,
            [vec![waveform.to_string_lossy().into_owned()]]
        );
    }

    #[test]
    fn plain_mode_closes_the_old_viewer_before_the_next_run() {
        let (mut s, w) = plain_session();
        s.run("one".into()).unwrap();
        w.borrow_mut().data = true;
        w.borrow_mut().sim_running = false;
        s.poll();
        s.run("two".into()).unwrap();
        assert_eq!(w.borrow().viewer_killed, 1);
        w.borrow_mut().data = true;
        w.borrow_mut().sim_running = false;
        s.poll();
        assert_eq!(w.borrow().viewer_args.len(), 2);
    }

    #[test]
    fn a_finished_run_is_left_alone_whether_or_not_it_made_a_waveform() {
        for data in [true, false] {
            let (mut s, w) = plain_session();
            assert!(!s.needs_polling());
            s.run("n".into()).unwrap();
            assert!(s.needs_polling());
            w.borrow_mut().data = data;
            w.borrow_mut().sim_running = false;
            s.poll();
            assert!(!s.needs_polling(), "data: {data}");
            let checks = w.borrow().checks.get();
            s.poll();
            assert_eq!(w.borrow().checks.get(), checks, "data: {data}");
        }
    }

    #[test]
    fn a_viewer_that_sends_messages_is_still_listened_to() {
        let (mut s, w) = session();
        s.run("n".into()).unwrap();
        w.borrow_mut().data = true;
        w.borrow_mut().sim_running = false;
        s.poll();
        assert!(s.needs_polling());
    }

    #[test]
    fn the_log_records_commands_and_messages() {
        let path = std::env::temp_dir().join(format!("rc_lab_log_{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let world = Rc::new(RefCell::new(World::default()));
        let mut s = Session::new(Box::new(Fake(world.clone())), Path::new("/w"))
            .with_log(Some(path.clone()));
        s.run("n".into()).unwrap();
        say(&world, m::SIM_STATUS, 0, 321);
        s.poll();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(text.contains("simulator: [\"-pipe\""), "{text}");
        assert!(
            text.contains("message 0x80ff wparam=0 lparam=321"),
            "{text}"
        );
    }

    fn say(world: &Rc<RefCell<World>>, msg: u32, w: usize, l: isize) {
        world.borrow_mut().inbox.push((msg, w, l));
    }

    #[test]
    fn the_simulator_command_line_is_the_one_in_the_appendix() {
        let a = simulator_args(Path::new("/w/x.qsch"), Path::new("/w/x.qraw"), 77);
        assert_eq!(
            a,
            [
                "-pipe",
                "-QUX",
                "-Op",
                "/w/x.qsch",
                "-r",
                "/w/x.qraw",
                "-hWnd=77"
            ]
        );
    }

    #[test]
    fn the_viewer_command_line_is_the_one_in_the_appendix() {
        let a = viewer_args(77, [1, 2, 3, 4], Path::new("/w/x.qraw"), 9);
        assert_eq!(
            a,
            [
                "-viewer",
                "77",
                "1,2,3,4",
                "/w/x.qraw",
                "-simProcessID",
                "9"
            ]
        );
    }

    #[test]
    fn the_viewer_lives_beside_the_simulator() {
        let v = viewer_exe(Path::new("C:/Program Files/QSPICE/QSPICE64.exe"));
        assert_eq!(v, Path::new("C:/Program Files/QSPICE/QUX.exe"));
    }

    #[test]
    fn run_pipes_the_netlist_to_a_simulator_that_reports_to_our_window() {
        let (mut s, w) = session();
        s.run("* deck\n.end\n".into()).unwrap();
        let w = w.borrow();
        assert_eq!(w.netlists, ["* deck\n.end\n"]);
        assert!(w.sim_args[0].contains(&"-hWnd=1000".to_string()));
        assert!(w.viewer_args.is_empty(), "no viewer until there is data");
    }

    #[test]
    fn the_viewer_opens_once_when_data_appears() {
        let (mut s, w) = session();
        s.run("n".into()).unwrap();
        s.poll();
        assert!(w.borrow().viewer_args.is_empty());
        w.borrow_mut().data = true;
        s.poll();
        s.poll();
        let w = w.borrow();
        assert_eq!(w.viewer_args.len(), 1);
        assert_eq!(w.viewer_args[0][..2], ["-viewer", "1000"]);
        assert_eq!(w.viewer_args[0][4..], ["-simProcessID", "4242"]);
    }

    #[test]
    fn the_viewer_is_told_when_the_simulation_ends() {
        let (mut s, w) = session();
        s.run("n".into()).unwrap();
        w.borrow_mut().data = true;
        s.poll();
        say(&w, m::WAVE_CHECK_IN, 555, 0);
        s.poll();
        assert!(!w.borrow().posted.iter().any(|p| p.1 == m::WAVE_SIM_DONE));
        w.borrow_mut().sim_running = false;
        s.poll();
        assert!(w.borrow().posted.contains(&(555, m::WAVE_SIM_DONE, 0, 0)));
        assert_eq!(s.status(), "Simulation finished.");
    }

    #[test]
    fn a_viewer_that_checks_in_after_the_end_is_still_told() {
        let (mut s, w) = session();
        s.run("n".into()).unwrap();
        w.borrow_mut().data = true;
        w.borrow_mut().sim_running = false;
        s.poll();
        say(&w, m::WAVE_CHECK_IN, 555, 0);
        s.poll();
        assert!(w.borrow().posted.contains(&(555, m::WAVE_SIM_DONE, 0, 0)));
    }

    #[test]
    fn running_again_reuses_the_open_viewer() {
        let (mut s, w) = session();
        s.run("one".into()).unwrap();
        w.borrow_mut().data = true;
        s.poll();
        say(&w, m::WAVE_CHECK_IN, 555, 0);
        s.poll();
        s.run("two".into()).unwrap();
        assert!(w.borrow().posted.contains(&(555, m::WAVE_INVALID, 0, 0)));
        assert_eq!(
            w.borrow().killed,
            1,
            "the first simulator was still running"
        );
        w.borrow_mut().data = true;
        s.poll();
        let w = w.borrow();
        assert_eq!(w.viewer_args.len(), 1, "no second viewer");
        assert!(w.posted.contains(&(555, m::WAVE_REOPEN, 0, 0)));
        assert_eq!(w.netlists, ["one", "two"]);
    }

    #[test]
    fn a_closed_viewer_is_launched_again_for_the_next_run() {
        let (mut s, w) = session();
        s.run("one".into()).unwrap();
        w.borrow_mut().data = true;
        s.poll();
        say(&w, m::WAVE_CHECK_IN, 555, 0);
        say(&w, m::WAVE_EXITED, 1, 2);
        s.poll();
        s.run("two".into()).unwrap();
        w.borrow_mut().data = true;
        s.poll();
        assert_eq!(w.borrow().viewer_args.len(), 2);
    }

    #[test]
    fn rerun_in_the_viewer_runs_the_last_netlist_again() {
        let (mut s, w) = session();
        s.run("deck".into()).unwrap();
        say(&w, m::WAVE_RERUN, 0, 0);
        s.poll();
        assert_eq!(w.borrow().netlists, ["deck", "deck"]);
    }

    #[test]
    fn abort_stops_the_simulator() {
        let (mut s, w) = session();
        s.run("deck".into()).unwrap();
        say(&w, m::WAVE_ABORT, 0, 0);
        s.poll();
        assert_eq!(w.borrow().killed, 1);
        assert_eq!(s.status(), "Simulation aborted.");
    }

    #[test]
    fn pause_and_resume_are_passed_to_the_simulator_window() {
        let (mut s, w) = session();
        s.run("deck".into()).unwrap();
        say(&w, m::SIM_STATUS, 0, 321); // simulator checks in
        say(&w, m::SIM_CONTROL, 1, 0);
        say(&w, m::SIM_CONTROL, 2, 0);
        s.poll();
        let w = w.borrow();
        assert!(w.posted.contains(&(321, m::SIM_CONTROL, 1, 0)));
        assert!(w.posted.contains(&(321, m::SIM_CONTROL, 2, 0)));
    }

    #[test]
    fn console_text_is_collected_two_characters_at_a_time() {
        let (mut s, w) = session();
        s.run("deck".into()).unwrap();
        for pair in [('H', 'i'), ('!', '\0')] {
            say(&w, m::SIM_CONSOLE, pair.0 as usize, pair.1 as isize);
        }
        say(&w, m::SIM_CONSOLE, 0, 0);
        s.poll();
        assert_eq!(s.console(), ["Hi!"]);
    }

    #[test]
    fn status_bar_text_becomes_the_status() {
        let (mut s, w) = session();
        s.run("deck".into()).unwrap();
        say(&w, m::SIM_STATUS, 'O' as usize, 'K' as isize);
        say(&w, m::SIM_STATUS, 0, 0);
        s.poll();
        assert_eq!(s.status(), "OK");
    }

    #[test]
    fn a_simulator_that_leaves_no_waveform_is_reported_with_its_last_words() {
        let (mut s, w) = session();
        s.run("deck".into()).unwrap();
        for c in "bad".chars() {
            say(&w, m::SIM_CONSOLE, c as usize, 0);
        }
        say(&w, m::SIM_CONSOLE, 0, 0);
        w.borrow_mut().sim_running = false;
        s.poll();
        assert_eq!(s.status(), "QSPICE produced no waveform. Last output: bad");
    }

    #[test]
    fn shutdown_closes_the_viewer_and_the_simulator() {
        let (mut s, w) = session();
        s.run("deck".into()).unwrap();
        say(&w, m::WAVE_CHECK_IN, 555, 0);
        s.poll();
        s.shutdown();
        assert!(w.borrow().posted.contains(&(555, m::WAVE_CLOSE, 0, 0)));
        assert_eq!(w.borrow().killed, 1);
    }
}
