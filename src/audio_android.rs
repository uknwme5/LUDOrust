//! Android OpenSL ES backend for synthesized sound effects.
//!
//! Uses a tiny ping-pong PCM buffer queue (22.05 kHz, 16-bit mono) driven by
//! [`AudioMixer`]. Works from Android 7.0 (API 24) through Android 15 with zero
//! third-party crates and zero audio files.

#![allow(non_camel_case_types, non_snake_case, dead_code)]

use std::ffi::c_void;
use std::ptr;
use std::sync::{Arc, Mutex};

use crate::audio::{AudioMixer, SoundEvent};

const SL_RESULT_SUCCESS: u32 = 0;
const SL_PLAYSTATE_PAUSED: u32 = 2;
const SL_PLAYSTATE_PLAYING: u32 = 3;
const SL_DATALOCATOR_OUTPUTMIX: u32 = 0x0000_0004;
const SL_DATALOCATOR_ANDROIDSIMPLEBUFFERQUEUE: u32 = 0x8000_07BD;
const SL_DATAFORMAT_PCM: u32 = 0x0000_0002;
const SL_PCMSAMPLEFORMAT_FIXED_16: u32 = 0x0010;
const SL_BYTEORDER_LITTLEENDIAN: u32 = 0x0000_0002;
const SL_SPEAKER_FRONT_CENTER: u32 = 0x0000_0004;
const SL_SAMPLINGRATE_22_05: u32 = 22_050_000; // milliHertz

const BUF_FRAMES: usize = 512; // ~23 ms latency per buffer
const NUM_BUFS: usize = 2;

type SLresult = u32;
type SLuint32 = u32;
type SLboolean = u32;
type SLInterfaceID = *const c_void;

#[repr(C)]
struct SLDataLocator_OutputMix {
    locator_type: SLuint32,
    output_mix: *const *const SLObjectItf_,
}

#[repr(C)]
struct SLDataLocator_AndroidSimpleBufferQueue {
    locator_type: SLuint32,
    num_buffers: SLuint32,
}

#[repr(C)]
struct SLDataFormat_PCM {
    format_type: SLuint32,
    num_channels: SLuint32,
    samples_per_sec: SLuint32,
    bits_per_sample: SLuint32,
    container_size: SLuint32,
    channel_mask: SLuint32,
    endianness: SLuint32,
}

#[repr(C)]
struct SLDataSource {
    locator: *mut c_void,
    format: *mut c_void,
}

#[repr(C)]
struct SLDataSink {
    locator: *mut c_void,
    format: *mut c_void,
}

#[repr(C)]
struct SLObjectItf_ {
    realize: unsafe extern "C" fn(*const *const SLObjectItf_, SLboolean) -> SLresult,
    resume: unsafe extern "C" fn(*const *const SLObjectItf_, SLboolean) -> SLresult,
    get_state: unsafe extern "C" fn(*const *const SLObjectItf_, *mut SLuint32) -> SLresult,
    get_interface:
        unsafe extern "C" fn(*const *const SLObjectItf_, SLInterfaceID, *mut *mut c_void) -> SLresult,
    register_callback: *const c_void,
    abort_async_operation: *const c_void,
    destroy: unsafe extern "C" fn(*const *const SLObjectItf_),
    set_priority: *const c_void,
    get_priority: *const c_void,
    set_loss_of_control_interfaces: *const c_void,
}

#[repr(C)]
struct SLEngineItf_ {
    create_led_device: *const c_void,
    create_vibra_device: *const c_void,
    create_audio_player: unsafe extern "C" fn(
        *const *const SLEngineItf_,
        *mut *const *const SLObjectItf_,
        *mut SLDataSource,
        *mut SLDataSink,
        SLuint32,
        *const SLInterfaceID,
        *const SLboolean,
    ) -> SLresult,
    create_audio_recorder: *const c_void,
    create_midi_player: *const c_void,
    create_listener: *const c_void,
    create_3d_group: *const c_void,
    create_output_mix: unsafe extern "C" fn(
        *const *const SLEngineItf_,
        *mut *const *const SLObjectItf_,
        SLuint32,
        *const SLInterfaceID,
        *const SLboolean,
    ) -> SLresult,
}

#[repr(C)]
struct SLPlayItf_ {
    set_play_state: unsafe extern "C" fn(*const *const SLPlayItf_, SLuint32) -> SLresult,
    get_play_state: unsafe extern "C" fn(*const *const SLPlayItf_, *mut SLuint32) -> SLresult,
}

type BufferQueueCallback =
    unsafe extern "C" fn(*const *const SLAndroidSimpleBufferQueueItf_, *mut c_void);

