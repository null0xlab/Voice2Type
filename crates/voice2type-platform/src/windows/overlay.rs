use std::cell::RefCell;
use std::ffi::{CString, c_void};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::{JoinHandle, spawn};
use std::time::{Duration, Instant};

use egui::{Context, Pos2, RawInput, Rect, Vec2};
use glow::HasContext;
use voice2type_core::position::{WorkArea, clamp_center};
use voice2type_ui::overlay::{
    OverlayAction, OverlayLayout, OverlayModel, compute_layout, paint_overlay,
};
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HBRUSH,
    HDC, HGDIOBJ, ReleaseDC, SelectObject,
};
use windows::Win32::Graphics::OpenGL::{
    ChoosePixelFormat, PFD_DOUBLEBUFFER, PFD_DRAW_TO_WINDOW, PFD_SUPPORT_OPENGL, PFD_TYPE_RGBA,
    PIXELFORMATDESCRIPTOR, SetPixelFormat, wglCreateContext, wglDeleteContext, wglGetProcAddress,
    wglMakeCurrent,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, SetCapture, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWL_EXSTYLE, GetCursorPos,
    GetWindowLongPtrW, GetWindowRect, HTCAPTION, HWND_TOPMOST, IDC_ARROW, LoadCursorW,
    MA_NOACTIVATE, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SendMessageW, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, TranslateMessage, ULW_ALPHA, UnregisterClassW, UpdateLayeredWindow,
    WINDOW_EX_STYLE, WM_CAPTURECHANGED, WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOVE, WM_NCHITTEST, WM_NCLBUTTONDOWN,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WNDCLASSW, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCSTR, PCWSTR, w};

const OVERLAY_CLASS: PCWSTR = w!("Voice2TypeOverlayHost");
const GL_CLASS: PCWSTR = w!("Voice2TypeOverlayGL");
const OVERLAY_WINDOW_TITLE: PCWSTR = w!("Voice2Type");
const DRAG_THRESHOLD_LOGICAL_PX: f32 = 4.0;
const ANIMATION_FRAME_MS: u64 = 50;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayPlacement {
    pub mic_center_px: (f32, f32),
    pub ppp: f32,
    pub work_area: WorkArea,
}

impl OverlayPlacement {
    pub fn from_monitor(center_logical: (f32, f32), ppp: f32, work_area: WorkArea) -> Self {
        let scale = if ppp.is_finite() && ppp > 0.25 {
            ppp
        } else {
            1.0
        };
        Self {
            mic_center_px: (center_logical.0 * scale, center_logical.1 * scale),
            ppp: scale,
            work_area,
        }
    }
}

#[derive(Debug)]
pub enum OverlayCommand {
    Update(Box<OverlayModel>),
    SetPlacement(OverlayPlacement),
    Shutdown,
}

#[derive(Clone, Debug, PartialEq)]
pub enum OverlayEvent {
    LeftClick,
    DragCommitted { mic_center_px: (f32, f32) },
    MenuToggled(bool),
    SelectLanguage(String),
    PauseResume,
    HideMic,
    OpenSettings,
    Quit,
    RenderError(String),
}

pub struct OverlayHandle {
    tx: Sender<OverlayCommand>,
    join: Option<JoinHandle<()>>,
}

impl OverlayHandle {
    pub fn update(&self, model: OverlayModel) {
        let _ = self.tx.send(OverlayCommand::Update(Box::new(model)));
    }

    pub fn set_placement(&self, placement: OverlayPlacement) {
        let _ = self.tx.send(OverlayCommand::SetPlacement(placement));
    }

