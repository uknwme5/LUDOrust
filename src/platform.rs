//! Android backend for LUDOrust.
//!
//! The game is a pure-native [`NativeActivity`]: this file exports
//! `ANativeActivity_onCreate`, bridges the activity callbacks onto a dedicated
//! game thread (in the same spirit as `android_native_app_glue`), reads touch
//! and key events straight from the `AInputQueue`, and blits the software
//! framebuffer into the window with `ANativeWindow_lock`.
//!
//! Rendering happens at a logical width of 720 px; the buffer height follows
//! the screen aspect ratio and SurfaceFlinger scales the result up to the
//! physical display.

#![allow(non_camel_case_types)]
#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_void, CString};
use std::ptr;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

use crate::app::{App, Phase, Screen, LOGICAL_WIDTH};
use crate::audio_android::AudioPlayer;
use crate::render::Canvas;
use crate::ui::UiRenderer;

// ---------------------------------------------------------------------------
// Platform constants
// ---------------------------------------------------------------------------

const WINDOW_FORMAT_RGBA_8888: c_int = 1;

const LOOPER_ID_MAIN: c_int = 1;
const LOOPER_ID_INPUT: c_int = 2;
const ALOOPER_PREPARE_ALLOW_NON_CALLBACKS: c_int = 1;
const ALOOPER_EVENT_INPUT: c_int = 1 << 0;

const AINPUT_EVENT_TYPE_KEY: c_int = 1;
const AINPUT_EVENT_TYPE_MOTION: c_int = 2;

const AKEY_EVENT_ACTION_DOWN: c_int = 0;
const AKEYCODE_BACK: c_int = 4;

const AMOTION_EVENT_ACTION_MASK: c_int = 0xff;
const AMOTION_EVENT_ACTION_DOWN: c_int = 0;
const AMOTION_EVENT_ACTION_UP: c_int = 1;
const AMOTION_EVENT_ACTION_MOVE: c_int = 2;
const AMOTION_EVENT_ACTION_CANCEL: c_int = 3;

const O_NONBLOCK: c_int = 0o4000;
const O_CLOEXEC: c_int = 0o2000000;

const AWINDOW_FLAG_KEEP_SCREEN_ON: u32 = 0x0000_0080;

const ANDROID_LOG_INFO: c_int = 4;
const ANDROID_LOG_WARN: c_int = 5;
const ANDROID_LOG_ERROR: c_int = 6;

/// Activity lifecycle states we mirror from the Java callbacks.
const STATE_START: c_int = 1;
const STATE_RESUME: c_int = 2;
const STATE_PAUSE: c_int = 3;
const STATE_STOP: c_int = 4;

/// Logical height bounds. Phones are taller than 16:9 (1280+ at 720 wide).
const MIN_LOGICAL_H: i32 = 1280;
const MAX_LOGICAL_H: i32 = 2400;

/// Frame pacing for animated screens (~60 fps), in milliseconds.
const FRAME_MS: u64 = 16;

// ---------------------------------------------------------------------------
// NDK types and functions
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct ANativeActivity {
    pub callbacks: *mut ANativeActivityCallbacks,
    pub vm: *mut c_void,
    pub env: *mut c_void,
    pub clazz: *mut c_void,
    pub internal_data_path: *const c_char,
    pub external_data_path: *const c_char,
    pub sdk_version: i32,
    pub instance: *mut c_void,
    pub asset_manager: *mut c_void,
    pub obb_path: *const c_char,
}