#[repr(C)]
struct SLAndroidSimpleBufferQueueItf_ {
    enqueue: unsafe extern "C" fn(
        *const *const SLAndroidSimpleBufferQueueItf_,
        *const c_void,
        SLuint32,
    ) -> SLresult,
    clear: unsafe extern "C" fn(*const *const SLAndroidSimpleBufferQueueItf_) -> SLresult,
    get_state: *const c_void,
    register_callback: unsafe extern "C" fn(
        *const *const SLAndroidSimpleBufferQueueItf_,
        BufferQueueCallback,
        *mut c_void,
    ) -> SLresult,
}

#[link(name = "OpenSLES")]
extern "C" {
    static SL_IID_ENGINE: SLInterfaceID;
    static SL_IID_PLAY: SLInterfaceID;
    static SL_IID_ANDROIDSIMPLEBUFFERQUEUE: SLInterfaceID;

    fn slCreateEngine(
        engine: *mut *const *const SLObjectItf_,
        num_options: SLuint32,
        engine_options: *const c_void,
        num_interfaces: SLuint32,
        interface_ids: *const SLInterfaceID,
        interface_required: *const SLboolean,
    ) -> SLresult;
}

struct SharedAudio {
    mixer: Mutex<AudioMixer>,
    buffers: Mutex<[[i16; BUF_FRAMES]; NUM_BUFS]>,
    next_buf: Mutex<usize>,
}

unsafe extern "C" fn bq_callback(
    bq: *const *const SLAndroidSimpleBufferQueueItf_,
    context: *mut c_void,
) {
    if context.is_null() {
        return;
    }
    let shared = &*(context as *const SharedAudio);
    let idx = {
        let mut nb = match shared.next_buf.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let cur = *nb;
        *nb = (cur + 1) % NUM_BUFS;
        cur
    };
    let mut bufs = match shared.buffers.lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    let out = &mut bufs[idx];
    if let Ok(mut mixer) = shared.mixer.lock() {
        mixer.fill_buffer(out);
    } else {
        out.fill(0);
    }
    let ptr = out.as_ptr() as *const c_void;
    let bytes = (BUF_FRAMES * std::mem::size_of::<i16>()) as SLuint32;
    drop(bufs);
    ((**bq).enqueue)(bq, ptr, bytes);
}

pub struct AudioPlayer {
    engine_obj: *const *const SLObjectItf_,
    mix_obj: *const *const SLObjectItf_,
    player_obj: *const *const SLObjectItf_,
    play_itf: *const *const SLPlayItf_,
    bq_itf: *const *const SLAndroidSimpleBufferQueueItf_,
    shared: Arc<SharedAudio>,
    ctx_raw: *const SharedAudio,
}

unsafe impl Send for AudioPlayer {}