    pub fn shutdown(mut self) {
        let _ = self.tx.send(OverlayCommand::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for OverlayHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(OverlayCommand::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub fn spawn_overlay(
    placement: OverlayPlacement,
    model: OverlayModel,
    events: Sender<OverlayEvent>,
) -> Result<OverlayHandle, String> {
    let (tx, rx) = channel();
    let (ready_tx, ready_rx) = channel::<Result<(), String>>();
    let join = spawn(move || match Host::create(placement, model, events, rx) {
        Ok(host) => {
            HOST.with(|cell| {
                *cell.borrow_mut() = Some(Box::new(host));
            });
            let _ = ready_tx.send(Ok(()));
            run_host_loop();
            let host = HOST.with(|cell| cell.borrow_mut().take());
            if let Some(mut host) = host {
                host.shutdown_graphics();
            }
        }
        Err(error) => {
            let _ = ready_tx.send(Err(error));
        }
    });
    match ready_rx.recv() {
        Ok(Ok(())) => Ok(OverlayHandle {
            tx,
            join: Some(join),
        }),
        Ok(Err(error)) => {
            let _ = join.join();
            Err(error)
        }
        Err(_) => {
            let _ = join.join();
            Err("overlay host thread stopped before it was ready".to_string())
        }
    }
}

thread_local! {
    static HOST: RefCell<Option<Box<Host>>> = const { RefCell::new(None) };
}

unsafe extern "system" fn overlay_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let mut start_move = None;
    let handled = HOST.with(|cell| {
        let mut borrow = cell.try_borrow_mut().ok()?;
        let host = borrow.as_mut()?;
        if host.hwnd != hwnd {
            return None;
        }
        let handled = host.on_message(msg, wparam, lparam);
        if host.pending_native_move {
            host.pending_native_move = false;
            start_move = Some(host.hwnd);
        }
        handled
    });
    if let Some(window) = start_move {
        begin_native_move(window);
    }
    match handled {
        Some(result) => result,
        None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn pump_thread_messages() {
    let mut msg = MSG::default();
    loop {
        let has_message = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool();
        if !has_message {
            break;
        }
        if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
            break;
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn run_host_loop() {
    loop {
        pump_thread_messages();
        let outcome = HOST.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let Some(host) = borrow.as_mut() else {
                return HostStep::Exit;
            };
            host.step()
        });
        if outcome == HostStep::Exit {
            break;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HostStep {
    Continue,
    Exit,
}

struct GlTargets {
    fbo: glow::Framebuffer,
    color: glow::Texture,
    depth: glow::Renderbuffer,
    width: u32,
    height: u32,
    dib_dc: HDC,
    dib_bitmap: windows::Win32::Graphics::Gdi::HBITMAP,
    dib_old: HGDIOBJ,
    dib_bits: *mut c_void,
}

struct DragState {
    start_cursor: (i32, i32),
    start_center_px: (f32, f32),
    dragging: bool,
    button_down_seen: bool,
}

struct Host {
    hwnd: HWND,
    gl_hwnd: HWND,
    gl_dc: HDC,
    gl_rc: windows::Win32::Graphics::OpenGL::HGLRC,
    gl: Arc<glow::Context>,
    painter: egui_glow::Painter,
    ctx: Context,
    model: OverlayModel,
    placement: OverlayPlacement,
    layout: OverlayLayout,
    events: Sender<OverlayEvent>,
    command_rx: Receiver<OverlayCommand>,
    dirty: bool,
    shown: bool,
    targets: Option<GlTargets>,
    drag: Option<DragState>,
    pending_native_move: bool,
    last_render: Instant,
    menu_button_was_down: bool,
    escape_was_down: bool,
    time_origin: Instant,
    dpi_scale_dirty: bool,
    transparent: bool,
    scratch: Vec<u8>,
}

impl Host {
    fn create(
        placement: OverlayPlacement,
        model: OverlayModel,
        events: Sender<OverlayEvent>,
        rx: Receiver<OverlayCommand>,
    ) -> Result<Self, String> {
        let _ = &rx;
        let instance_module = unsafe { GetModuleHandleW(None) }
            .map_err(|error| format!("GetModuleHandleW: {error}"))?;
        let instance = HINSTANCE(instance_module.0);
        let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();
        let overlay_class = WNDCLASSW {
            style: windows::Win32::UI::WindowsAndMessaging::CS_HREDRAW
                | windows::Win32::UI::WindowsAndMessaging::CS_VREDRAW,
            lpfnWndProc: Some(overlay_wndproc),
            hInstance: instance,
            hCursor: cursor,
            hbrBackground: HBRUSH(null_mut()),
            lpszClassName: OVERLAY_CLASS,
            ..Default::default()
        };
        if unsafe { RegisterClassW(&overlay_class) } == 0 {
            return Err("RegisterClassW failed for the overlay window class".to_string());
        }
        let gl_class = WNDCLASSW {
            lpfnWndProc: Some(gl_wndproc),
            hInstance: instance,
            lpszClassName: GL_CLASS,
            ..Default::default()
        };
        if unsafe { RegisterClassW(&gl_class) } == 0 {
            let _ = unsafe { UnregisterClassW(OVERLAY_CLASS, Some(instance)) };
            return Err("RegisterClassW failed for the OpenGL helper window class".to_string());
        }

        let hwnd = match unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                OVERLAY_CLASS,
                OVERLAY_WINDOW_TITLE,
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )
        } {
            Ok(hwnd) => hwnd,
            Err(error) => {
                let _ = unsafe { UnregisterClassW(GL_CLASS, Some(instance)) };
                let _ = unsafe { UnregisterClassW(OVERLAY_CLASS, Some(instance)) };
                return Err(format!("overlay window creation failed: {error}"));
            }
        };

        let gl_hwnd = match unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                GL_CLASS,
                OVERLAY_WINDOW_TITLE,
                WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )
        } {
            Ok(hwnd) => hwnd,
            Err(error) => {
                let _ = unsafe { DestroyWindow(hwnd) };
                let _ = unsafe { UnregisterClassW(GL_CLASS, Some(instance)) };
                let _ = unsafe { UnregisterClassW(OVERLAY_CLASS, Some(instance)) };
                return Err(format!("OpenGL helper window creation failed: {error}"));
            }
        };

        let gl_result = Self::init_gl(gl_hwnd, hwnd, instance);
        let (gl_dc, gl_rc, gl) = match gl_result {
            Ok(values) => values,
            Err(error) => {
                let _ = unsafe { DestroyWindow(hwnd) };
                let _ = unsafe { UnregisterClassW(GL_CLASS, Some(instance)) };
                let _ = unsafe { UnregisterClassW(OVERLAY_CLASS, Some(instance)) };
                return Err(error);
            }
        };

        let painter = match egui_glow::Painter::new(Arc::clone(&gl), "", None, true) {
            Ok(painter) => painter,
            Err(error) => {
                unsafe {
                    let _ =
                        wglMakeCurrent(gl_dc, windows::Win32::Graphics::OpenGL::HGLRC(null_mut()));
                    let _ = wglDeleteContext(gl_rc);
                    let _ = windows::Win32::Graphics::Gdi::ReleaseDC(Some(gl_hwnd), gl_dc);
                    let _ = DestroyWindow(gl_hwnd);
                    let _ = DestroyWindow(hwnd);
                    let _ = UnregisterClassW(GL_CLASS, Some(instance));
                    let _ = UnregisterClassW(OVERLAY_CLASS, Some(instance));
                }
                return Err(format!("egui_glow painter creation failed: {error}"));
            }
        };

        let ctx = Context::default();
        voice2type_ui::install_fonts(&ctx);
        let ppp = sanitize_ppp(placement.ppp);
        ctx.set_pixels_per_point(ppp);
        let layout = compute_layout(
            &ctx,
            &model,
            placement.mic_center_px,
            ppp,
            placement.work_area,
        );
        let host = Host {
            hwnd,
            gl_hwnd,
            gl_dc,
            gl_rc,
            gl,
            painter,
            ctx,
            model,
            placement,
            layout,
            events,
            command_rx: rx,
            dirty: true,
            shown: false,
            targets: None,
            drag: None,
            pending_native_move: false,
            last_render: Instant::now() - Duration::from_secs(10),
            menu_button_was_down: false,
            escape_was_down: false,
            time_origin: Instant::now(),
            dpi_scale_dirty: false,
            transparent: false,
            scratch: Vec::new(),
        };
        let _ = unsafe {
            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            )
        };
        Ok(host)
    }

    fn init_gl(
        gl_hwnd: HWND,
        overlay_hwnd: HWND,
        _instance: HINSTANCE,
    ) -> Result<
        (
            HDC,
            windows::Win32::Graphics::OpenGL::HGLRC,
            Arc<glow::Context>,
        ),
        String,
    > {
        let gl_dc = unsafe { GetDC(Some(gl_hwnd)) };
        if gl_dc.0.is_null() {
            let _ = unsafe { DestroyWindow(overlay_hwnd) };
            return Err("GetDC failed for the OpenGL helper window".to_string());
        }
        let mut pfd = PIXELFORMATDESCRIPTOR {
            nSize: std::mem::size_of::<PIXELFORMATDESCRIPTOR>() as u16,
            nVersion: 1,
            dwFlags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER,
            iPixelType: PFD_TYPE_RGBA,
            cColorBits: 32,
            cAlphaBits: 8,
            cDepthBits: 24,
            cStencilBits: 8,
            iLayerType: 0,
            ..Default::default()
        };
        let format = unsafe { ChoosePixelFormat(gl_dc, &pfd) };
        if format == 0 {
            let _ = unsafe { windows::Win32::Graphics::Gdi::ReleaseDC(Some(gl_hwnd), gl_dc) };
            let _ = unsafe { DestroyWindow(gl_hwnd) };
            return Err("ChoosePixelFormat returned no pixel format".to_string());
        }
        if unsafe { SetPixelFormat(gl_dc, format, &pfd) }.is_err() {
            let _ = unsafe { windows::Win32::Graphics::Gdi::ReleaseDC(Some(gl_hwnd), gl_dc) };
            let _ = unsafe { DestroyWindow(gl_hwnd) };
            return Err("SetPixelFormat failed".to_string());
        }
        let _ = &mut pfd;
        let gl_rc = match unsafe { wglCreateContext(gl_dc) } {
            Ok(rc) => rc,
            Err(error) => {
                let _ = unsafe { windows::Win32::Graphics::Gdi::ReleaseDC(Some(gl_hwnd), gl_dc) };
                let _ = unsafe { DestroyWindow(gl_hwnd) };
                return Err(format!("wglCreateContext failed: {error}"));
            }
        };
        if let Err(error) = unsafe { wglMakeCurrent(gl_dc, gl_rc) } {
            let _ = unsafe { wglDeleteContext(gl_rc) };
            let _ = unsafe { windows::Win32::Graphics::Gdi::ReleaseDC(Some(gl_hwnd), gl_dc) };
            let _ = unsafe { DestroyWindow(gl_hwnd) };
            return Err(format!("wglMakeCurrent failed: {error}"));
        }
        let opengl_module = unsafe { GetModuleHandleW(w!("opengl32.dll")) }
            .map(|module| module.0)
            .unwrap_or(null_mut());
        let loader = move |symbol: &str| -> *const c_void {
            let Ok(name) = CString::new(symbol) else {
                return null();
            };
            let ptr = PCSTR(name.as_ptr() as *const u8);
            if let Some(proc) = unsafe { wglGetProcAddress(ptr) } {
                let address = proc as usize as isize;
                if address != 0 && address != 1 && address != 2 && address != 3 && address != -1 {
                    return address as *const c_void;
                }
            }
            if !opengl_module.is_null()
                && let Some(proc) = unsafe {
                    GetProcAddress(windows::Win32::Foundation::HMODULE(opengl_module), ptr)
                }
            {
                return proc as usize as *const c_void;
            }
            null()
        };
        let gl = unsafe { glow::Context::from_loader_function(loader) };
        let version = unsafe { gl.get_parameter_string(glow::VERSION) };
        if version.trim().is_empty() {
            let _ = unsafe {
                wglMakeCurrent(gl_dc, windows::Win32::Graphics::OpenGL::HGLRC(null_mut()))
            };
            let _ = unsafe { wglDeleteContext(gl_rc) };
            let _ = unsafe { windows::Win32::Graphics::Gdi::ReleaseDC(Some(gl_hwnd), gl_dc) };
            let _ = unsafe { DestroyWindow(gl_hwnd) };
            return Err("the OpenGL driver did not report a version".to_string());
        }
        Ok((gl_dc, gl_rc, Arc::new(gl)))
    }

    fn step(&mut self) -> HostStep {
        loop {
            match self.command_rx.try_recv() {
                Ok(command) => {
                    if self.handle_command(command) {
                        return HostStep::Exit;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return HostStep::Exit,
            }
        }
        self.poll_menu_dismiss();
        let elapsed = self.time_origin.elapsed().as_secs_f32();
        self.model.time_seconds = elapsed;
        let animating = self.model.visible
            && (self.model.state == voice2type_ui::MicState::Processing
                || (self.model.state == voice2type_ui::MicState::Listening
                    && !self.model.reduced_motion));
        let now = Instant::now();
        let frame_gate =
            elapsed_since(now, self.last_render) >= Duration::from_millis(ANIMATION_FRAME_MS);
        if (self.dirty || animating) && frame_gate {
            self.dirty = false;
            self.last_render = now;
            if let Err(error) = self.render() {
                let _ = self.events.send(OverlayEvent::RenderError(error));
            }
        }
        self.update_transparency();
        if !self.model.visible && self.drag.is_none() {
            return match self.command_rx.recv() {
                Ok(command) => {
                    if self.handle_command(command) {
                        HostStep::Exit
                    } else {
                        HostStep::Continue
                    }
                }
                Err(_) => HostStep::Exit,
            };
        }
        let timeout = if self.drag.is_some() {
            Duration::from_millis(8)
        } else if animating {
            Duration::from_millis(20)
        } else {
            Duration::from_millis(40)
        };
        match self.command_rx.recv_timeout(timeout) {
            Ok(command) => {
                if self.handle_command(command) {
                    HostStep::Exit
                } else {
                    HostStep::Continue
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => HostStep::Continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => HostStep::Exit,
        }
    }

    fn handle_command(&mut self, command: OverlayCommand) -> bool {
        match command {
            OverlayCommand::Update(model) => {
                self.apply_model(*model);
                false
            }
            OverlayCommand::SetPlacement(placement) => {
                self.placement = placement;
                self.dpi_scale_dirty = true;
                self.dirty = true;
                false
            }
            OverlayCommand::Shutdown => true,
        }
    }

    fn apply_model(&mut self, model: OverlayModel) {
        let visible_changed = self.model.visible != model.visible;
        let dark_changed = self.model.dark != model.dark;
        let _ = dark_changed;
        if model.visible {
            let menu_open = self.model.menu_open;
            let language_submenu_open = self.model.language_submenu_open;
            let hover_menu = self.model.hover_menu;
            let hover_submenu = self.model.hover_submenu;
            self.model = model;
            self.model.menu_open = menu_open;
            self.model.language_submenu_open = language_submenu_open;
            self.model.hover_menu = hover_menu;
            self.model.hover_submenu = hover_submenu;
        } else {
            let menu_open = self.model.menu_open;
            self.model = model;
            self.model.menu_open = false;
            self.model.language_submenu_open = false;
            self.model.hover_menu = None;
            self.model.hover_submenu = None;
            self.drag = None;
            if menu_open {
                let _ = self.events.send(OverlayEvent::MenuToggled(false));
            }
        }
        if visible_changed && !self.model.visible && self.shown {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.shown = false;
            self.release_targets();
        }
        self.dirty = true;
    }

    fn update_transparency(&mut self) {
        let interactive = if !self.model.visible {
            false
        } else if self.drag.is_some() {
            true
        } else {
            let local = self.cursor_local();
            let size = self.layout.screen_size();
            let inside_window =
                local.x >= 0.0 && local.y >= 0.0 && local.x < size.x && local.y < size.y;
            inside_window && !self.layout.hit_passthrough(local)
        };
        let want_transparent = !interactive;
        if want_transparent == self.transparent {
            return;
        }
        let ex_style = unsafe { GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) };
        let transparent_bit = WS_EX_TRANSPARENT.0 as isize;
        let new_style = if want_transparent {
            ex_style | transparent_bit
        } else {
            ex_style & !transparent_bit
        };
        if new_style != ex_style {
            unsafe {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, new_style);
            }
        }
        self.transparent = want_transparent;
    }

    fn poll_menu_dismiss(&mut self) {
        if !self.model.menu_open {
            self.menu_button_was_down = false;
            self.escape_was_down = false;
            return;
        }
        let escape_down = key_down(VK_ESCAPE.0 as i32);
        if escape_down && !self.escape_was_down {
            self.close_menu();
        }
        self.escape_was_down = escape_down;
        let left_down = key_down(VK_LBUTTON.0 as i32);
        let right_down = key_down(VK_RBUTTON.0 as i32);
        let any_down = left_down || right_down;
        if any_down && !self.menu_button_was_down {
            let cursor = cursor_pos();
            let local = self.layout.screen_to_local(cursor);
            if self.layout.hit_passthrough(local) || !self.model.visible {
                self.close_menu();
            }
        }
        self.menu_button_was_down = any_down;
    }

    fn close_menu(&mut self) {
        if !self.model.menu_open {
            return;
        }
        self.model.menu_open = false;
        self.model.language_submenu_open = false;
        self.model.hover_menu = None;
        self.model.hover_submenu = None;
        self.dirty = true;
        let _ = self.events.send(OverlayEvent::MenuToggled(false));
    }

    fn open_menu(&mut self) {
        self.model.menu_open = true;
        self.model.language_submenu_open = false;
        self.model.hover_menu = None;
        self.model.hover_submenu = None;
        self.dirty = true;
        let _ = self.events.send(OverlayEvent::MenuToggled(true));
    }

    fn on_message(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_NCHITTEST => {
                let x = loword_signed(lparam.0 as usize);
                let y = hiword_signed(lparam.0 as usize);
                let local = self.layout.screen_to_local((x, y));
                if self.model.visible && !self.layout.hit_passthrough(local) {
                    Some(LRESULT(
                        windows::Win32::UI::WindowsAndMessaging::HTCLIENT as isize,
                    ))
                } else {
                    Some(LRESULT(
                        windows::Win32::UI::WindowsAndMessaging::HTTRANSPARENT as isize,
                    ))
                }
            }
            WM_MOUSEACTIVATE => Some(LRESULT(MA_NOACTIVATE as isize)),
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_LBUTTONDOWN => {
                self.on_left_down();
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                self.on_left_up();
                Some(LRESULT(0))
            }
            WM_RBUTTONDOWN => Some(LRESULT(0)),
            WM_RBUTTONUP => {
                self.on_right_up();
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE => {
                self.on_mouse_move(wparam);
                Some(LRESULT(0))
            }
            WM_CAPTURECHANGED => {
                if self.drag.as_ref().is_some_and(|drag| !drag.dragging) {
                    self.drag = None;
                }
                Some(LRESULT(0))
            }
            WM_MOVE => {
                if self.drag.as_ref().is_some_and(|drag| drag.dragging) {
                    Some(LRESULT(0))
                } else {
                    None
                }
            }
            WM_EXITSIZEMOVE => {
                self.finish_native_drag();
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    fn cursor_local(&self) -> Pos2 {
        let cursor = cursor_pos();
        self.layout.screen_to_local(cursor)
    }

    fn on_left_down(&mut self) {
        if !self.model.visible {
            return;
        }
        let local = self.cursor_local();
        if self.model.menu_open {
            match self.layout.action_at(local) {
                Some(OverlayAction::ToggleLanguageSubmenu) => {
                    self.model.language_submenu_open = !self.model.language_submenu_open;
                    self.model.hover_submenu = None;
                    self.dirty = true;
                }
                Some(OverlayAction::SelectLanguage(code)) => {
                    self.model.menu_open = false;
                    self.model.language_submenu_open = false;
                    self.model.hover_menu = None;
                    self.model.hover_submenu = None;
                    self.dirty = true;
                    let _ = self.events.send(OverlayEvent::SelectLanguage(code));
                    let _ = self.events.send(OverlayEvent::MenuToggled(false));
                }
                Some(OverlayAction::PauseResume) => {
                    self.close_menu();
                    let _ = self.events.send(OverlayEvent::PauseResume);
                }
                Some(OverlayAction::HideMic) => {
                    self.close_menu();
                    let _ = self.events.send(OverlayEvent::HideMic);
                }
                Some(OverlayAction::OpenSettings) => {
                    self.close_menu();
                    let _ = self.events.send(OverlayEvent::OpenSettings);
                }
                Some(OverlayAction::Quit) => {
                    self.close_menu();
                    let _ = self.events.send(OverlayEvent::Quit);
                }
                Some(OverlayAction::CloseMenus) | None => {
                    if self.layout.mic_hit(local) {
                        self.close_menu();
                    }
                }
            }
            return;
        }
        if self.layout.mic_hit(local) {
            let cursor = cursor_pos();
            unsafe {
                SetCapture(self.hwnd);
            }
            self.drag = Some(DragState {
                start_cursor: cursor,
                start_center_px: self.placement.mic_center_px,
                dragging: false,
                button_down_seen: true,
            });
            self.model.hover_menu = None;
            self.model.hover_submenu = None;
        }
    }

    fn finish_native_drag(&mut self) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        if !drag.dragging {
            self.drag = Some(drag);
            return;
        }
        let mut rect = RECT::default();
        let new_origin = if unsafe { GetWindowRect(self.hwnd, &mut rect) }.is_ok() {
            (rect.left, rect.top)
        } else {
            let cursor = cursor_pos();
            (
                self.layout.window_x + cursor.0 - drag.start_cursor.0,
                self.layout.window_y + cursor.1 - drag.start_cursor.1,
            )
        };
        let dx = (new_origin.0 - self.layout.window_x) as f32;
        let dy = (new_origin.1 - self.layout.window_y) as f32;
        let ppp = sanitize_ppp(self.placement.ppp);
        let size_px = self.model.mic_logical_px * ppp;
        let candidate = (drag.start_center_px.0 + dx, drag.start_center_px.1 + dy);
        self.placement.mic_center_px = clamp_center(candidate, size_px, self.placement.work_area);
        self.last_render = Instant::now() - Duration::from_secs(1);
        self.dirty = true;
        let _ = self.events.send(OverlayEvent::DragCommitted {
            mic_center_px: self.placement.mic_center_px,
        });
    }

    fn queue_native_move(&mut self) {
        self.pending_native_move = true;
    }

    fn on_left_up(&mut self) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        unsafe {
            let _ = ReleaseCapture();
        }
        if drag.dragging {
            let center = self.placement.mic_center_px;
            let _ = self.events.send(OverlayEvent::DragCommitted {
                mic_center_px: center,
            });
        } else if drag.button_down_seen {
            let _ = self.events.send(OverlayEvent::LeftClick);
        }
        self.dirty = true;
    }

    fn on_right_up(&mut self) {
        if !self.model.visible {
            return;
        }
        let local = self.cursor_local();
        if self.layout.mic_hit(local) {
            if self.model.menu_open {
                self.close_menu();
            } else {
                self.open_menu();
            }
        }
    }

    fn on_mouse_move(&mut self, wparam: WPARAM) {
        if !self.model.visible {
            return;
        }
        let mut start_native_move = false;
        if let Some(drag) = &mut self.drag {
            if drag.dragging {
                return;
            }
            let button_held = (wparam.0 & 0x0001) != 0;
            if !button_held {
                return;
            }
            let cursor = cursor_pos();
            let dx = (cursor.0 - drag.start_cursor.0) as f32;
            let dy = (cursor.1 - drag.start_cursor.1) as f32;
            let ppp = sanitize_ppp(self.placement.ppp);
            let distance_logical = (dx * dx + dy * dy).sqrt() / ppp;
            if distance_logical >= DRAG_THRESHOLD_LOGICAL_PX {
                drag.dragging = true;
                start_native_move = true;
            }
        }
        if start_native_move {
            self.queue_native_move();
            return;
        }
        if self.drag.is_some() {
            return;
        }
        if self.model.menu_open {
            let local = self.cursor_local();
            let hover_menu = self.layout.menu_row_at(local);
            let hover_submenu = if self.model.language_submenu_open {
                self.layout.submenu_row_at(local)
            } else {
                None
            };
            if self.model.hover_menu != hover_menu || self.model.hover_submenu != hover_submenu {
                self.model.hover_menu = hover_menu;
                self.model.hover_submenu = hover_submenu;
                self.dirty = true;
            }
        }
    }

    fn ensure_targets(&mut self, width: u32, height: u32) -> Result<(), String> {
        if let Some(targets) = &self.targets
            && targets.width == width
            && targets.height == height
        {
            return Ok(());
        }
        self.release_targets();
        let gl = &self.gl;
        let targets = unsafe {
            let fbo = gl
                .create_framebuffer()
                .map_err(|error| format!("create framebuffer failed: {error}"))?;
            let color = gl
                .create_texture()
                .map_err(|error| format!("create color texture failed: {error}"))?;
            let depth = gl
                .create_renderbuffer()
                .map_err(|error| format!("create depth renderbuffer failed: {error}"))?;
            gl.bind_texture(glow::TEXTURE_2D, Some(color));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                width as i32,
                height as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_S,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_T,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth));
            gl.renderbuffer_storage(
                glow::RENDERBUFFER,
                glow::DEPTH24_STENCIL8,
                width as i32,
                height as i32,
            );
            gl.bind_renderbuffer(glow::RENDERBUFFER, None);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(color),
                0,
            );
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::DEPTH_STENCIL_ATTACHMENT,
                glow::RENDERBUFFER,
                Some(depth),
            );
            let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            if status != glow::FRAMEBUFFER_COMPLETE {
                gl.delete_framebuffer(fbo);
                gl.delete_texture(color);
                gl.delete_renderbuffer(depth);
                return Err(format!("framebuffer is incomplete (status 0x{status:x})"));
            }
            (fbo, color, depth)
        };
        let (fbo, color, depth) = targets;
        let dib_dc = unsafe { CreateCompatibleDC(None) };
        if dib_dc.0.is_null() {
            unsafe {
                gl.delete_framebuffer(fbo);
                gl.delete_texture(color);
                gl.delete_renderbuffer(depth);
            }
            return Err("CreateCompatibleDC failed".to_string());
        }
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = null_mut();
        let dib_bitmap = match unsafe {
            CreateDIBSection(Some(dib_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
        } {
            Ok(bitmap) => bitmap,
            Err(error) => {
                unsafe {
                    let _ = DeleteDC(dib_dc);
                    gl.delete_framebuffer(fbo);
                    gl.delete_texture(color);
                    gl.delete_renderbuffer(depth);
                }
                let _ = &mut bmi;
                return Err(format!("CreateDIBSection failed: {error}"));
            }
        };
        if bits.is_null() {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(dib_bitmap.0));
                let _ = DeleteDC(dib_dc);
                gl.delete_framebuffer(fbo);
                gl.delete_texture(color);
                gl.delete_renderbuffer(depth);
            }
            return Err("CreateDIBSection returned a null pixel pointer".to_string());
        }
        let dib_old = unsafe { SelectObject(dib_dc, HGDIOBJ(dib_bitmap.0)) };
        if dib_old.0.is_null() {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(dib_bitmap.0));
                let _ = DeleteDC(dib_dc);
                gl.delete_framebuffer(fbo);
                gl.delete_texture(color);
                gl.delete_renderbuffer(depth);
            }
            return Err("SelectObject failed for the layered-window bitmap".to_string());
        }
        self.targets = Some(GlTargets {
            fbo,
            color,
            depth,
            width,
            height,
            dib_dc,
            dib_bitmap,
            dib_old,
            dib_bits: bits,
        });
        Ok(())
    }