#[repr(C)]
pub struct ANativeActivityCallbacks {
    pub on_start: Option<unsafe extern "C" fn(*mut ANativeActivity)>,
    pub on_resume: Option<unsafe extern "C" fn(*mut ANativeActivity)>,
    pub on_save_instance_state:
        Option<unsafe extern "C" fn(*mut ANativeActivity, *mut usize) -> *mut c_void>,
    pub on_pause: Option<unsafe extern "C" fn(*mut ANativeActivity)>,
    pub on_stop: Option<unsafe extern "C" fn(*mut ANativeActivity)>,
    pub on_destroy: Option<unsafe extern "C" fn(*mut ANativeActivity)>,
    pub on_window_focus_changed: Option<unsafe extern "C" fn(*mut ANativeActivity, c_int)>,
    pub on_native_window_created:
        Option<unsafe extern "C" fn(*mut ANativeActivity, *mut ANativeWindow)>,
    pub on_native_window_resized:
        Option<unsafe extern "C" fn(*mut ANativeActivity, *mut ANativeWindow)>,
    pub on_native_window_redraw_needed:
        Option<unsafe extern "C" fn(*mut ANativeActivity, *mut ANativeWindow)>,
    pub on_native_window_destroyed:
        Option<unsafe extern "C" fn(*mut ANativeActivity, *mut ANativeWindow)>,
    pub on_input_queue_created:
        Option<unsafe extern "C" fn(*mut ANativeActivity, *mut AInputQueue)>,
    pub on_input_queue_destroyed:
        Option<unsafe extern "C" fn(*mut ANativeActivity, *mut AInputQueue)>,
    pub on_content_rect_changed:
        Option<unsafe extern "C" fn(*mut ANativeActivity, *const ARect)>,
    pub on_configuration_changed: Option<unsafe extern "C" fn(*mut ANativeActivity)>,
    pub on_low_memory: Option<unsafe extern "C" fn(*mut ANativeActivity)>,
}

#[repr(C)]
pub struct ARect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct ANativeWindow_Buffer {
    pub width: i32,
    pub height: i32,
    pub stride: i32,
    pub format: i32,
    pub bits: *mut c_void,
    pub reserved: [u32; 6],
}

#[repr(C)]
pub struct ANativeWindow {
    _private: [u8; 0],
}
#[repr(C)]
pub struct AInputQueue {
    _private: [u8; 0],
}
#[repr(C)]
pub struct AInputEvent {
    _private: [u8; 0],
}
#[repr(C)]
pub struct ALooper {
    _private: [u8; 0],
}

#[link(name = "android")]
extern "C" {
    fn ANativeWindow_setBuffersGeometry(
        window: *mut ANativeWindow,
        width: i32,
        height: i32,
        format: i32,
    ) -> c_int;
    fn ANativeWindow_lock(
        window: *mut ANativeWindow,
        out_buffer: *mut ANativeWindow_Buffer,
        in_out_dirty_rect: *mut ARect,
    ) -> c_int;
    fn ANativeWindow_unlockAndPost(window: *mut ANativeWindow) -> c_int;
    fn ANativeWindow_getWidth(window: *mut ANativeWindow) -> c_int;
    fn ANativeWindow_getHeight(window: *mut ANativeWindow) -> c_int;

    fn ANativeActivity_finish(activity: *mut ANativeActivity);
    fn ANativeActivity_setWindowFlags(activity: *mut ANativeActivity, add_flags: u32, remove_flags: u32);

    fn ALooper_prepare(opts: c_int) -> *mut ALooper;
    fn ALooper_addFd(
        looper: *mut ALooper,
        fd: c_int,
        ident: c_int,
        events: c_int,
        callback: *mut c_void,
        data: *mut c_void,
    ) -> c_int;
    fn ALooper_pollOnce(
        timeout_ms: c_int,
        out_fd: *mut c_int,
        out_events: *mut c_int,
        out_data: *mut *mut c_void,
    ) -> c_int;

    fn AInputQueue_attachLooper(
        queue: *mut AInputQueue,
        looper: *mut ALooper,
        ident: c_int,
        callback: *mut c_void,
        data: *mut c_void,
    );
    fn AInputQueue_detachLooper(queue: *mut AInputQueue);
    fn AInputQueue_getEvent(queue: *mut AInputQueue, out_event: *mut *mut AInputEvent) -> c_int;
    fn AInputQueue_preDispatchEvent(queue: *mut AInputQueue, event: *mut AInputEvent) -> c_int;
    fn AInputQueue_finishEvent(queue: *mut AInputQueue, event: *mut AInputEvent, handled: c_int);

    fn AInputEvent_getType(event: *const AInputEvent) -> c_int;
    fn AKeyEvent_getAction(event: *const AInputEvent) -> c_int;
    fn AKeyEvent_getKeyCode(event: *const AInputEvent) -> c_int;
    fn AMotionEvent_getAction(event: *const AInputEvent) -> c_int;
    fn AMotionEvent_getX(event: *const AInputEvent, pointer_index: usize) -> f32;
    fn AMotionEvent_getY(event: *const AInputEvent, pointer_index: usize) -> f32;
}

