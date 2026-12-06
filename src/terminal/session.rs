use crate::core::logging;
use alacritty_terminal::Term;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config as TermConfig, TermMode};
use alacritty_terminal::tty::{self, Options as PtyOptions, Shell as PtyShell};
use alacritty_terminal::vte::ansi::{ClearMode, Handler, Processor};
use std::borrow::Cow;
use std::collections::HashMap;
use std::future::poll_fn;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::task::{Poll, Waker};

const DEFAULT_ROWS: u16 = 24;
const DEFAULT_COLS: u16 = 80;
const DEFAULT_CELL_W: u16 = 8;
const DEFAULT_CELL_H: u16 = 16;

#[derive(Default)]
struct WakeState {
    pending: bool,
    waker: Option<Waker>,
}

/// 轻量级跨线程事件唤醒器，用于后台 PTY EventLoop 按需唤醒 UI 异步消费任务
#[derive(Clone, Default)]
pub struct TerminalNotifier {
    state: Arc<Mutex<WakeState>>,
}

impl TerminalNotifier {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn notify(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.pending = true;
        if let Some(waker) = guard.waker.take() {
            waker.wake();
        }
    }

    pub async fn wait(&self) {
        poll_fn(|cx| {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if guard.pending {
                guard.pending = false;
                Poll::Ready(())
            } else {
                guard.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        })
        .await;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    Pwsh,
    PowerShell,
    Cmd,
    Bash,
    Zsh,
    Fish,
}

impl ShellKind {
    pub fn from_config(name: &str) -> Self {
        match name.to_lowercase().as_str() {
            "pwsh" => Self::Pwsh,
            "powershell" => Self::PowerShell,
            "cmd" => Self::Cmd,
            "bash" | "sh" => Self::Bash,
            "zsh" => Self::Zsh,
            "fish" => Self::Fish,
            _ => Self::Pwsh,
        }
    }

    pub fn short_name(self) -> &'static str {
        match self {
            Self::Pwsh => "pwsh",
            Self::PowerShell => "powershell",
            Self::Cmd => "cmd",
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Fish => "fish",
        }
    }

    pub fn executable(self) -> &'static str {
        #[cfg(target_os = "windows")]
        {
            match self {
                Self::Pwsh => "pwsh.exe",
                Self::PowerShell => "powershell.exe",
                Self::Cmd => "cmd.exe",
                Self::Bash => "bash.exe",
                Self::Zsh => "zsh.exe",
                Self::Fish => "fish.exe",
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            match self {
                Self::Pwsh => "pwsh",
                Self::PowerShell => "pwsh",
                Self::Cmd => "sh",
                Self::Bash => "bash",
                Self::Zsh => "zsh",
                Self::Fish => "fish",
            }
        }
    }
}

/// 纯文件系统 PATH 查找，避免在 UI 线程同步拉起子进程检测可执行文件
pub fn find_executable_in_path(bin: &str) -> bool {
    let bin_path = Path::new(bin);
    if bin_path.is_absolute() || bin_path.components().count() > 1 {
        return bin_path.is_file();
    }
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    #[cfg(target_os = "windows")]
    let exts: Vec<String> = if bin_path.extension().is_some() {
        vec![String::new()]
    } else {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_string())
            .split(';')
            .map(str::to_string)
            .collect()
    };