    fn release_targets(&mut self) {
        let Some(targets) = self.targets.take() else {
            return;
        };
        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            self.gl.delete_framebuffer(targets.fbo);
            self.gl.delete_texture(targets.color);
            self.gl.delete_renderbuffer(targets.depth);
            let _ = SelectObject(targets.dib_dc, targets.dib_old);
            let _ = DeleteObject(HGDIOBJ(targets.dib_bitmap.0));
            let _ = DeleteDC(targets.dib_dc);
        }
    }

    fn render(&mut self) -> Result<(), String> {
        if !self.model.visible {
            if self.shown {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                self.shown = false;
                self.release_targets();
            }
            return Ok(());
        }
        let ppp = sanitize_ppp(self.placement.ppp);
        if self.dpi_scale_dirty || (self.ctx.pixels_per_point() - ppp).abs() > 0.001 {
            self.ctx.set_pixels_per_point(ppp);
            self.dpi_scale_dirty = false;
        }
        let layout = compute_layout(
            &self.ctx,
            &self.model,
            self.placement.mic_center_px,
            ppp,
            self.placement.work_area,
        );
        let width = layout.window_w.max(1) as u32;
        let height = layout.window_h.max(1) as u32;
        self.ensure_targets(width, height)?;
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(width as f32 / ppp, height as f32 / ppp),
            )),
            time: Some(self.model.time_seconds as f64),
            ..Default::default()
        };
        let model_snapshot = self.model.clone();
        let layout_snapshot = layout.clone();
        let output = self.ctx.run_ui(raw, |ui| {
            let ctx = ui.ctx().clone();
            paint_overlay(&ctx, &model_snapshot, &layout_snapshot);
        });
        let primitives = self.ctx.tessellate(output.shapes, ppp);
        let mut textures_delta = output.textures_delta;
        let pixel_len = (width as usize) * (height as usize) * 4;
        self.scratch.clear();
        self.scratch.resize(pixel_len, 0);
        {
            let targets = self
                .targets
                .as_ref()
                .ok_or_else(|| "render targets missing".to_string())?;
            let pixels = self.scratch.as_mut_slice();
            unsafe {
                self.gl
                    .bind_framebuffer(glow::FRAMEBUFFER, Some(targets.fbo));
                self.painter.clear([width, height], [0.0, 0.0, 0.0, 0.0]);
                self.painter.paint_and_update_textures(
                    [width, height],
                    ppp,
                    &primitives,
                    &mut textures_delta,
                );
                self.gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
                self.gl.read_pixels(
                    0,
                    0,
                    width as i32,
                    height as i32,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelPackData::Slice(Some(pixels)),
                );
                self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            }
        }
        let pixels = &self.scratch;
        for free in &textures_delta.free {
            let _ = free;
        }
        {
            let targets = self
                .targets
                .as_ref()
                .ok_or_else(|| "render targets missing".to_string())?;
            let destination = targets.dib_bits as *mut u8;
            let row_bytes = (width as usize) * 4;
            for y in 0..height as usize {
                let source_row = (height as usize - 1 - y) * row_bytes;
                let destination_row = y * row_bytes;
                for x in 0..width as usize {
                    let s = source_row + x * 4;
                    let d = destination_row + x * 4;
                    let r = pixels[s];
                    let g = pixels[s + 1];
                    let b = pixels[s + 2];
                    let a = pixels[s + 3];
                    let (r, g, b, a) = if a == 0 { (0, 0, 0, 0) } else { (r, g, b, a) };
                    unsafe {
                        *destination.add(d) = b;
                        *destination.add(d + 1) = g;
                        *destination.add(d + 2) = r;
                        *destination.add(d + 3) = a;
                    }
                }
            }
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let destination_point = POINT {
            x: layout.window_x,
            y: layout.window_y,
        };
        let size = SIZE {
            cx: width as i32,
            cy: height as i32,
        };
        let source_point = POINT { x: 0, y: 0 };
        let screen_dc = unsafe { GetDC(None) };
        let result = {
            let targets = self
                .targets
                .as_ref()
                .ok_or_else(|| "render targets missing".to_string())?;
            unsafe {
                UpdateLayeredWindow(
                    self.hwnd,
                    Some(screen_dc),
                    Some(&destination_point),
                    Some(&size),
                    Some(targets.dib_dc),
                    Some(&source_point),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                )
            }
        };
        unsafe {
            let _ = ReleaseDC(None, screen_dc);
        }
        result.map_err(|error| format!("UpdateLayeredWindow failed: {error}"))?;
        if !self.shown {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.shown = true;
        }
        self.layout = layout;
        Ok(())
    }

    fn shutdown_graphics(&mut self) {
        self.release_targets();
        self.painter.destroy();
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            let _ = wglMakeCurrent(
                self.gl_dc,
                windows::Win32::Graphics::OpenGL::HGLRC(null_mut()),
            );
            let _ = wglDeleteContext(self.gl_rc);
            let _ = windows::Win32::Graphics::Gdi::ReleaseDC(Some(self.gl_hwnd), self.gl_dc);
            let _ = DestroyWindow(self.gl_hwnd);
            let _ = DestroyWindow(self.hwnd);
            if let Ok(module) = GetModuleHandleW(None) {
                let instance = HINSTANCE(module.0);
                let _ = UnregisterClassW(OVERLAY_CLASS, Some(instance));
                let _ = UnregisterClassW(GL_CLASS, Some(instance));
            }
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        HOST.with(|cell| {
            let mut borrow = cell.borrow_mut();
            if borrow.as_ref().is_some_and(|host| host.hwnd == self.hwnd) {
                *borrow = None;
            }
        });
    }
}

