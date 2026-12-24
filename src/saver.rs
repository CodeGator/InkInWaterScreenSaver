//! The screen saver windows: one per monitor, or one inside the preview box.

use crate::gpu::{Gpu, pick_format};
use crate::host;
use crate::options::{Options, QUALITIES};
use crate::sim::{STEP, Tank};
use crate::solo::Turn;
use crate::win::{error_box, instance, wide};
use raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle,
};
use std::num::NonZeroIsize;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "InkInWaterScreenSaver";
/// Mouse movement, in pixels, that is taken to be on purpose.
const NUDGE: i32 = 8;

/// Set once the user has asked for the screen back.
static STOP: AtomicBool = AtomicBool::new(false);

/// One window and the tank of water drawn in it.
struct Display {
    window: HWND,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    tank: Tank,
}

/// A surface on one of our windows.
///
/// # Safety
///
/// The surface must be dropped before drawing stops being harmless: see `Display::new`.
unsafe fn surface_on(
    instance_: &wgpu::Instance,
    window: HWND,
) -> Result<wgpu::Surface<'static>, String> {
    let mut handle =
        Win32WindowHandle::new(NonZeroIsize::new(window as isize).ok_or("There is no window.")?);
    handle.hinstance = NonZeroIsize::new(instance() as isize);
    // SAFETY: the handle is of a live window, and the caller answers for how long it lasts.
    unsafe {
        instance_.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(RawDisplayHandle::Windows(WindowsDisplayHandle::new())),
            raw_window_handle: RawWindowHandle::Win32(handle),
        })
    }
    .map_err(|e| format!("The window cannot be drawn on: {e}"))
}

impl Display {
    fn new(gpu: &Gpu, options: &Options, window: HWND, index: usize) -> Result<Self, String> {
        let mut client = RECT::default();
        // SAFETY: `client` is a local for the call to fill.
        unsafe { GetClientRect(window, &mut client) };
        let size = (client.right.max(1) as u32, client.bottom.max(1) as u32);

        // SAFETY: `play` drops the displays before it returns. Full screen windows last as long
        // as the program. A preview window can be destroyed sooner, along with the box that holds
        // it; drawing then stops, and DXGI answers any call already under way with an error.
        let surface = unsafe { surface_on(&gpu.instance, window) }?;

        let mut config = surface
            .get_default_config(&gpu.adapter, size.0, size.1)
            .ok_or("The graphics adapter cannot draw to this window.")?;
        let capabilities = surface.get_capabilities(&gpu.adapter);
        config.format = pick_format(&capabilities.formats, config.format);
        // `play` sets the pace. Waiting for each monitor's refresh as well would add those
        // waits together.
        config.present_mode = if capabilities
            .present_modes
            .contains(&wgpu::PresentMode::Mailbox)
        {
            wgpu::PresentMode::Mailbox
        } else {
            wgpu::PresentMode::AutoVsync
        };
        surface.configure(&gpu.device, &config);
        // A surface that was never set up must not be drawn to.
        gpu.check()?;

        let tank = Tank::new(
            gpu,
            options,
            size,
            config.format,
            clock_seed() + index as u64,
        );
        gpu.check()?;
        Ok(Self {
            window,
            surface,
            config,
            tank,
        })
    }

    /// Moves the water on a step and draws it. Returns false when there was nothing to draw on.
    fn draw(&mut self, gpu: &Gpu, seconds: f32, brightness: f64) -> bool {
        use wgpu::CurrentSurfaceTexture::*;
        // SAFETY: A handle that is stale or null only makes the call fail.
        if unsafe { IsWindow(self.window) } == 0 {
            return false;
        }
        self.tank.step(gpu, seconds);
        match self.surface.get_current_texture() {
            Success(frame) | Suboptimal(frame) => {
                let view = frame.texture.create_view(&Default::default());
                self.tank.draw(gpu, &view, brightness);
                gpu.queue.present(frame);
                true
            }
            Outdated | Lost => {
                self.surface.configure(&gpu.device, &self.config);
                false
            }
            _ => false,
        }
    }
}

fn clock_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
}

/// Runs full screen on every monitor until the user touches something.
pub fn run(options: &Options, turn: &Turn) -> Result<(), String> {
    register()?;
    let mut monitors: Vec<RECT> = Vec::new();
    // SAFETY: The callback gets the address of `monitors`, which outlives the enumeration.
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(collect_monitor),
            &mut monitors as *mut _ as LPARAM,
        );
    }
    // With no window, nothing could ever ask this to stop.
    if monitors.is_empty() {
        return Err("No monitor was found.".to_string());
    }
    let gpu = Gpu::new()?;
    // Starting on the battery, simulate coarsely too. The grids then stay as they are, since
    // changing them would empty the tanks.
    let mut options = options.clone();
    if options.battery_saver && host::on_battery() {
        options.quality = QUALITIES[0].name.to_string();
    }

    let mut displays = Vec::new();
    for (index, &bounds) in monitors.iter().enumerate() {
        let window = create(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            WS_POPUP,
            bounds,
            null_mut(),
        )?;
        displays.push(Display::new(&gpu, &options, window, index)?);
    }
    for display in &displays {
        // SAFETY: A handle that is stale or null only makes the call fail.
        unsafe { ShowWindow(display.window, SW_SHOW) };
    }
    if let Some(display) = displays.first() {
        take_focus(display.window);
    }
    play(&gpu, displays, options.battery_saver, Some(turn))
}

