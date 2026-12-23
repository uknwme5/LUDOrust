//! Development-only smoke harness for `src/platform.rs`.
//!
//! Loads `target/release/libludo.so` on the Android device, replaces the
//! Java-backed `ANativeActivity_*` helpers plus the `ANativeWindow_*` and
//! `AInputQueue_*` calls with recording stubs, then drives a full lifecycle
//! handshake, scripted touches and captured frames.
//!
//! Usage (from the project root, on an arm64 Android device):
//!   rustc -O tools/android_smoke.rs -o build/smoke -C link-arg=-Wl,--export-dynamic
//!   cargo build --release --lib
//!   ./build/smoke target/release/libludo.so
//!
//! Frames captured through the fake window are written to `build/*.ppm`.
#![allow(non_camel_case_types, non_snake_case)]

use std::collections::VecDeque;
use std::ffi::{c_char, c_int, c_void, CString};
use std::io::Write;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};

#[repr(C)]
struct ANativeActivity {
    callbacks: *mut ANativeActivityCallbacks,
    vm: *mut c_void,
    env: *mut c_void,
    clazz: *mut c_void,
    internal_data_path: *const c_char,
    external_data_path: *const c_char,
    sdk_version: i32,
    instance: *mut c_void,
    asset_manager: *mut c_void,
    obb_path: *const c_char,
}

#[repr(C)]
struct ANativeActivityCallbacks {
    on_start: Option<unsafe extern "C" fn(*mut ANativeActivity)>,
    on_resume: Option<unsafe extern "C" fn(*mut ANativeActivity)>,
    on_save_instance_state:
        Option<unsafe extern "C" fn(*mut ANativeActivity, *mut usize) -> *mut c_void>,
    on_pause: Option<unsafe extern "C" fn(*mut ANativeActivity)>,
    on_stop: Option<unsafe extern "C" fn(*mut ANativeActivity)>,
    on_destroy: Option<unsafe extern "C" fn(*mut ANativeActivity)>,
    on_window_focus_changed: Option<unsafe extern "C" fn(*mut ANativeActivity, c_int)>,
    on_native_window_created: Option<unsafe extern "C" fn(*mut ANativeActivity, *mut c_void)>,
    on_native_window_resized: Option<unsafe extern "C" fn(*mut ANativeActivity, *mut c_void)>,
    on_native_window_redraw_needed: Option<unsafe extern "C" fn(*mut ANativeActivity, *mut c_void)>,
    on_native_window_destroyed: Option<unsafe extern "C" fn(*mut ANativeActivity, *mut c_void)>,
    on_input_queue_created: Option<unsafe extern "C" fn(*mut ANativeActivity, *mut c_void)>,
    on_input_queue_destroyed: Option<unsafe extern "C" fn(*mut ANativeActivity, *mut c_void)>,
    on_content_rect_changed: Option<unsafe extern "C" fn(*mut ANativeActivity, *const ARect)>,
    on_configuration_changed: Option<unsafe extern "C" fn(*mut ANativeActivity)>,
    on_low_memory: Option<unsafe extern "C" fn(*mut ANativeActivity)>,
}

#[repr(C)]
struct ARect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct ANativeWindow_Buffer {
    width: i32,
    height: i32,
    stride: i32,
    format: i32,
    bits: *mut c_void,
    reserved: [u32; 6],
}

extern "C" {
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}

static POSTS: AtomicU64 = AtomicU64::new(0);
static FINISH_CALLS: AtomicU64 = AtomicU64::new(0);
static HANDLED_EVENTS: AtomicU64 = AtomicU64::new(0);

fn geom() -> &'static Mutex<(i32, i32, i32)> {
    static G: OnceLock<Mutex<(i32, i32, i32)>> = OnceLock::new();
    G.get_or_init(|| Mutex::new((720, 1600, 1)))
}

fn framebuffer() -> &'static Mutex<Vec<u8>> {
    static F: OnceLock<Mutex<Vec<u8>>> = OnceLock::new();
    F.get_or_init(|| Mutex::new(Vec::new()))
}

#[derive(Clone, Copy)]
struct FakeEvent {
    kind: i32,
    action: i32,
    code: i32,
    x: f32,
    y: f32,
}

fn events() -> &'static Mutex<VecDeque<FakeEvent>> {
    static E: OnceLock<Mutex<VecDeque<FakeEvent>>> = OnceLock::new();
    E.get_or_init(|| Mutex::new(VecDeque::new()))
}

