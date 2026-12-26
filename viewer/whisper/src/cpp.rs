//! Whisper on the graphics card (Vulkan) or the processor, with whisper.cpp.

use std::ffi::{c_int, c_void};
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use whisper_rs::whisper_rs_sys as sys;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState};

use crate::{Engine, Error, Progress, Result};

/// So many equal segments in a row are not speech any more.
const LOOP: usize = 8;
const SAMPLES_PER_SECOND: f64 = 16_000.0;
/// How often a stop is noticed within a stretch.
const PAUSE: Duration = Duration::from_millis(500);

pub struct Cpp {
    context: WhisperContext,
    graphics: Option<String>,
}

/// The graphics card to use: its number for whisper.cpp and its name. One of its own is better
/// than the one built into the processor.
fn card() -> Option<(c_int, String)> {
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    crate::vulkan::keep();
    // SAFETY: the devices exist until the program ends, and so do their descriptions.
    let all = unsafe {
        (0..sys::ggml_backend_dev_count()).map(|i| {
            let device = sys::ggml_backend_dev_get(i);
            let name = std::ffi::CStr::from_ptr(sys::ggml_backend_dev_description(device));
            (sys::ggml_backend_dev_type(device), name.to_string_lossy().into_owned())
        })
    };
    let own = sys::ggml_backend_dev_type_GGML_BACKEND_DEVICE_TYPE_GPU;
    let shared = sys::ggml_backend_dev_type_GGML_BACKEND_DEVICE_TYPE_IGPU;
    // whisper.cpp counts only these.
    let cards: Vec<_> = all.filter(|(kind, _)| *kind == own || *kind == shared).collect();
    let best = cards.iter().position(|(kind, _)| *kind == own).or(if cards.is_empty() { None } else { Some(0) })?;
    Some((best as c_int, cards[best].1.clone()))
}

fn other(e: impl std::fmt::Display) -> Error {
    Error::Other(e.to_string())
}

/// What the callbacks get to see. whisper.cpp calls both on the thread that started it.
struct Watch<'a, 'b> {
    report: &'a mut (dyn FnMut(Progress) -> bool + 'b),
    duration: f64,
    done: f64,
    asked: Instant,
    stopped: bool,
}

impl Watch<'_, '_> {
    fn tell(&mut self, text: &str) {
        self.asked = Instant::now();
        let go_on = (self.report)(Progress { done: self.done, text });
        self.stopped |= !go_on;
    }
}

unsafe extern "C" fn on_segments(_: *mut sys::whisper_context, state: *mut sys::whisper_state, new: c_int, watch: *mut c_void) {
    // SAFETY: `watch` is the Watch that `attempt` keeps alive during the call, and nothing else
    // uses it meanwhile. The segments exist, and their texts live as long as the state.
    unsafe {
        let watch = &mut *watch.cast::<Watch>();
        let count = sys::whisper_full_n_segments_from_state(state);
        let mut text = String::new();
        for i in (count - new).max(0)..count {
            let part = sys::whisper_full_get_segment_text_from_state(state, i);
            text += &std::ffi::CStr::from_ptr(part).to_string_lossy();
            let end = sys::whisper_full_get_segment_t1_from_state(state, i) as f64 / 100.0;
            watch.done = (end / watch.duration).clamp(watch.done, 1.0);
        }
        watch.tell(text.trim());
    }
}

unsafe extern "C" fn should_stop(watch: *mut c_void) -> bool {
    // SAFETY: as above.
    let watch = unsafe { &mut *watch.cast::<Watch>() };
    if !watch.stopped && watch.asked.elapsed() > PAUSE {
        watch.tell("");
    }
    watch.stopped
}

/// The instructions that whisper.cpp was built for.
fn can_run() -> bool {
    #[cfg(target_arch = "x86_64")]
    return is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("fma")
        && is_x86_feature_detected!("f16c")
        && is_x86_feature_detected!("bmi2");
    #[cfg(not(target_arch = "x86_64"))]
    true
}