/// Brings a window to the front and gives it the keyboard. Windows refuses
/// this to a program started in the background, unless it first shares input
/// with the program in front.
fn take_focus(window: HWND) {
    // SAFETY: Takes handles and no pointers, and input is detached again if it was attached.
    unsafe {
        let front = GetWindowThreadProcessId(GetForegroundWindow(), null_mut());
        let own = GetCurrentThreadId();
        let shared = front != 0 && front != own && AttachThreadInput(own, front, TRUE) != 0;
        SetForegroundWindow(window);
        SetFocus(window);
        if shared {
            AttachThreadInput(own, front, FALSE);
        }
    }
}

/// Draws inside the preview box of the Windows screen saver dialog.
pub fn preview(options: &Options, parent: HWND) -> Result<(), String> {
    register()?;
    let mut bounds = RECT::default();
    // SAFETY: `bounds` is a local for the call to fill.
    if unsafe { GetClientRect(parent, &mut bounds) } == 0 {
        return Err("The preview window could not be found.".to_string());
    }
    let gpu = Gpu::new()?;
    let window = create(0, WS_CHILD | WS_VISIBLE, bounds, parent)?;
    // Marks the window as one that ignores input.
    // SAFETY: The window is our own, and the value is a flag, not a pointer.
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, 1) };
    let display = Display::new(&gpu, options, window, 0)?;
    let played = play(&gpu, vec![display], false, None);
    // The preview box can go at any moment, and failing to draw in it as it
    // goes is no fault.
    // SAFETY: A handle that is stale or null only makes the call fail.
    if unsafe { IsWindow(window) } == 0 {
        return Ok(());
    }
    played
}

/// How often to look at which keys are down.
const KEY_CHECK: Duration = Duration::from_millis(50);

/// How bright the ink is on a battery.
const BATTERY_DIM: f64 = 0.65;
/// How often to look at the power again.
const POWER_CHECK: Duration = Duration::from_secs(10);

/// How often to look for a saver that Windows has started.
const YIELD_CHECK: Duration = Duration::from_secs(1);

/// Animates until asked to quit, or until the graphics device fails. With `saving`, it is dimmer
/// and does half the work while the computer is on its battery.
fn play(
    gpu: &Gpu,
    mut displays: Vec<Display>,
    saving: bool,
    turn: Option<&Turn>,
) -> Result<(), String> {
    let mut yielded = Instant::now();
    let mut checked: Option<Instant> = None;
    let mut on_battery = false;
    let mut message = MSG::default();
    let interactive = displays
        .first()
        // SAFETY: A handle that is stale or null only makes the call fail.
        .is_some_and(|d| unsafe { GetWindowLongPtrW(d.window, GWLP_USERDATA) } == 0);
    // Keys already down when this started, such as the one that started it. The preview ignores
    // input, so it never looks.
    let mut held = if interactive {
        keys_down()
    } else {
        [false; 255]
    };
    let mut looked = Instant::now();
    // The water moves a set amount each step, so the steps are paced, whatever the monitors'
    // refresh rates.
    let mut next = Instant::now();
    'running: loop {
        // SAFETY: `message` is a local, filled before it is used.
        unsafe {
            while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if message.message == WM_QUIT {
                    break 'running;
                }
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if gpu.check().is_err() {
            break;
        }
        // The preview box can vanish along with the dialog that held it.
        // SAFETY: A handle that is stale or null only makes the call fail.
        if displays.iter().any(|d| unsafe { IsWindow(d.window) } == 0) {
            break;
        }

        // Windows may start its own saver over one that a hot corner started.
        if yielded.elapsed() >= YIELD_CHECK {
            yielded = Instant::now();
            if turn.is_some_and(Turn::overtaken) {
                STOP.store(true, Ordering::Relaxed);
            }
        }
        // A key press counts even if another program has the keyboard.
        // Looking at every key costs a call each, so it is done a few times a second.
        if interactive && looked.elapsed() >= KEY_CHECK {
            looked = Instant::now();
            let down = keys_down();
            if down.iter().zip(&held).any(|(&now, &before)| now && !before) {
                STOP.store(true, Ordering::Relaxed);
            }
            held = down;
        }
        if STOP.load(Ordering::Relaxed) {
            break;
        }
        if saving && checked.is_none_or(|at| at.elapsed() >= POWER_CHECK) {
            checked = Some(Instant::now());
            on_battery = host::on_battery();
        }
        // Half as many steps, each twice as long, so the ink moves as fast as ever.
        let (seconds, brightness) = if on_battery {
            (2.0 * STEP, BATTERY_DIM)
        } else {
            (STEP, 1.0)
        };
        let mut drawn = false;
        for display in &mut displays {
            drawn |= display.draw(gpu, seconds, brightness);
        }
        if !drawn {
            std::thread::sleep(Duration::from_millis(50));
        }
        next = (next + Duration::from_secs_f32(seconds)).max(Instant::now());
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    // Give the desktop back before spending any time cleaning up.
    for display in &displays {
        // SAFETY: A handle that is stale or null only makes the call fail.
        unsafe { ShowWindow(display.window, SW_HIDE) };
    }
    gpu.check()
}

/// Takes this thread's full screen windows off the screen, so that they do not
/// cover the report of what went wrong.
pub fn hide_windows() {
    // SAFETY: The callback takes no data.
    unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(hide_window), 0) };
}