// ---- interposed platform stubs -------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn ANativeActivity_setWindowFlags(_a: *mut c_void, add: u32, rem: u32) {
    println!("[stub] setWindowFlags(add={add:#x}, remove={rem:#x})");
}

#[no_mangle]
pub unsafe extern "C" fn ANativeActivity_finish(_a: *mut c_void) {
    FINISH_CALLS.fetch_add(1, Ordering::SeqCst);
    println!("[stub] ANativeActivity_finish called");
}

#[no_mangle]
pub unsafe extern "C" fn ANativeWindow_setBuffersGeometry(
    _w: *mut c_void,
    width: i32,
    height: i32,
    format: i32,
) -> c_int {
    println!("[stub] setBuffersGeometry({width}, {height}, {format})");
    *geom().lock().unwrap() = (width, height, format);
    0
}

#[no_mangle]
pub unsafe extern "C" fn ANativeWindow_getWidth(_w: *mut c_void) -> c_int {
    1080
}

#[no_mangle]
pub unsafe extern "C" fn ANativeWindow_getHeight(_w: *mut c_void) -> c_int {
    2400
}

#[no_mangle]
pub unsafe extern "C" fn ANativeWindow_lock(
    _w: *mut c_void,
    out: *mut ANativeWindow_Buffer,
    _dirty: *mut ARect,
) -> c_int {
    let (w, h, _f) = *geom().lock().unwrap();
    let mut fb = framebuffer().lock().unwrap();
    let need = (w * h * 4) as usize;
    if fb.len() < need {
        fb.resize(need, 0);
    }
    (*out).width = w;
    (*out).height = h;
    (*out).stride = w;
    (*out).format = 1;
    (*out).bits = fb.as_mut_ptr() as *mut c_void;
    0
}

#[no_mangle]
pub unsafe extern "C" fn ANativeWindow_unlockAndPost(_w: *mut c_void) -> c_int {
    POSTS.fetch_add(1, Ordering::SeqCst);
    0
}

#[no_mangle]
pub unsafe extern "C" fn AInputQueue_attachLooper(
    _q: *mut c_void,
    _looper: *mut c_void,
    ident: c_int,
    _cb: *mut c_void,
    _data: *mut c_void,
) {
    println!("[stub] AInputQueue_attachLooper(ident={ident})");
}

#[no_mangle]
pub unsafe extern "C" fn AInputQueue_detachLooper(_q: *mut c_void) {
    println!("[stub] AInputQueue_detachLooper");
}