impl AudioPlayer {
    pub fn new() -> Option<Self> {
        unsafe {
            let mut engine_obj: *const *const SLObjectItf_ = ptr::null();
            if slCreateEngine(&mut engine_obj, 0, ptr::null(), 0, ptr::null(), ptr::null())
                != SL_RESULT_SUCCESS
                || engine_obj.is_null()
            {
                return None;
            }
            if ((**engine_obj).realize)(engine_obj, 0) != SL_RESULT_SUCCESS {
                ((**engine_obj).destroy)(engine_obj);
                return None;
            }
            let mut engine_raw: *mut c_void = ptr::null_mut();
            if ((**engine_obj).get_interface)(engine_obj, SL_IID_ENGINE, &mut engine_raw)
                != SL_RESULT_SUCCESS
                || engine_raw.is_null()
            {
                ((**engine_obj).destroy)(engine_obj);
                return None;
            }
            let engine_itf = engine_raw as *const *const SLEngineItf_;

            let mut mix_obj: *const *const SLObjectItf_ = ptr::null();
            if ((**engine_itf).create_output_mix)(
                engine_itf,
                &mut mix_obj,
                0,
                ptr::null(),
                ptr::null(),
            ) != SL_RESULT_SUCCESS
                || mix_obj.is_null()
            {
                ((**engine_obj).destroy)(engine_obj);
                return None;
            }
            if ((**mix_obj).realize)(mix_obj, 0) != SL_RESULT_SUCCESS {
                ((**mix_obj).destroy)(mix_obj);
                ((**engine_obj).destroy)(engine_obj);
                return None;
            }

            let mut loc_bq = SLDataLocator_AndroidSimpleBufferQueue {
                locator_type: SL_DATALOCATOR_ANDROIDSIMPLEBUFFERQUEUE,
                num_buffers: NUM_BUFS as SLuint32,
            };
            let mut format_pcm = SLDataFormat_PCM {
                format_type: SL_DATAFORMAT_PCM,
                num_channels: 1,
                samples_per_sec: SL_SAMPLINGRATE_22_05,
                bits_per_sample: SL_PCMSAMPLEFORMAT_FIXED_16,
                container_size: SL_PCMSAMPLEFORMAT_FIXED_16,
                channel_mask: SL_SPEAKER_FRONT_CENTER,
                endianness: SL_BYTEORDER_LITTLEENDIAN,
            };
            let mut source = SLDataSource {
                locator: &mut loc_bq as *mut _ as *mut c_void,
                format: &mut format_pcm as *mut _ as *mut c_void,
            };
            let mut loc_mix = SLDataLocator_OutputMix {
                locator_type: SL_DATALOCATOR_OUTPUTMIX,
                output_mix: mix_obj,
            };
            let mut sink = SLDataSink {
                locator: &mut loc_mix as *mut _ as *mut c_void,
                format: ptr::null_mut(),
            };

            let ids = [SL_IID_ANDROIDSIMPLEBUFFERQUEUE];
            let req = [1u32];
            let mut player_obj: *const *const SLObjectItf_ = ptr::null();
            if ((**engine_itf).create_audio_player)(
                engine_itf,
                &mut player_obj,
                &mut source,
                &mut sink,
                ids.len() as SLuint32,
                ids.as_ptr(),
                req.as_ptr(),
            ) != SL_RESULT_SUCCESS
                || player_obj.is_null()
            {
                ((**mix_obj).destroy)(mix_obj);
                ((**engine_obj).destroy)(engine_obj);
                return None;
            }
            if ((**player_obj).realize)(player_obj, 0) != SL_RESULT_SUCCESS {
                ((**player_obj).destroy)(player_obj);
                ((**mix_obj).destroy)(mix_obj);
                ((**engine_obj).destroy)(engine_obj);
                return None;
            }

            let mut play_raw: *mut c_void = ptr::null_mut();
            let mut bq_raw: *mut c_void = ptr::null_mut();
            if ((**player_obj).get_interface)(player_obj, SL_IID_PLAY, &mut play_raw)
                != SL_RESULT_SUCCESS
                || play_raw.is_null()
                || ((**player_obj).get_interface)(
                    player_obj,
                    SL_IID_ANDROIDSIMPLEBUFFERQUEUE,
                    &mut bq_raw,
                ) != SL_RESULT_SUCCESS
                || bq_raw.is_null()
            {
                ((**player_obj).destroy)(player_obj);
                ((**mix_obj).destroy)(mix_obj);
                ((**engine_obj).destroy)(engine_obj);
                return None;
            }

            let play_itf = play_raw as *const *const SLPlayItf_;
            let bq_itf = bq_raw as *const *const SLAndroidSimpleBufferQueueItf_;

            let shared = Arc::new(SharedAudio {
                mixer: Mutex::new(AudioMixer::new()),
                buffers: Mutex::new([[0i16; BUF_FRAMES]; NUM_BUFS]),
                next_buf: Mutex::new(0),
            });
            let ctx_raw = Arc::into_raw(shared.clone());

            if ((**bq_itf).register_callback)(bq_itf, bq_callback, ctx_raw as *mut c_void)
                != SL_RESULT_SUCCESS
            {
                drop(Arc::from_raw(ctx_raw));
                ((**player_obj).destroy)(player_obj);
                ((**mix_obj).destroy)(mix_obj);
                ((**engine_obj).destroy)(engine_obj);
                return None;
            }

            // Prime both ping-pong buffers with silence and start playback.
            let bytes = (BUF_FRAMES * std::mem::size_of::<i16>()) as SLuint32;
            if let Ok(bufs) = shared.buffers.lock() {
                for b in bufs.iter() {
                    ((**bq_itf).enqueue)(bq_itf, b.as_ptr() as *const c_void, bytes);
                }
            }
            ((**play_itf).set_play_state)(play_itf, SL_PLAYSTATE_PLAYING);

            Some(Self {
                engine_obj,
                mix_obj,
                player_obj,
                play_itf,
                bq_itf,
                shared,
                ctx_raw,
            })
        }
    }

    pub fn play(&self, event: SoundEvent) {
        if let Ok(mut mixer) = self.shared.mixer.lock() {
            mixer.trigger(event);
        }
    }

    pub fn clear(&self) {
        if let Ok(mut mixer) = self.shared.mixer.lock() {
            mixer.clear();
        }
    }

    pub fn pause(&self) {
        unsafe {
            ((**self.play_itf).set_play_state)(self.play_itf, SL_PLAYSTATE_PAUSED);
        }
    }

    pub fn resume(&self) {
        unsafe {
            ((**self.play_itf).set_play_state)(self.play_itf, SL_PLAYSTATE_PLAYING);
        }
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        unsafe {
            ((**self.play_itf).set_play_state)(self.play_itf, SL_PLAYSTATE_PAUSED);
            ((**self.bq_itf).clear)(self.bq_itf);
            ((**self.player_obj).destroy)(self.player_obj);
            ((**self.mix_obj).destroy)(self.mix_obj);
            ((**self.engine_obj).destroy)(self.engine_obj);
            if !self.ctx_raw.is_null() {
                drop(Arc::from_raw(self.ctx_raw));
            }
        }
    }
}