unsafe extern "system" fn hide_window(window: HWND, _: LPARAM) -> windows_sys::core::BOOL {
    let mut class = [0u16; 64];
    // SAFETY: The buffer is a local, and its true length is given.
    let length = unsafe { GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) };
    if String::from_utf16_lossy(&class[..length.max(0) as usize]) == CLASS {
        // SAFETY: A handle that is stale or null only makes the call fail.
        unsafe { ShowWindow(window, SW_HIDE) };
    }
    TRUE
}

/// Which keys and mouse buttons are down.
fn keys_down() -> [bool; 255] {
    // SAFETY: Takes no pointers.
    std::array::from_fn(|key| key > 0 && unsafe { GetAsyncKeyState(key as i32) } < 0)
}

unsafe extern "system" fn collect_monitor(
    _: HMONITOR,
    _: HDC,
    bounds: *mut RECT,
    data: LPARAM,
) -> windows_sys::core::BOOL {
    // SAFETY: `data` is the vector that `run` lent to EnumDisplayMonitors, which calls this before
    // it returns, and `bounds` is valid for the call.
    unsafe { (*(data as *mut Vec<RECT>)).push(*bounds) };
    TRUE
}

fn register() -> Result<(), String> {
    let name = wide(CLASS);
    let class = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance(),
        lpszClassName: name.as_ptr(),
        ..Default::default()
    };
    // SAFETY: `class` and the name it points to outlive the call, and the procedure has the
    // signature Windows expects.
    if unsafe { RegisterClassW(&class) } == 0 {
        return Err("The window class could not be registered.".to_string());
    }
    Ok(())
}

fn create(extended_style: u32, style: u32, bounds: RECT, parent: HWND) -> Result<HWND, String> {
    let class = wide(CLASS);
    // SAFETY: The strings are NUL terminated and outlive the call.
    let window = unsafe {
        CreateWindowExW(
            extended_style,
            class.as_ptr(),
            class.as_ptr(),
            style,
            bounds.left,
            bounds.top,
            bounds.right - bounds.left,
            bounds.bottom - bounds.top,
            parent,
            null_mut(),
            instance(),
            null(),
        )
    };
    if window.is_null() {
        return Err("The window could not be created.".to_string());
    }
    Ok(window)
}

/// Where the mouse was when it was first seen.
static MOUSE: std::sync::Mutex<Option<(i32, i32)>> = std::sync::Mutex::new(None);

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: These are the arguments Windows passed to the window procedure. The pointers given to
    // the calls inside are to locals.
    unsafe {
        let preview = GetWindowLongPtrW(window, GWLP_USERDATA) != 0;
        match message {
            // Leave whatever is there until the first frame is drawn.
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                ValidateRect(window, null());
            }
            WM_SETCURSOR if !preview => {
                SetCursor(null_mut());
                return 1;
            }
            WM_MOUSEMOVE if !preview => {
                let mut point = POINT::default();
                GetCursorPos(&mut point);
                let mut first = MOUSE.lock().unwrap_or_else(|e| e.into_inner());
                let (x, y) = *first.get_or_insert((point.x, point.y));
                if (x - point.x).abs() > NUDGE || (y - point.y).abs() > NUDGE {
                    STOP.store(true, Ordering::Relaxed);
                }
            }
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN
            | WM_XBUTTONDOWN | WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_TOUCH | WM_CLOSE
                if !preview =>
            {
                STOP.store(true, Ordering::Relaxed);
            }
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
        0
    }
}

pub fn report(result: Result<(), String>) {
    if let Err(message) = result {
        // A window that is still up would cover the message, and the mouse.
        hide_windows();
        error_box(&format!(
            "Failed to show the screen saver!\nError: {message}"
        ));
    }
}