extern "C" {
    fn pipe2(fds: *mut c_int, flags: c_int) -> c_int;
    fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    fn close(fd: c_int) -> c_int;
}

#[link(name = "log")]
extern "C" {
    fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

fn log(prio: c_int, msg: &str) {
    if let Ok(text) = CString::new(msg) {
        const TAG: &[u8] = b"LUDOrust\0";
        unsafe {
            __android_log_write(prio, TAG.as_ptr() as *const c_char, text.as_ptr());
        }
    }
}

// ---------------------------------------------------------------------------
// Shared state between the Android UI thread and the game thread
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Inner {
    running: bool,
    destroyed: bool,
    destroy_done: bool,
    /// Target values set by callbacks on the UI thread...
    pending_window: usize,
    pending_input: usize,
    pending_state: c_int,
    /// ...and the values the game thread has actually applied.
    applied_window: usize,
    applied_input: usize,
    applied_state: c_int,
    redraw: bool,
    resize: bool,
    focus: bool,
    content_rect: Option<(i32, i32, i32, i32)>,
}

struct Shared {
    inner: Mutex<Inner>,
    cv: Condvar,
    pipe_r: c_int,
    pipe_w: c_int,
}

// The pipe fds are just integers; the raw window/queue pointers stored in
// `Inner` are only dereferenced on the game thread while the UI thread is
// blocked in the corresponding callback.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

impl Drop for Shared {
    fn drop(&mut self) {
        unsafe {
            close(self.pipe_r);
            close(self.pipe_w);
        }
    }
}

impl Shared {
    /// Wake the game thread's looper. Never blocks (the pipe is non-blocking).
    fn wake(&self) {
        let byte: u8 = 1;
        unsafe {
            write(self.pipe_w, &byte as *const u8 as *const c_void, 1);
        }
    }
}

unsafe fn shared_of<'a>(activity: *mut ANativeActivity) -> &'a Shared {
    &*((*activity).instance as *const Shared)
}

unsafe fn drain_pipe(fd: c_int) {
    let mut buf = [0u8; 256];
    loop {
        let n = read(fd, buf.as_mut_ptr() as *mut c_void, buf.len());
        if n <= 0 || (n as usize) < buf.len() {
            break;
        }
    }
}

// ---------------------------------------------------------------------------
// Activity callbacks (called on the Android main thread; they hand work to the
// game thread and wait until it has been applied, exactly like the NDK glue).
// ---------------------------------------------------------------------------

unsafe fn cb_set_state(activity: *mut ANativeActivity, state: c_int) {
    let shared = shared_of(activity);
    let mut g = shared.inner.lock().unwrap();
    g.pending_state = state;
    shared.wake();
    while g.applied_state != g.pending_state {
        g = shared.cv.wait(g).unwrap();
    }
}

unsafe fn cb_set_window(activity: *mut ANativeActivity, window: usize) {
    let shared = shared_of(activity);
    let mut g = shared.inner.lock().unwrap();
    g.pending_window = window;
    shared.wake();
    while g.applied_window != g.pending_window {
        g = shared.cv.wait(g).unwrap();
    }
}

unsafe fn cb_set_input(activity: *mut ANativeActivity, queue: usize) {
    let shared = shared_of(activity);
    let mut g = shared.inner.lock().unwrap();
    g.pending_input = queue;
    shared.wake();
    while g.applied_input != g.pending_input {
        g = shared.cv.wait(g).unwrap();
    }
}

unsafe extern "C" fn cb_start(activity: *mut ANativeActivity) {
    cb_set_state(activity, STATE_START);
}

unsafe extern "C" fn cb_resume(activity: *mut ANativeActivity) {
    cb_set_state(activity, STATE_RESUME);
}

unsafe extern "C" fn cb_pause(activity: *mut ANativeActivity) {
    cb_set_state(activity, STATE_PAUSE);
}

unsafe extern "C" fn cb_stop(activity: *mut ANativeActivity) {
    cb_set_state(activity, STATE_STOP);
}

unsafe extern "C" fn cb_save_instance_state(
    _activity: *mut ANativeActivity,
    out_size: *mut usize,
) -> *mut c_void {
    // Nothing is persisted: a cold start always shows the main menu.
    if !out_size.is_null() {
        *out_size = 0;
    }
    ptr::null_mut()
}

unsafe extern "C" fn cb_destroy(activity: *mut ANativeActivity) {
    let raw = (*activity).instance as *const Shared;
    if raw.is_null() {
        return;
    }
    {
        let shared = &*raw;
        let mut g = shared.inner.lock().unwrap();
        g.destroyed = true;
        shared.wake();
        while !g.destroy_done {
            g = shared.cv.wait(g).unwrap();
        }
    }
    (*activity).instance = ptr::null_mut();
    drop(Arc::from_raw(raw));
}

unsafe extern "C" fn cb_focus_changed(activity: *mut ANativeActivity, focused: c_int) {
    let shared = shared_of(activity);
    if let Ok(mut g) = shared.inner.lock() {
        g.focus = focused != 0;
        shared.wake();
    }
}

unsafe extern "C" fn cb_native_window_created(
    activity: *mut ANativeActivity,
    window: *mut ANativeWindow,
) {
    cb_set_window(activity, window as usize);
}

unsafe extern "C" fn cb_native_window_destroyed(
    activity: *mut ANativeActivity,
    _window: *mut ANativeWindow,
) {
    cb_set_window(activity, 0);
}

unsafe extern "C" fn cb_native_window_redraw_needed(
    activity: *mut ANativeActivity,
    _window: *mut ANativeWindow,
) {
    let shared = shared_of(activity);
    if let Ok(mut g) = shared.inner.lock() {
        g.redraw = true;
        shared.wake();
    }
}

unsafe extern "C" fn cb_native_window_resized(
    activity: *mut ANativeActivity,
    _window: *mut ANativeWindow,
) {
    let shared = shared_of(activity);
    if let Ok(mut g) = shared.inner.lock() {
        g.resize = true;
        g.redraw = true;
        shared.wake();
    }
}

unsafe extern "C" fn cb_input_queue_created(
    activity: *mut ANativeActivity,
    queue: *mut AInputQueue,
) {
    cb_set_input(activity, queue as usize);
}

unsafe extern "C" fn cb_input_queue_destroyed(
    activity: *mut ANativeActivity,
    _queue: *mut AInputQueue,
) {
    cb_set_input(activity, 0);
}

unsafe extern "C" fn cb_content_rect_changed(activity: *mut ANativeActivity, rect: *const ARect) {
    // Capture visible content rect insets so footers and headers stay clear of
    // system gesture bars and display cutouts.
    let shared = shared_of(activity);
    if let Ok(mut g) = shared.inner.lock() {
        if !rect.is_null() {
            let r = &*rect;
            g.content_rect = Some((r.left, r.top, r.right, r.bottom));
        }
        g.redraw = true;
        shared.wake();
    }
}

unsafe extern "C" fn cb_configuration_changed(activity: *mut ANativeActivity) {
    let shared = shared_of(activity);
    if let Ok(mut g) = shared.inner.lock() {
        g.redraw = true;
        shared.wake();
    }
}

unsafe extern "C" fn cb_low_memory(activity: *mut ANativeActivity) {
    let shared = shared_of(activity);
    shared.wake();
}

// ---------------------------------------------------------------------------
// Game thread: engine + event loop
// ---------------------------------------------------------------------------

struct Engine {
    activity: *mut ANativeActivity,
    app: App,
    audio: Option<AudioPlayer>,
    renderer: Option<UiRenderer>,
    canvas: Option<Canvas>,
    /// Raw pointer to the current `ANativeWindow` (0 when there is none).
    window: usize,
    logical_h: usize,
    /// Physical surface size (window pixels) used for touch mapping.
    phys_w: i32,
    phys_h: i32,
    last_content_rect: Option<(i32, i32, i32, i32)>,
    base: Instant,
    last_frame: Option<u64>,
    dirty: bool,
    frames_presented: u64,
}

impl Engine {
    fn new(activity: *mut ANativeActivity) -> Self {
        let audio = AudioPlayer::new();
        if audio.is_none() {
            log(ANDROID_LOG_WARN, "OpenSL ES audio unavailable; running silent");
        }
        Self {
            activity,
            app: App::new(1600.0),
            audio,
            renderer: None,
            canvas: None,
            window: 0,
            logical_h: 1600,
            phys_w: LOGICAL_WIDTH as i32,
            phys_h: 1600,
            last_content_rect: None,
            base: Instant::now(),
            last_frame: None,
            dirty: true,
            frames_presented: 0,
        }
    }

    fn apply_content_rect(&mut self, rect: Option<(i32, i32, i32, i32)>) {
        if let Some(r) = rect {
            self.last_content_rect = Some(r);
        }
        let Some((_l, top, _r, bottom)) = self.last_content_rect else {
            return;
        };
        if self.phys_h <= 0 {
            return;
        }
        let scale = self.logical_h as f32 / self.phys_h as f32;
        let safe_top = (top.max(0) as f32 * scale).clamp(0.0, 140.0);
        let raw_bottom = (self.phys_h - bottom).max(0) as f32 * scale;
        let safe_bottom = raw_bottom.clamp(0.0, 180.0);
        self.app.set_insets(safe_top, safe_bottom);
        self.dirty = true;
    }

    fn drain_audio(&mut self) {
        let sounds = self.app.take_sounds();
        if let Some(audio) = &self.audio {
            if self.app.muted {
                audio.clear();
            } else {
                for ev in sounds {
                    audio.play(ev);
                }
            }
        }
    }

    fn now(&self) -> u64 {
        self.base.elapsed().as_millis() as u64
    }

    /// Attach a native window and (re)build the caches for its aspect ratio.
    ///
    /// The buffer is rendered at 720 logical pixels wide and the compositor
    /// stretches it over the whole window surface. Touch coordinates are in the
    /// same window pixel space, so dividing by the window size keeps hit-testing
    /// exactly aligned with what is on screen.
    unsafe fn init_window(&mut self, window: usize) {
        let w = window as *mut ANativeWindow;
        let pw = ANativeWindow_getWidth(w).max(1);
        let ph = ANativeWindow_getHeight(w).max(1);
        let logical_h = ((LOGICAL_WIDTH * ph as f32 / pw as f32).round() as i32)
            .clamp(MIN_LOGICAL_H, MAX_LOGICAL_H) as usize;
        let rc = ANativeWindow_setBuffersGeometry(
            w,
            LOGICAL_WIDTH as i32,
            logical_h as i32,
            WINDOW_FORMAT_RGBA_8888,
        );
        if rc != 0 {
            log(
                ANDROID_LOG_WARN,
                &format!("ANativeWindow_setBuffersGeometry failed ({rc}); using default geometry"),
            );
        }
        let need_build = match &self.renderer {
            Some(r) => r.w != LOGICAL_WIDTH as usize || r.h != logical_h,
            None => true,
        };
        if need_build {
            let t0 = Instant::now();
            self.renderer = Some(UiRenderer::new_with_insets(
                LOGICAL_WIDTH as usize,
                logical_h,
                self.app.safe_top,
                self.app.safe_bottom,
            ));
            self.canvas = Some(Canvas::new(LOGICAL_WIDTH as usize, logical_h));
            log(
                ANDROID_LOG_INFO,
                &format!(
                    "caches built in {} ms",
                    t0.elapsed().as_millis()
                ),
            );
        }
        self.window = window;
        self.logical_h = logical_h;
        self.phys_w = pw;
        self.phys_h = ph;
        self.app.set_height(logical_h as f32);
        self.apply_content_rect(None);
        self.last_frame = None;
        self.dirty = true;
        log(
            ANDROID_LOG_INFO,
            &format!(
                "window attached: physical {pw}x{ph}, logical 720x{logical_h}, geometry rc={rc}"
            ),
        );
    }

    fn detach_window(&mut self) {
        self.window = 0;
        self.last_frame = None;
    }

    fn shutdown(&mut self) {
        self.window = 0;
        self.audio = None;
        self.renderer = None;
        self.canvas = None;
    }

    fn set_activity_state(&mut self, state: c_int) {
        let now = self.now();
        match state {
            STATE_RESUME => {
                self.app.resume_from_suspend(now);
                if let Some(audio) = &self.audio {
                    audio.resume();
                }
            }
            STATE_PAUSE => {
                self.app.suspend(now);
                if let Some(audio) = &self.audio {
                    audio.clear();
                    audio.pause();
                }
                if self.app.screen == Screen::Game
                    && !matches!(self.app.phase, Phase::GameOver { .. })
                {
                    self.app.pause(now);
                }
                self.dirty = true;
            }
            STATE_STOP => {
                self.app.suspend(now);
                if let Some(audio) = &self.audio {
                    audio.clear();
                    audio.pause();
                }
                self.app.pointer_cancel();
                self.dirty = true;
            }
            _ => {}
        }
    }

    fn map_touch(&self, x: f32, y: f32) -> (f32, f32) {
        (
            x * LOGICAL_WIDTH / self.phys_w as f32,
            y * self.logical_h as f32 / self.phys_h as f32,
        )
    }

    unsafe fn handle_input(&mut self, event: *mut AInputEvent, now: u64) -> bool {
        let ty = AInputEvent_getType(event);
        if ty == AINPUT_EVENT_TYPE_MOTION {
            let action = AMotionEvent_getAction(event) & AMOTION_EVENT_ACTION_MASK;
            let x = AMotionEvent_getX(event, 0);
            let y = AMotionEvent_getY(event, 0);
            let (lx, ly) = self.map_touch(x, y);
            match action {
                AMOTION_EVENT_ACTION_DOWN => self.app.pointer_down(lx, ly, now),
                AMOTION_EVENT_ACTION_MOVE => self.app.pointer_move(lx, ly),
                AMOTION_EVENT_ACTION_UP => self.app.pointer_up(lx, ly, now),
                AMOTION_EVENT_ACTION_CANCEL => self.app.pointer_cancel(),
                _ => {}
            }
            self.dirty = true;
            true
        } else if ty == AINPUT_EVENT_TYPE_KEY {
            let key_code = AKeyEvent_getKeyCode(event);
            let action = AKeyEvent_getAction(event);
            if key_code == AKEYCODE_BACK {
                if action == AKEY_EVENT_ACTION_DOWN {
                    if self.app.handle_back(now) {
                        self.dirty = true;
                    } else {
                        // On the main menu the back key leaves the game.
                        ANativeActivity_finish(self.activity);
                    }
                }
                true
            } else {
                false
            }
        } else {
            false
        }
    }

    unsafe fn drain_input(&mut self, queue: *mut AInputQueue, now: u64) {
        let mut event: *mut AInputEvent = ptr::null_mut();
        while AInputQueue_getEvent(queue, &mut event) >= 0 {
            if event.is_null() {
                continue;
            }
            if AInputQueue_preDispatchEvent(queue, event) != 0 {
                continue;
            }
            let handled = self.handle_input(event, now);
            AInputQueue_finishEvent(queue, event, if handled { 1 } else { 0 });
        }
    }

    /// Render the current frame and present it to the window.
    fn render_and_present(&mut self, now: u64) {
        self.last_frame = Some(now);
        self.dirty = false;
        if self.window == 0 {
            return;
        }
        let (Some(renderer), Some(canvas)) = (self.renderer.as_mut(), self.canvas.as_mut()) else {
            return;
        };
        renderer.render(&self.app, canvas);
        unsafe {
            let w = self.window as *mut ANativeWindow;
            let mut buf: ANativeWindow_Buffer = std::mem::zeroed();
            let rc = ANativeWindow_lock(w, &mut buf, ptr::null_mut());
            if rc != 0 || buf.bits.is_null() {
                // The surface is not ready (or was abandoned); try again later.
                self.dirty = true;
                return;
            }
            let bw = canvas.w.min(buf.width.max(0) as usize);
            let bh = canvas.h.min(buf.height.max(0) as usize);
            let stride = buf.stride.max(0) as usize;
            if self.frames_presented == 0 {
                log(
                    ANDROID_LOG_INFO,
                    &format!(
                        "first buffer: {}x{} stride {} format {} (canvas {}x{})",
                        buf.width, buf.height, buf.stride, buf.format, canvas.w, canvas.h
                    ),
                );
            }
            if stride >= bw && bw > 0 && bh > 0 {
                let dst = buf.bits as *mut u8;
                for y in 0..bh {
                    let src_row = canvas.pixels.as_ptr().add(y * canvas.w * 4);
                    let dst_row = dst.add(y * stride * 4);
                    ptr::copy_nonoverlapping(src_row, dst_row, bw * 4);
                }
            }
            ANativeWindow_unlockAndPost(w);
            self.frames_presented += 1;
        }
    }
}

unsafe fn android_main(shared: Arc<Shared>, activity: *mut ANativeActivity) {
    let looper = ALooper_prepare(ALOOPER_PREPARE_ALLOW_NON_CALLBACKS);
    if looper.is_null() {
        log(ANDROID_LOG_ERROR, "ALooper_prepare failed");
    } else {
        // A non-null data pointer is required for "non-callback" fds.
        ALooper_addFd(
            looper,
            shared.pipe_r,
            LOOPER_ID_MAIN,
            ALOOPER_EVENT_INPUT,
            ptr::null_mut(),
            1usize as *mut c_void,
        );
    }

    {
        let mut g = shared.inner.lock().unwrap();
        g.running = true;
        shared.cv.notify_all();
    }

    let mut engine = Engine::new(activity);
    let mut cur_window = 0usize;
    let mut cur_input = 0usize;
    let mut cur_state: c_int = 0;

    loop {
        // ----- 1. Apply everything the UI thread asked for -----
        let sync = {
            let mut g = shared.inner.lock().unwrap();
            if g.destroyed {
                None
            } else {
                let cr = g.content_rect.take();
                Some((
                    g.pending_window,
                    g.pending_input,
                    g.pending_state,
                    g.redraw,
                    g.resize,
                    cr,
                ))
            }
        };
        let Some((want_window, want_input, want_state, redraw, resize, content_rect)) = sync else {
            engine.shutdown();
            let mut g = shared.inner.lock().unwrap();
            g.destroy_done = true;
            shared.cv.notify_all();
            break;
        };
        if content_rect.is_some() {
            engine.apply_content_rect(content_rect);
        }
        if redraw {
            if let Ok(mut g) = shared.inner.lock() {
                g.redraw = false;
            }
            engine.dirty = true;
        }
        if want_state != cur_state && want_state != 0 {
            cur_state = want_state;
            engine.set_activity_state(want_state);
            let mut g = shared.inner.lock().unwrap();
            g.applied_state = want_state;
            shared.cv.notify_all();
        }
        if want_window != cur_window {
            if cur_window != 0 {
                engine.detach_window();
            }
            if want_window != 0 {
                engine.init_window(want_window);
            }
            cur_window = want_window;
            let mut g = shared.inner.lock().unwrap();
            g.applied_window = want_window;
            shared.cv.notify_all();
        } else if resize {
            if let Ok(mut g) = shared.inner.lock() {
                g.resize = false;
            }
            if cur_window != 0 {
                // The surface dimensions changed (e.g. display resize or
                // rotation): recompute the buffer geometry for the new aspect.
                engine.init_window(cur_window);
            }
        }
        if want_input != cur_input {
            if cur_input != 0 {
                AInputQueue_detachLooper(cur_input as *mut AInputQueue);
            }
            if want_input != 0 && !looper.is_null() {
                AInputQueue_attachLooper(
                    want_input as *mut AInputQueue,
                    looper,
                    LOOPER_ID_INPUT,
                    ptr::null_mut(),
                    1usize as *mut c_void,
                );
            }
            cur_input = want_input;
            let mut g = shared.inner.lock().unwrap();
            g.applied_input = want_input;
            shared.cv.notify_all();
        }

        // ----- 2. Input -----
        if cur_input != 0 {
            let now = engine.now();
            engine.drain_input(cur_input as *mut AInputQueue, now);
        }

        // ----- 3. Advance the game, play audio and present a frame when needed -----
        let now = engine.now();
        engine.app.update(now);
        engine.drain_audio();
        let frame_due = cur_window != 0
            && (engine.dirty
                || (engine.app.is_animating()
                    && engine
                        .last_frame
                        .map_or(true, |t| now >= t.saturating_add(FRAME_MS))));
        if frame_due {
            engine.render_and_present(now);
        }

        // ----- 4. Sleep until input, a UI-thread command or the next frame -----
        let timeout: c_int = if cur_window == 0 {
            -1
        } else if engine.dirty {
            0
        } else if engine.app.is_animating() {
            match engine.last_frame {
                Some(t) => t
                    .saturating_add(FRAME_MS)
                    .saturating_sub(engine.now())
                    .min(FRAME_MS) as c_int,
                None => 0,
            }
        } else {
            -1
        };
        let mut out_events: c_int = 0;
        let ident = if looper.is_null() {
            std::thread::sleep(std::time::Duration::from_millis(16));
            -3
        } else {
            ALooper_pollOnce(timeout, ptr::null_mut(), &mut out_events, ptr::null_mut())
        };
        if ident == LOOPER_ID_MAIN {
            drain_pipe(shared.pipe_r);
        }
    }

    drop(engine);
}

// ---------------------------------------------------------------------------
// Entry point called by android.app.NativeActivity
// ---------------------------------------------------------------------------

/// `ANativeActivity_onCreate` - the symbol the framework looks up in
/// `libludo.so` when the activity starts.
#[no_mangle]
pub unsafe extern "C" fn ANativeActivity_onCreate(
    activity: *mut ANativeActivity,
    _saved_state: *mut c_void,
    _saved_state_size: usize,
) {
    if activity.is_null() {
        return;
    }
    let mut fds = [0 as c_int; 2];
    if pipe2(fds.as_mut_ptr(), O_NONBLOCK | O_CLOEXEC) != 0 {
        log(ANDROID_LOG_ERROR, "pipe2() failed; cannot start the game loop");
        return;
    }
    let shared = Arc::new(Shared {
        inner: Mutex::new(Inner::default()),
        cv: Condvar::new(),
        pipe_r: fds[0],
        pipe_w: fds[1],
    });

    // One strong reference is owned by the activity (released in cb_destroy).
    (*activity).instance = Arc::into_raw(shared.clone()) as *mut c_void;

    let cbs = (*activity).callbacks;
    if !cbs.is_null() {
        (*cbs).on_start = Some(cb_start);
        (*cbs).on_resume = Some(cb_resume);
        (*cbs).on_save_instance_state = Some(cb_save_instance_state);
        (*cbs).on_pause = Some(cb_pause);
        (*cbs).on_stop = Some(cb_stop);
        (*cbs).on_destroy = Some(cb_destroy);
        (*cbs).on_window_focus_changed = Some(cb_focus_changed);
        (*cbs).on_native_window_created = Some(cb_native_window_created);
        (*cbs).on_native_window_resized = Some(cb_native_window_resized);
        (*cbs).on_native_window_redraw_needed = Some(cb_native_window_redraw_needed);
        (*cbs).on_native_window_destroyed = Some(cb_native_window_destroyed);
        (*cbs).on_input_queue_created = Some(cb_input_queue_created);
        (*cbs).on_input_queue_destroyed = Some(cb_input_queue_destroyed);
        (*cbs).on_content_rect_changed = Some(cb_content_rect_changed);
        (*cbs).on_configuration_changed = Some(cb_configuration_changed);
        (*cbs).on_low_memory = Some(cb_low_memory);
    }

    // Keep the screen awake while the player is thinking about a move.
    ANativeActivity_setWindowFlags(activity, AWINDOW_FLAG_KEEP_SCREEN_ON, 0);

    let thread_shared = shared.clone();
    let act_addr = activity as usize;
    let spawned = std::thread::Builder::new()
        .name("ludo-main".to_string())
        .spawn(move || {
            android_main(thread_shared, act_addr as *mut ANativeActivity);
        });

    if spawned.is_err() {
        log(ANDROID_LOG_ERROR, "failed to spawn the game thread");
        (*activity).instance = ptr::null_mut();
        drop(Arc::from_raw(Arc::into_raw(shared.clone())));
        let cbs = (*activity).callbacks;
        if !cbs.is_null() {
            (*cbs).on_destroy = None;
        }
        return;
    }

    // Do not return to the framework until the game thread is up, so that
    // early callbacks always find a running loop.
    let mut g = shared.inner.lock().unwrap();
    while !g.running {
        g = shared.cv.wait(g).unwrap();
    }
}