impl Cpp {
    pub fn load(model: &Path, graphics: bool) -> Result<Self> {
        if !can_run() {
            return Err(Error::Unsupported);
        }
        whisper_rs::install_logging_hooks(); // without a logger: silence
        let open = |params: WhisperContextParameters| WhisperContext::new_with_params(model, params).map_err(other);
        if graphics && let Some((number, name)) = card() {
            let mut params = WhisperContextParameters::default();
            params.use_gpu(true).gpu_device(number).flash_attn(true);
            // The state takes the rest of the memory. If something does not fit, the processor has to do.
            if let Ok(context) = open(params)
                && context.create_state().is_ok()
            {
                return Ok(Self { context, graphics: Some(name) });
            }
        }
        let mut params = WhisperContextParameters::default();
        params.use_gpu(false);
        Ok(Self { context: open(params)?, graphics: None })
    }

    /// `context`: lets Whisper see what it wrote before. Better, but it can get stuck that way.
    fn attempt(&self, samples: &[f32], language: Option<&str>, context: bool, watch: &mut Watch) -> Result<WhisperState> {
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_n_threads(crate::hardware::cores() as c_int);
        params.set_language(Some(language.unwrap_or("auto")));
        params.set_no_context(!context);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        params.set_print_special(false);
        let data = std::ptr::from_mut(&mut *watch).cast::<c_void>();
        // SAFETY: `watch` outlives the call to `full` below, the only one with these parameters.
        unsafe {
            params.set_new_segment_callback(Some(on_segments));
            params.set_new_segment_callback_user_data(data);
            params.set_abort_callback(Some(should_stop));
            params.set_abort_callback_user_data(data);
        }
        let mut state = self.context.create_state().map_err(other)?;
        let result = state.full(params, samples);
        if watch.stopped {
            return Err(Error::Cancelled);
        }
        result.map_err(other)?;
        Ok(state)
    }
}

fn stuck(segments: &[Value]) -> bool {
    segments.chunk_by(|a, b| a["text"] == b["text"]).any(|same| same.len() >= LOOP)
}

fn segments(state: &WhisperState) -> Vec<Value> {
    let one = |(id, s): (usize, whisper_rs::WhisperSegment)| {
        let tokens: Vec<_> = (0..s.n_tokens()).filter_map(|i| s.get_token(i)).map(|t| t.token_data()).collect();
        let logprob = tokens.iter().map(|t| f64::from(t.plog)).sum::<f64>() / tokens.len().max(1) as f64;
        json!({
            "id": id,
            "start": s.start_timestamp() as f64 / 100.0,
            "end": s.end_timestamp() as f64 / 100.0,
            "text": s.to_str_lossy().unwrap_or_default(),
            "tokens": tokens.iter().map(|t| t.id).collect::<Vec<_>>(),
            "avg_logprob": logprob,
            "no_speech_prob": s.no_speech_probability(),
        })
    };
    state.as_iter().enumerate().map(one).collect()
}

impl Engine for Cpp {
    fn transcribe(
        &self,
        samples: &[f32],
        language: Option<&str>,
        report: &mut dyn FnMut(Progress) -> bool,
    ) -> Result<Value> {
        let duration = samples.len() as f64 / SAMPLES_PER_SECOND;
        for context in [true, false] {
            let mut watch = Watch { report: &mut *report, duration, done: 0.0, asked: Instant::now(), stopped: false };
            let state = self.attempt(samples, language, context, &mut watch)?;
            let segments = segments(&state);
            if stuck(&segments) {
                continue;
            }
            let text: String = segments.iter().filter_map(|s| s["text"].as_str()).collect();
            let language = whisper_rs::get_lang_str(state.full_lang_id_from_state());
            return Ok(json!({ "text": text, "segments": segments, "language": language }));
        }
        Err(Error::Loop)
    }

    fn graphics(&self) -> Option<&str> {
        self.graphics.as_deref()
    }
}