unsafe extern "system" fn gl_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn sanitize_ppp(ppp: f32) -> f32 {
    if ppp.is_finite() && ppp > 0.25 {
        ppp
    } else {
        1.0
    }
}

fn elapsed_since(now: Instant, then: Instant) -> Duration {
    now.checked_duration_since(then).unwrap_or(Duration::ZERO)
}

fn key_down(vk: i32) -> bool {
    ((unsafe { GetAsyncKeyState(vk) } as u16) & 0x8000) != 0
}

fn begin_native_move(hwnd: HWND) {
    let cursor = cursor_pos();
    let _ = unsafe { ReleaseCapture() };
    let lparam = LPARAM((((cursor.1 as isize) & 0xFFFF) << 16) | ((cursor.0 as isize) & 0xFFFF));
    unsafe {
        SendMessageW(
            hwnd,
            WM_NCLBUTTONDOWN,
            Some(WPARAM(HTCAPTION as usize)),
            Some(lparam),
        );
    }
}

fn cursor_pos() -> (i32, i32) {
    let mut point = POINT::default();
    let _ = unsafe { GetCursorPos(&mut point) };
    (point.x, point.y)
}

fn loword_signed(value: usize) -> i32 {
    (value & 0xFFFF) as u16 as i16 as i32
}

fn hiword_signed(value: usize) -> i32 {
    ((value >> 16) & 0xFFFF) as u16 as i16 as i32
}