    for dir in std::env::split_paths(&path_var) {
        #[cfg(target_os = "windows")]
        {
            for ext in &exts {
                let candidate = if ext.is_empty() {
                    dir.join(bin)
                } else {
                    dir.join(format!("{}{}", bin, ext))
                };
                if candidate.is_file() {
                    return true;
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            if dir.join(bin).is_file() {
                return true;
            }
        }
    }
    false
}

pub fn resolve_available_shell(requested: &str) -> ShellKind {
    let preferred = ShellKind::from_config(requested);
    #[cfg(target_os = "windows")]
    {
        match preferred {
            ShellKind::Pwsh => {
                if find_executable_in_path("pwsh.exe") {
                    ShellKind::Pwsh
                } else if find_executable_in_path("powershell.exe") {
                    ShellKind::PowerShell
                } else {
                    ShellKind::Cmd
                }
            }
            ShellKind::PowerShell => {
                if find_executable_in_path("powershell.exe") {
                    ShellKind::PowerShell
                } else {
                    ShellKind::Cmd
                }
            }
            ShellKind::Bash => {
                if find_executable_in_path("bash.exe") {
                    ShellKind::Bash
                } else {
                    ShellKind::Cmd
                }
            }
            ShellKind::Zsh => {
                if find_executable_in_path("zsh.exe") {
                    ShellKind::Zsh
                } else {
                    ShellKind::Cmd
                }
            }
            ShellKind::Fish => {
                if find_executable_in_path("fish.exe") {
                    ShellKind::Fish
                } else {
                    ShellKind::Cmd
                }
            }
            ShellKind::Cmd => ShellKind::Cmd,
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        match preferred {
            ShellKind::Pwsh if find_executable_in_path("pwsh") => ShellKind::Pwsh,
            ShellKind::Zsh if find_executable_in_path("zsh") => ShellKind::Zsh,
            ShellKind::Fish if find_executable_in_path("fish") => ShellKind::Fish,
            ShellKind::Bash if find_executable_in_path("bash") => ShellKind::Bash,
            _ if find_executable_in_path("zsh") => ShellKind::Zsh,
            _ => ShellKind::Bash,
        }
    }
}

pub fn quote_path_for_shell(shell: ShellKind, dir: &Path) -> String {
    let raw = dir.to_string_lossy();
    match shell {
        ShellKind::Pwsh | ShellKind::PowerShell => {
            format!("'{}'", raw.replace('\'', "''"))
        }
        ShellKind::Cmd => {
            format!("\"{}\"", raw.replace('"', ""))
        }
        ShellKind::Bash | ShellKind::Zsh | ShellKind::Fish => {
            format!("'{}'", raw.replace('\'', "'\\''"))
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PtyDimensions {
    pub columns: usize,
    pub screen_lines: usize,
}

impl PtyDimensions {
    pub fn new(columns: usize, screen_lines: usize) -> Self {
        Self {
            columns,
            screen_lines,
        }
    }
}

impl Dimensions for PtyDimensions {
    fn total_lines(&self) -> usize {
        self.screen_lines
    }

    fn screen_lines(&self) -> usize {
        self.screen_lines
    }

    fn columns(&self) -> usize {
        self.columns
    }
}

#[derive(Debug)]
enum TermBackendEvent {
    Wakeup,
    Title(String),
    Exited,
}

#[derive(Clone)]
pub struct TermEventProxy {
    tx: Sender<TermBackendEvent>,
    notifier: Option<TerminalNotifier>,
    pty_sender: Arc<OnceLock<EventLoopSender>>,
}

impl TermEventProxy {
    fn new(tx: Sender<TermBackendEvent>, notifier: Option<TerminalNotifier>) -> Self {
        Self {
            tx,
            notifier,
            pty_sender: Arc::new(OnceLock::new()),
        }
    }

    fn notify_ui(&self) {
        if let Some(ref notif) = self.notifier {
            notif.notify();
        }
    }
}

impl EventListener for TermEventProxy {
    fn send_event(&self, event: Event) {
        match event {
            Event::Wakeup => {
                let _ = self.tx.send(TermBackendEvent::Wakeup);
                self.notify_ui();
            }
            Event::PtyWrite(text) => {
                if let Some(sender) = self.pty_sender.get() {
                    let _ = sender.send(Msg::Input(Cow::Owned(text.into_bytes())));
                }
            }
            Event::Title(title) => {
                let _ = self.tx.send(TermBackendEvent::Title(title));
                self.notify_ui();
            }
            Event::Exit | Event::ChildExit(_) => {
                let _ = self.tx.send(TermBackendEvent::Exited);
                self.notify_ui();
            }
            _ => {}
        }
    }
}

pub struct SystemTerminal {
    pub id: usize,
    pub title: String,
    pub shell: ShellKind,
    pub current_dir: PathBuf,
    pub exited: bool,
    term: Arc<FairMutex<Term<TermEventProxy>>>,
    pty_sender: Option<EventLoopSender>,
    event_rx: Option<Receiver<TermBackendEvent>>,
    offline_processor: Option<Processor>,
    notifier: Option<TerminalNotifier>,
    rows: u16,
    cols: u16,
    cell_width: u16,
    cell_height: u16,
    offline: bool,
}

impl SystemTerminal {
    pub fn new(
        id: usize,
        title: &str,
        current_dir: PathBuf,
        shell_name: &str,
        notifier: Option<TerminalNotifier>,
    ) -> Self {
        let shell = resolve_available_shell(shell_name);
        let (tx, rx) = channel();
        let proxy = TermEventProxy::new(tx, notifier.clone());
        let dims = PtyDimensions::new(DEFAULT_COLS as usize, DEFAULT_ROWS as usize);
        let term = Arc::new(FairMutex::new(Term::new(
            TermConfig::default(),
            &dims,
            proxy,
        )));

        let mut instance = Self {
            id,
            title: title.to_string(),
            shell,
            current_dir,
            exited: false,
            term,
            pty_sender: None,
            event_rx: Some(rx),
            offline_processor: None,
            notifier,
            rows: DEFAULT_ROWS,
            cols: DEFAULT_COLS,
            cell_width: DEFAULT_CELL_W,
            cell_height: DEFAULT_CELL_H,
            offline: false,
        };
        instance.start_session();
        instance
    }

    pub fn new_offline(id: usize, title: &str, current_dir: PathBuf, shell: ShellKind) -> Self {
        let (tx, rx) = channel();
        let proxy = TermEventProxy::new(tx, None);
        let dims = PtyDimensions::new(DEFAULT_COLS as usize, DEFAULT_ROWS as usize);
        let term = Arc::new(FairMutex::new(Term::new(
            TermConfig::default(),
            &dims,
            proxy,
        )));

        Self {
            id,
            title: title.to_string(),
            shell,
            current_dir,
            exited: false,
            term,
            pty_sender: None,
            event_rx: Some(rx),
            offline_processor: Some(
                Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new(),
            ),
            notifier: None,
            rows: DEFAULT_ROWS,
            cols: DEFAULT_COLS,
            cell_width: DEFAULT_CELL_W,
            cell_height: DEFAULT_CELL_H,
            offline: true,
        }
    }

    fn start_session(&mut self) {
        self.kill_session();
        self.exited = false;

        let (tx, rx) = channel();
        let proxy = TermEventProxy::new(tx, self.notifier.clone());
        let dims = PtyDimensions::new(self.cols as usize, self.rows as usize);
        let term = Arc::new(FairMutex::new(Term::new(
            TermConfig::default(),
            &dims,
            proxy.clone(),
        )));
        self.term = term.clone();
        self.event_rx = Some(rx);

        if self.offline {
            self.offline_processor =
                Some(Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new());
            return;
        }

        let args = match self.shell {
            ShellKind::Pwsh | ShellKind::PowerShell => vec!["-NoLogo".to_string()],
            ShellKind::Bash | ShellKind::Zsh => {
                #[cfg(not(target_os = "windows"))]
                {
                    vec!["-i".to_string()]
                }
                #[cfg(target_os = "windows")]
                {
                    Vec::new()
                }
            }
            ShellKind::Cmd | ShellKind::Fish => Vec::new(),
        };

        let mut env = HashMap::new();
        env.insert("TERM".to_string(), "xterm-256color".to_string());
        env.insert("COLORTERM".to_string(), "truecolor".to_string());

        let options = PtyOptions {
            shell: Some(PtyShell::new(self.shell.executable().to_string(), args)),
            working_directory: self.current_dir.is_dir().then(|| self.current_dir.clone()),
            drain_on_exit: false,
            env,
            #[cfg(target_os = "windows")]
            escape_args: false,
        };

        let window_size = WindowSize {
            num_lines: self.rows,
            num_cols: self.cols,
            cell_width: self.cell_width,
            cell_height: self.cell_height,
        };

        let pty = match tty::new(&options, window_size, self.id as u64) {
            Ok(pty) => pty,
            Err(err) => {
                let msg = format!(
                    "\r\n\x1b[31m[Failed to launch {}: {}]\x1b[0m\r\n",
                    self.shell.executable(),
                    err
                );
                logging::error("terminal", &format!("alacritty tty::new failed: {}", err));
                let mut proc = Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new();
                let mut t = self.term.lock();
                proc.advance(&mut *t, msg.as_bytes());
                self.exited = true;
                return;
            }
        };

        match EventLoop::new(term, proxy.clone(), pty, false, false) {
            Ok(event_loop) => {
                let sender = event_loop.channel();
                let _ = proxy.pty_sender.set(sender.clone());
                let _ = event_loop.spawn();
                self.pty_sender = Some(sender);
            }
            Err(err) => {
                let msg = format!("\r\n\x1b[31m[PTY event loop error: {}]\x1b[0m\r\n", err);
                logging::error("terminal", &format!("EventLoop::new failed: {}", err));
                let mut proc = Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new();
                let mut t = self.term.lock();
                proc.advance(&mut *t, msg.as_bytes());
                self.exited = true;
            }
        }
    }

    fn kill_session(&mut self) {
        if let Some(sender) = self.pty_sender.take() {
            let _ = sender.send(Msg::Shutdown);
        }
        self.event_rx = None;
    }

    pub fn reload_session(&mut self, default_dir: Option<PathBuf>, shell_name: &str) {
        if let Some(dir) = default_dir
            && dir.is_dir()
        {
            self.current_dir = dir;
        }
        self.shell = resolve_available_shell(shell_name);
        self.start_session();
    }

    pub fn set_working_dir(&mut self, dir: PathBuf) {
        if dir.is_dir() {
            self.current_dir = dir;
        }
    }

    pub fn process_bytes(&mut self, bytes: &[u8]) {
        let processor = self.offline_processor.get_or_insert_with(Processor::new);
        let mut t = self.term.lock();
        processor.advance(&mut *t, bytes);
    }

    pub fn poll_output(&mut self) -> bool {
        let mut updated = false;
        let mut exited = false;
        let mut new_title: Option<String> = None;

        if let Some(ref rx) = self.event_rx {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    TermBackendEvent::Wakeup => {
                        updated = true;
                    }
                    TermBackendEvent::Title(title) => {
                        let trimmed = title.trim();
                        if !trimmed.is_empty() {
                            new_title = Some(trimmed.to_string());
                        }
                        updated = true;
                    }
                    TermBackendEvent::Exited => {
                        exited = true;
                        updated = true;
                    }
                }
            }
        }

        if let Some(t) = new_title {
            self.title = t;
        }
        if exited && !self.exited {
            self.exited = true;
            let mut proc = Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new();
            let mut term = self.term.lock();
            proc.advance(&mut *term, b"\r\n\x1b[90m[Process exited]\x1b[0m\r\n");
        }
        updated
    }

    pub fn write_bytes(&mut self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        {
            let mut term = self.term.lock();
            if term.grid().display_offset() > 0 {
                term.scroll_display(Scroll::Bottom);
            }
            term.selection = None;
        }
        if let Some(ref sender) = self.pty_sender
            && let Err(err) = sender.send(Msg::Input(Cow::Owned(data.to_vec())))
        {
            logging::warn("terminal", &format!("pty send failed: {}", err));
        }
    }

    pub fn resize(&mut self, rows: u16, cols: u16, cell_width: u16, cell_height: u16) -> bool {
        let rows = rows.max(2);
        let cols = cols.max(10);
        let cell_width = cell_width.max(4);
        let cell_height = cell_height.max(8);

        if self.rows == rows
            && self.cols == cols
            && self.cell_width == cell_width
            && self.cell_height == cell_height
        {
            return false;
        }

        self.rows = rows;
        self.cols = cols;
        self.cell_width = cell_width;
        self.cell_height = cell_height;

        let dims = PtyDimensions::new(cols as usize, rows as usize);
        {
            let mut term = self.term.lock();
            term.resize(dims);
        }

        if let Some(ref sender) = self.pty_sender {
            let _ = sender.send(Msg::Resize(WindowSize {
                num_lines: rows,
                num_cols: cols,
                cell_width,
                cell_height,
            }));
        }
        true
    }

    pub fn term(&self) -> &Arc<FairMutex<Term<TermEventProxy>>> {
        &self.term
    }

    pub fn size(&self) -> (u16, u16) {
        (self.rows, self.cols)
    }

    pub fn application_cursor(&self) -> bool {
        self.term.lock().mode().contains(TermMode::APP_CURSOR)
    }

    pub fn bracketed_paste(&self) -> bool {
        self.term.lock().mode().contains(TermMode::BRACKETED_PASTE)
    }

    pub fn scrollback_offset(&self) -> usize {
        self.term.lock().grid().display_offset()
    }

    pub fn scroll_up(&mut self, lines: usize) {
        self.term.lock().scroll_display(Scroll::Delta(lines as i32));
    }

    pub fn scroll_down(&mut self, lines: usize) {
        self.term
            .lock()
            .scroll_display(Scroll::Delta(-(lines as i32)));
    }

    pub fn scroll_to_bottom(&mut self) {
        self.term.lock().scroll_display(Scroll::Bottom);
    }

    pub fn clear(&mut self) {
        {
            let mut term = self.term.lock();
            term.selection = None;
            term.clear_screen(ClearMode::All);
            term.clear_screen(ClearMode::Saved);
            term.scroll_display(Scroll::Bottom);
        }
        if !self.offline && !self.exited {
            self.write_bytes(b"\x0c");
        }
    }

    pub fn interrupt(&mut self) {
        self.write_bytes(b"\x03");
    }

    pub fn clear_selection(&mut self) {
        self.term.lock().selection = None;
    }

    pub fn start_selection(
        &mut self,
        viewport_row: usize,
        col: usize,
        side: Side,
        ty: SelectionType,
    ) {
        let mut term = self.term.lock();
        let display_offset = term.grid().display_offset() as i32;
        let line = Line(viewport_row as i32 - display_offset);
        let point = Point::new(line, Column(col));
        term.selection = Some(Selection::new(ty, point, side));
    }

    pub fn update_selection(&mut self, viewport_row: usize, col: usize, side: Side) {
        let mut term = self.term.lock();
        let display_offset = term.grid().display_offset() as i32;
        let line = Line(viewport_row as i32 - display_offset);
        let point = Point::new(line, Column(col));
        if let Some(ref mut sel) = term.selection {
            sel.update(point, side);
        }
    }

    pub fn selected_text(&self) -> Option<String> {
        let term = self.term.lock();
        term.selection_to_string().filter(|s| !s.is_empty())
    }

    pub fn open_external(&self) -> Result<(), String> {
        let dir = if self.current_dir.is_dir() {
            self.current_dir.clone()
        } else {
            PathBuf::from(".")
        };

        #[cfg(target_os = "windows")]
        {
            match Command::new("wt.exe")
                .arg("-d")
                .arg(&dir)
                .arg(self.shell.executable())
                .spawn()
            {
                Ok(_) => Ok(()),
                Err(wt_err) => Command::new("cmd.exe")
                    .args(["/c", "start", self.shell.executable()])
                    .current_dir(&dir)
                    .spawn()
                    .map(|_| ())
                    .map_err(|cmd_err| {
                        format!("wt.exe failed ({}); cmd.exe failed ({})", wt_err, cmd_err)
                    }),
            }
        }
        #[cfg(target_os = "macos")]
        {
            Command::new("open")
                .args(["-a", "Terminal"])
                .arg(&dir)
                .spawn()
                .map(|_| ())
                .map_err(|err| format!("failed to launch Terminal.app: {}", err))
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            const LINUX_TERMINALS: &[&str] = &[
                "x-terminal-emulator",
                "gnome-terminal",
                "konsole",
                "alacritty",
                "kitty",
                "xterm",
            ];
            for bin in LINUX_TERMINALS {
                if find_executable_in_path(bin) {
                    return Command::new(bin)
                        .current_dir(&dir)
                        .spawn()
                        .map(|_| ())
                        .map_err(|err| format!("failed to launch {}: {}", bin, err));
                }
            }
            Err("No supported external terminal emulator found in PATH".to_string())
        }
    }
}

impl Drop for SystemTerminal {
    fn drop(&mut self) {
        self.kill_session();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_alacritty_offline_grid_selection_and_scrollback() {
        let mut term =
            SystemTerminal::new_offline(1, "pwsh 1", PathBuf::from("."), ShellKind::Pwsh);
        assert_eq!(term.id, 1);
        assert_eq!(term.size(), (24, 80));

        term.process_bytes(b"\x1b[32mhello\x1b[0m world\r\nsecond line");
        {
            let t = term.term().lock();
            assert_eq!(t.grid()[Line(0)][Column(0)].c, 'h');
            assert_eq!(t.grid()[Line(1)][Column(0)].c, 's');
        }

        term.start_selection(0, 1, Side::Left, SelectionType::Semantic);
        assert_eq!(term.selected_text().as_deref(), Some("hello"));

        term.start_selection(0, 6, Side::Left, SelectionType::Simple);
        term.update_selection(1, 5, Side::Right);
        assert_eq!(term.selected_text().as_deref(), Some("world\nsecond"));

        for i in 0..40 {
            term.process_bytes(format!("\r\nline {}", i).as_bytes());
        }
        term.scroll_up(5);
        assert!(term.scrollback_offset() > 0);
        term.scroll_to_bottom();
        assert_eq!(term.scrollback_offset(), 0);

        term.clear();
        assert!(term.selected_text().is_none());
        assert_eq!(term.term().lock().grid()[Line(0)][Column(0)].c, ' ');
    }

    #[test]
    fn test_quote_path_for_shell_escaping() {
        assert_eq!(
            quote_path_for_shell(ShellKind::Pwsh, Path::new("C:\\a'b\\$c")),
            "'C:\\a''b\\$c'"
        );
        assert_eq!(
            quote_path_for_shell(ShellKind::Bash, Path::new("/tmp/a'b")),
            "'/tmp/a'\\''b'"
        );
        assert_eq!(
            quote_path_for_shell(ShellKind::Cmd, Path::new("C:\\a\"b")),
            "\"C:\\ab\""
        );
    }

    #[test]
    fn test_terminal_notifier_signal() {
        let notifier = TerminalNotifier::new();
        notifier.notify();
        let mut guard = notifier.state.lock().unwrap();
        assert!(guard.pending);
        guard.pending = false;
    }

    #[test]
    #[ignore = "spawns real OS shell via PTY; run manually to verify live ConPTY/PTY"]
    fn test_live_pty_echo_smoke() {
        let dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        #[cfg(target_os = "windows")]
        let shell_name = "cmd";
        #[cfg(not(target_os = "windows"))]
        let shell_name = "bash";

        let mut term = SystemTerminal::new(99, "smoke", dir, shell_name, None);
        assert!(!term.exited, "PTY failed to start");
        term.write_bytes(b"echo BMVP_PTY_OK\r");

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut found = false;
        while std::time::Instant::now() < deadline {
            term.poll_output();
            let guard = term.term().lock();
            let content = guard.renderable_content();
            let mut text = String::new();
            for cell in content.display_iter {
                text.push(cell.c);
            }
            if text.contains("BMVP_PTY_OK") {
                found = true;
                break;
            }
            drop(guard);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(found, "Did not observe echoed marker in live PTY grid");
    }
}