#[no_mangle]
pub unsafe extern "C" fn AInputQueue_getEvent(
    _q: *mut c_void,
    out: *mut *mut c_void,
) -> c_int {
    let ev = events().lock().unwrap().pop_front();
    match ev {
        Some(ev) => {
            *out = Box::into_raw(Box::new(ev)) as *mut c_void;
            0
        }
        None => {
            *out = ptr::null_mut();
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn AInputQueue_preDispatchEvent(_q: *mut c_void, _ev: *mut c_void) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn AInputQueue_finishEvent(
    _q: *mut c_void,
    ev: *mut c_void,
    handled: c_int,
) {
    let ev = Box::from_raw(ev as *mut FakeEvent);
    if handled != 0 {
        HANDLED_EVENTS.fetch_add(1, Ordering::SeqCst);
    }
    println!(
        "[stub] finishEvent(kind={}, action={}, handled={})",
        ev.kind, ev.action, handled
    );
}

#[no_mangle]
pub unsafe extern "C" fn AInputEvent_getType(ev: *const c_void) -> c_int {
    (*(ev as *const FakeEvent)).kind
}

#[no_mangle]
pub unsafe extern "C" fn AKeyEvent_getAction(ev: *const c_void) -> c_int {
    (*(ev as *const FakeEvent)).action
}

#[no_mangle]
pub unsafe extern "C" fn AKeyEvent_getKeyCode(ev: *const c_void) -> c_int {
    (*(ev as *const FakeEvent)).code
}

#[no_mangle]
pub unsafe extern "C" fn AMotionEvent_getAction(ev: *const c_void) -> c_int {
    (*(ev as *const FakeEvent)).action
}

#[no_mangle]
pub unsafe extern "C" fn AMotionEvent_getX(ev: *const c_void, _idx: usize) -> f32 {
    (*(ev as *const FakeEvent)).x
}

#[no_mangle]
pub unsafe extern "C" fn AMotionEvent_getY(ev: *const c_void, _idx: usize) -> f32 {
    (*(ev as *const FakeEvent)).y
}

// ---- helpers --------------------------------------------------------------

fn save_ppm(path: &str, fb: &[u8], w: usize, h: usize) {
    let mut f = std::fs::File::create(path).expect("create ppm");
    write!(f, "P6\n{w} {h}\n255\n").unwrap();
    let mut rgb = Vec::with_capacity(w * h * 3);
    for px in fb[..w * h * 4].chunks_exact(4) {
        rgb.extend_from_slice(&px[..3]);
    }
    f.write_all(&rgb).unwrap();
    println!("[harness] wrote {path}");
}

fn stats(fb: &[u8], w: usize, h: usize) -> (u64, u64, u64) {
    let mut n = 0u64;
    let mut nonblack = 0u64;
    let mut alpha_ok = 0u64;
    for px in fb[..w * h * 4].chunks_exact(4) {
        n += 1;
        if px[0] as u32 + px[1] as u32 + px[2] as u32 > 24 {
            nonblack += 1;
        }
        if px[3] == 255 {
            alpha_ok += 1;
        }
    }
    (n, nonblack, alpha_ok)
}

/// Snapshot a copy of the most recent presented frame.
fn snapshot(w: usize, h: usize) -> Vec<u8> {
    framebuffer().lock().unwrap()[..w * h * 4].to_vec()
}

fn pixels_differ(a: &[u8], b: &[u8]) -> usize {
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .filter(|(p, q)| p[..3] != q[..3])
        .count()
}

unsafe fn wake(cbs: &ANativeActivityCallbacks, act: *mut ANativeActivity) {
    (cbs.on_low_memory.unwrap())(act);
}

unsafe fn tap(cbs: &ANativeActivityCallbacks, act: *mut ANativeActivity, lx: f32, ly: f32) {
    // Logical (720 wide) -> physical (1080 x 2400) coordinates.
    let px = lx * 1080.0 / 720.0;
    let py = ly * 2400.0 / 1600.0;
    {
        let mut q = events().lock().unwrap();
        for action in [0, 1] {
            q.push_back(FakeEvent { kind: 2, action, code: 0, x: px, y: py });
        }
    }
    wake(cbs, act);
}

unsafe fn key(cbs: &ANativeActivityCallbacks, act: *mut ANativeActivity, code: i32, action: i32) {
    events().lock().unwrap().push_back(FakeEvent {
        kind: 1,
        action,
        code,
        x: 0.0,
        y: 0.0,
    });
    wake(cbs, act);
}

fn wait_for_posts(target: u64, timeout_ms: u64) -> bool {
    let start = Instant::now();
    while POSTS.load(Ordering::SeqCst) < target {
        if start.elapsed() > Duration::from_millis(timeout_ms) {
            return false;
        }
        sleep(Duration::from_millis(10));
    }
    true
}

fn main() {
    unsafe {
        let so = std::env::args().nth(1).unwrap_or_else(|| "target/release/libludo.so".into());
        let handle = dlopen(CString::new(so.as_str()).unwrap().as_ptr(), 2);
        if handle.is_null() {
            let err = std::ffi::CStr::from_ptr(dlerror()).to_string_lossy().into_owned();
            panic!("dlopen failed: {err}");
        }
        let sym = dlsym(handle, CString::new("ANativeActivity_onCreate").unwrap().as_ptr());
        if sym.is_null() {
            panic!("ANativeActivity_onCreate not found");
        }
        let on_create: unsafe extern "C" fn(*mut ANativeActivity, *mut c_void, usize) =
            std::mem::transmute(sym);

        let mut cbs: ANativeActivityCallbacks = std::mem::zeroed();
        let mut act = ANativeActivity {
            callbacks: &mut cbs,
            vm: ptr::null_mut(),
            env: ptr::null_mut(),
            clazz: ptr::null_mut(),
            internal_data_path: ptr::null(),
            external_data_path: ptr::null(),
            sdk_version: 33,
            instance: ptr::null_mut(),
            asset_manager: ptr::null_mut(),
            obb_path: ptr::null(),
        };

        let t = Instant::now();
        on_create(&mut act, ptr::null_mut(), 0);
        println!("[harness] on_create returned in {:?}; instance={:?}", t.elapsed(), act.instance);
        assert!(cbs.on_start.is_some() && cbs.on_destroy.is_some());
        let cbs_ptr: *mut ANativeActivityCallbacks = &mut cbs;
        let cbs = &*cbs_ptr;
        let actp: *mut ANativeActivity = &mut act;

        // --- first launch: start -> resume -> window ----------------------------
        let t = Instant::now();
        (cbs.on_start.unwrap())(actp);
        println!("[harness] on_start applied in {:?}", t.elapsed());
        (cbs.on_resume.unwrap())(actp);
        (cbs.on_input_queue_created.unwrap())(actp, 0x2000usize as *mut c_void);

        let win = 0x1000usize as *mut c_void;
        let t = Instant::now();
        (cbs.on_native_window_created.unwrap())(actp, win);
        println!("[harness] on_window_created applied in {:?} (caches built)", t.elapsed());
        assert_eq!(*geom().lock().unwrap(), (720, 1600, 1));

        assert!(wait_for_posts(1, 3000), "no frame presented");
        sleep(Duration::from_millis(150));
        let menu_frame = snapshot(720, 1600);
        let (n, nonblack, alpha_ok) = stats(&menu_frame, 720, 1600);
        println!("[harness] menu frame: pixels={n}, nonblack={nonblack}, alpha255={alpha_ok}, posts={}", POSTS.load(Ordering::SeqCst));
        assert!(nonblack > n / 2 && alpha_ok == n);
        save_ppm("build/harness_01_menu.ppm", &menu_frame, 720, 1600);
        let posts_static = POSTS.load(Ordering::SeqCst);
        sleep(Duration::from_millis(300));
        assert_eq!(POSTS.load(Ordering::SeqCst), posts_static, "static menu kept rendering");
        println!("[harness] static menu does not waste frames: OK");

        // --- touch: PLAY VS CPU --------------------------------------------------
        let before = POSTS.load(Ordering::SeqCst);
        tap(cbs, actp, 360.0, 1073.6);
        assert!(wait_for_posts(before + 2, 2000), "game screen did not start rendering");
        sleep(Duration::from_millis(700));
        let game_roll = snapshot(720, 1600);
        println!("[harness] game frame differs from menu in {} pixels (posts={})", pixels_differ(&menu_frame, &game_roll), POSTS.load(Ordering::SeqCst));
        assert!(pixels_differ(&menu_frame, &game_roll) > 100_000);
        save_ppm("build/harness_02_game_roll.ppm", &game_roll, 720, 1600);

        // --- touch: roll the dice, let the turn flow run --------------------------
        let before = POSTS.load(Ordering::SeqCst);
        tap(cbs, actp, 360.0, 1248.0);
        sleep(Duration::from_millis(2600));
        let after_roll = snapshot(720, 1600);
        println!("[harness] after rolling: posts {} -> {}, diff vs pre-roll frame {} px", before, POSTS.load(Ordering::SeqCst), pixels_differ(&game_roll, &after_roll));
        assert!(POSTS.load(Ordering::SeqCst) > before, "no animation frames after roll");
        save_ppm("build/harness_03_game_progress.ppm", &after_roll, 720, 1600);

        // --- touch: menu button -> pause overlay -> BACK resumes ------------------
        tap(cbs, actp, 646.0, 85.0);
        sleep(Duration::from_millis(200));
        let paused_frame = snapshot(720, 1600);
        save_ppm("build/harness_04_paused.ppm", &paused_frame, 720, 1600);
        let frozen_posts = POSTS.load(Ordering::SeqCst);
        sleep(Duration::from_millis(250));
        assert_eq!(POSTS.load(Ordering::SeqCst), frozen_posts, "pause overlay should be static");

        key(cbs, actp, 4, 0); // BACK down: resume
        sleep(Duration::from_millis(350));
        let resumed_frame = snapshot(720, 1600);
        println!("[harness] BACK on pause overlay changed {} px", pixels_differ(&paused_frame, &resumed_frame));
        assert!(pixels_differ(&paused_frame, &resumed_frame) > 100_000);
        assert_eq!(FINISH_CALLS.load(Ordering::SeqCst), 0);

        key(cbs, actp, 4, 0); // BACK again: pause
        sleep(Duration::from_millis(200));
        let paused_again = snapshot(720, 1600);
        assert!(pixels_differ(&resumed_frame, &paused_again) > 100_000);
        println!("[harness] BACK on game opens the pause overlay: OK");

        // --- touch: RESUME, then pause and QUIT TO MENU ----------------------------
        tap(cbs, actp, 360.0, 757.5);
        sleep(Duration::from_millis(300));
        tap(cbs, actp, 646.0, 85.0);
        sleep(Duration::from_millis(200));
        tap(cbs, actp, 360.0, 918.5);
        sleep(Duration::from_millis(250));
        let back_to_menu = snapshot(720, 1600);
        let diff = pixels_differ(&menu_frame, &back_to_menu);
        println!("[harness] quit-to-menu differs from original menu in {diff} px");
        assert_eq!(diff, 0, "menu should be pixel-identical after quitting");
        save_ppm("build/harness_05_menu_again.ppm", &back_to_menu, 720, 1600);

        // --- BACK on the main menu asks the activity to finish --------------------
        key(cbs, actp, 4, 0);
        sleep(Duration::from_millis(100));
        assert_eq!(FINISH_CALLS.load(Ordering::SeqCst), 1, "BACK on menu should finish the activity");
        println!("[harness] BACK on menu -> ANativeActivity_finish: OK (handled events: {})", HANDLED_EVENTS.load(Ordering::SeqCst));

        // --- resize / redraw while idle -------------------------------------------
        let before = POSTS.load(Ordering::SeqCst);
        (cbs.on_native_window_resized.unwrap())(actp, win);
        (cbs.on_native_window_redraw_needed.unwrap())(actp, win);
        let rect = ARect { left: 0, top: 0, right: 1080, bottom: 2400 };
        (cbs.on_content_rect_changed.unwrap())(actp, &rect);
        (cbs.on_configuration_changed.unwrap())(actp);
        (cbs.on_window_focus_changed.unwrap())(actp, 1);
        assert!(wait_for_posts(before + 1, 2000), "resize/redraw did not repaint");
        sleep(Duration::from_millis(120));
        println!("[harness] resize + redraw repainted: OK ({before} -> {})", POSTS.load(Ordering::SeqCst));

        // --- background / foreground cycle ----------------------------------------
        let t = Instant::now();
        (cbs.on_pause.unwrap())(actp);
        (cbs.on_stop.unwrap())(actp);
        (cbs.on_window_focus_changed.unwrap())(actp, 0);
        (cbs.on_native_window_destroyed.unwrap())(actp, win);
        (cbs.on_input_queue_destroyed.unwrap())(actp, 0x2000usize as *mut c_void);
        println!("[harness] pause/stop/window/input-destroyed applied in {:?}", t.elapsed());
        // Duplicate pause/stop must not deadlock.
        (cbs.on_pause.unwrap())(actp);
        (cbs.on_stop.unwrap())(actp);

        let t = Instant::now();
        (cbs.on_start.unwrap())(actp);
        (cbs.on_resume.unwrap())(actp);
        (cbs.on_input_queue_created.unwrap())(actp, 0x2000usize as *mut c_void);
        (cbs.on_native_window_created.unwrap())(actp, win);
        println!("[harness] restart/resume/input/window applied in {:?}", t.elapsed());
        let before = POSTS.load(Ordering::SeqCst);
        (cbs.on_native_window_redraw_needed.unwrap())(actp, win);
        assert!(wait_for_posts(before + 1, 2000), "no repaint after returning to foreground");
        println!("[harness] foreground redraw: OK");

        let mut out_size: usize = 12345;
        let saved = (cbs.on_save_instance_state.unwrap())(actp, &mut out_size);
        assert!(saved.is_null() && out_size == 0);

        // --- finish ----------------------------------------------------------------
        let t = Instant::now();
        (cbs.on_destroy.unwrap())(actp);
        println!("[harness] on_destroy applied in {:?}; instance now {:?}", t.elapsed(), act.instance);
        assert!(act.instance.is_null());
        // A second destroy must be a harmless no-op (null instance).
        (cbs.on_destroy.unwrap())(actp);
        println!(
            "[harness] ALL CHECKS PASSED, total posts={}, handled input events={}",
            POSTS.load(Ordering::SeqCst),
            HANDLED_EVENTS.load(Ordering::SeqCst)
        );
    }
}
