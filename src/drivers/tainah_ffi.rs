//! Versioned tainah-engine WORLD ABI. The library lives beside the executable
//! in desktop packages; TAINAH_LIBRARY_PATH is useful for local development.
use super::resampler_driver::{parse_utau_flags, ResamplerArgs};
use std::ffi::{c_char, c_int, c_void, CStr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

#[repr(C)]
struct Error {
    struct_size: u32,
    code: i32,
    message: [c_char; 256],
}
#[repr(C)]
struct PitchPoint {
    time_ms: f64,
    cents: f64,
    shape: u32,
}
#[repr(C)]
struct Options {
    struct_size: u32,
    sample_rate: u32,
    input: *const f32,
    input_length: u64,
    duration_ms: f64,
    offset_ms: f64,
    consonant_ms: f64,
    cutoff_ms: f64,
    pitch_hz: f64,
    pitch_points: *const PitchPoint,
    pitch_point_count: u32,
    gender: f64,
    pitch_cents: f64,
    breathiness: f64,
    high_frequency_cutoff: f64,
    frame_period_ms: f64,
    f0_floor: f64,
    f0_ceiling: f64,
    f0_method: u32,
    loop_start_ms: f64,
    loop_end_ms: f64,
    tail_start_ms: f64,
    cancel: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
    cancel_user_data: *mut c_void,
    formant_shift: f64,
    consonant_adjustment: f64,
    target_consonant_ms: f64,
    has_target_consonant: u32,
    f1_ratio: f64,
    f2_ratio: f64,
    has_vowel_formant: u32,
    f3_ratio: f64,
    nasality: f64,
    singers_formant: f64,
    tension: f64,
    airiness: f64,
    warmth: f64,
    attack_edge: f64,
    modulation_depth: f64,
    deesser: f64,
    growl: f64,
    saturation: f64,
    humanize: f64,
    adaptive_larynx: f64,
}
const FORMANT_ENVELOPE_POINTS: usize = 128;
#[repr(C)]
struct FormantAnalysisRaw {
    struct_size: u32,
    f0_hz: f64,
    f1_hz: f64,
    f2_hz: f64,
    f3_hz: f64,
    envelope_len: u32,
    envelope_max_hz: f64,
    envelope_db: [f64; FORMANT_ENVELOPE_POINTS],
}
#[derive(Debug, Clone, PartialEq)]
pub struct FormantAnalysis {
    pub f0_hz: f64,
    pub f1_hz: f64,
    pub f2_hz: f64,
    pub f3_hz: f64,
    pub envelope_max_hz: f64,
    pub envelope_db: Vec<f64>,
}
#[repr(C)]
struct Pcm {
    struct_size: u32,
    samples: *mut f32,
    length: u64,
    sample_rate: u32,
}

unsafe extern "C" fn cancelled(context: *mut c_void) -> c_int {
    // The render call is synchronous, so the borrowed flag outlives this callback.
    i32::from(unsafe { &*(context as *const AtomicBool) }.load(Ordering::Relaxed))
}

pub fn library_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("TAINAH_LIBRARY_PATH") {
        return Some(path.into());
    }
    let names: &[&str] = if cfg!(target_os = "windows") {
        &["tainah_motor.dll"]
    } else if cfg!(target_os = "macos") {
        &["libtainah_motor.dylib", "libtainah_motor.1.dylib"]
    } else if cfg!(target_os = "android") {
        &["libtainah_motor.so", "libtainah_motor.so.1"]
    } else {
        &["libtainah_motor.so.1", "libtainah_motor.so"]
    };
    if let Some(executable) = std::env::current_exe().ok() {
        if let Some(dir) = executable.parent() {
            for &name in names {
                for candidate in [
                    dir.join(name),
                    dir.join("../Frameworks").join(name),
                    dir.join("../lib").join(name),
                    dir.join("../lib/kamafeu").join(name),
                    // The local tainah-engine builder writes its artifact to
                    // target/tainah-package, while Cargo executables live in target/debug
                    // (or target/debug/deps for tests).
                    dir.join("../tainah-package").join(name),
                    dir.join("../../tainah-package").join(name),
                ] {
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
            return Some(dir.join(names[0]));
        }
    }
    Some(PathBuf::from(names[0]))
}

type RenderFn = unsafe extern "C" fn(*const Options, *mut Pcm, *mut Error) -> i32;
type FreeFn = unsafe extern "C" fn(*mut Pcm);
type AnalyzeFn = unsafe extern "C" fn(*const Options, *mut FormantAnalysisRaw, *mut Error) -> i32;
type CacheClearFn = unsafe extern "C" fn();

struct CachedFingerprint {
    path: PathBuf,
    modified: Option<std::time::SystemTime>,
    file_len: u64,
    fingerprint: String,
}

struct LoadedTainah {
    path: PathBuf,
    modified: Option<std::time::SystemTime>,
    file_len: u64,
    _library: libloading::Library,
    render_fn: RenderFn,
    free_fn: FreeFn,
    analyze_fn: Option<AnalyzeFn>,
    cache_clear_fn: Option<CacheClearFn>,
}

static FINGERPRINT_CACHE: std::sync::LazyLock<std::sync::Mutex<Option<CachedFingerprint>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(None));

static LIBRARY_CACHE: std::sync::LazyLock<std::sync::Mutex<Option<std::sync::Arc<LoadedTainah>>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(None));

fn file_meta(path: &std::path::Path) -> Option<(Option<std::time::SystemTime>, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok(), meta.len()))
}

pub fn cache_identity() -> String {
    let fingerprint = if let Some(path) = library_path() {
        if let Some((modified, file_len)) = file_meta(&path) {
            let mut guard = FINGERPRINT_CACHE
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(cached) = guard.as_ref() {
                if cached.path == path && cached.modified == modified && cached.file_len == file_len
                {
                    cached.fingerprint.clone()
                } else {
                    let fp = std::fs::read(&path)
                        .ok()
                        .map(|bytes| {
                            use sha2::{Digest, Sha256};
                            format!("{:x}", Sha256::digest(bytes))
                        })
                        .unwrap_or_else(|| "missing".to_string());
                    *guard = Some(CachedFingerprint {
                        path,
                        modified,
                        file_len,
                        fingerprint: fp.clone(),
                    });
                    fp
                }
            } else {
                let fp = std::fs::read(&path)
                    .ok()
                    .map(|bytes| {
                        use sha2::{Digest, Sha256};
                        format!("{:x}", Sha256::digest(bytes))
                    })
                    .unwrap_or_else(|| "missing".to_string());
                *guard = Some(CachedFingerprint {
                    path,
                    modified,
                    file_len,
                    fingerprint: fp.clone(),
                });
                fp
            }
        } else {
            "missing".to_string()
        }
    } else {
        "missing".to_string()
    };
    format!(
        "tainah-motor:abi2:{fingerprint}:{}",
        crate::dsp::world_resampler::cache_identity()
    )
}

fn load_or_get_library(path: &std::path::Path) -> Result<std::sync::Arc<LoadedTainah>, String> {
    let meta = file_meta(path);
    let modified = meta.and_then(|(m, _)| m);
    let file_len = meta.map_or(0, |(_, l)| l);
    let mut guard = LIBRARY_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(cached) = guard.as_ref() {
        if cached.path == path && cached.modified == modified && cached.file_len == file_len {
            return Ok(std::sync::Arc::clone(cached));
        }
    }
    let library = unsafe { libloading::Library::new(path) }
        .map_err(|error| format!("cannot load {}: {error}", path.display()))?;
    let (render_fn, free_fn, analyze_fn, cache_clear_fn) = unsafe {
        let version: libloading::Symbol<unsafe extern "C" fn() -> u32> = library
            .get(b"lt_abi_version\0")
            .map_err(|e| e.to_string())?;
        if version() != 2 {
            return Err(format!(
                "Tainah library ABI mismatch: expected 2, found {}",
                version()
            ));
        }
        let render: libloading::Symbol<RenderFn> =
            library.get(b"lt_render\0").map_err(|e| e.to_string())?;
        let free: libloading::Symbol<FreeFn> =
            library.get(b"lt_pcm_free\0").map_err(|e| e.to_string())?;
        let analyze: Option<AnalyzeFn> = library
            .get::<AnalyzeFn>(b"lt_analyze_formants\0")
            .ok()
            .map(|sym| *sym);
        let cache_clear: Option<CacheClearFn> = library
            .get::<CacheClearFn>(b"lt_cache_clear_memory\0")
            .ok()
            .map(|sym| *sym);
        (*render, *free, analyze, cache_clear)
    };
    let loaded = std::sync::Arc::new(LoadedTainah {
        path: path.to_path_buf(),
        modified,
        file_len,
        _library: library,
        render_fn,
        free_fn,
        analyze_fn,
        cache_clear_fn,
    });
    *guard = Some(std::sync::Arc::clone(&loaded));
    Ok(loaded)
}

/// Clears Tainah's in-memory WORLD analysis cache if the native library is
/// currently loaded. No-op when Tainah has not been loaded yet.
pub fn clear_memory_cache() {
    let loaded = {
        let guard = LIBRARY_CACHE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.as_ref().map(std::sync::Arc::clone)
    };
    if let Some(loaded) = loaded {
        if let Some(clear_fn) = loaded.cache_clear_fn {
            // SAFETY: `loaded` keeps `_library` alive across the FFI call and
            // `lt_cache_clear_memory` is thread-safe (protected by `cache_mutex`).
            unsafe { clear_fn() };
        }
    }
}

fn world_detector_method(configured: &str) -> Result<u32, String> {
    let detector = configured.to_ascii_lowercase();
    if detector.contains("harvest") {
        Ok(1)
    } else if detector.contains("dio") {
        Ok(2)
    } else if detector.contains("yin") {
        // tainah-engine exposes WORLD Harvest and DIO. The app-wide YIN/pyIN
        // preference is used by analysis tools, so use Harvest for Tainah.
        Ok(1)
    } else {
        Err(format!(
            "WORLD detector '{}' is unsupported by tainah-engine (use Harvest or DIO)",
            configured
        ))
    }
}

pub fn render(
    input: &[f32],
    sample_rate: u32,
    args: &ResamplerArgs,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<f32>, String> {
    let path = library_path().ok_or("cannot locate executable for Tainah library")?;
    let loaded = load_or_get_library(&path)?;
    unsafe {
        let render = loaded.render_fn;
        let free = loaded.free_fn;
        let mut points: Vec<PitchPoint> = args
            .pitch_points
            .iter()
            .map(|point| PitchPoint {
                time_ms: point.time_offset_ms,
                cents: point.pitch_offset_cents,
                shape: match point.shape.to_ascii_lowercase().as_str() {
                    "l" | "linear" => 1,
                    "i" | "j" | "easein" | "ease-in" | "exponential" => 2,
                    "o" | "r" | "easeout" | "ease-out" | "logarithmic" => 3,
                    "sp" | "spline" | "h" | "hermite" | "c" | "catmull" | "catmull-rom"
                    | "cubic" => 4,
                    _ => 0,
                },
            })
            .collect();
        points.sort_by(|left, right| left.time_ms.total_cmp(&right.time_ms));
        points.dedup_by(|left, right| left.time_ms == right.time_ms);
        let mut gender = 0.0_f64;
        let mut pitch_cents = 0.0_f64;
        let mut breathiness = 0.0_f64;
        let mut high = 0.0_f64;
        let mut formant_shift = 0.0_f64;
        let mut consonant_adjustment = 0.0_f64;
        let mut tension = 0.0_f64;
        let mut airiness = 0.0_f64;
        let mut warmth = 0.0_f64;
        let mut attack_edge = 0.0_f64;
        let mut modulation_depth = args.modulation.clamp(0.0, 100.0);
        let mut deesser = 0.0_f64;
        let mut growl = 0.0_f64;
        let mut saturation = 0.0_f64;
        let mut humanize = 0.0_f64;
        let mut adaptive_larynx = 0.0_f64;
        let mut f0_method_override: Option<u32> = None;
        let mut nasality_flag: Option<f64> = None;
        let mut singers_flag: Option<f64> = None;
        let mut rhotic_flag: Option<f64> = None;
        let mut vowel_open_flag: Option<f64> = None;
        let mut vowel_front_flag: Option<f64> = None;

        for flag in parse_utau_flags(&args.flags) {
            let value = flag.num_val.unwrap_or(0.0);
            match flag.key.as_str() {
                "g" => gender = value.clamp(-100.0, 100.0),
                "t" => pitch_cents = value.clamp(-100.0, 100.0) * 10.0,
                "B" => breathiness = value.clamp(0.0, 100.0),
                "H" => high = value.clamp(0.0, 99.0),
                "P" => formant_shift = value.clamp(-100.0, 100.0),
                "C" => consonant_adjustment = value.clamp(-100.0, 100.0),
                "T" => tension = value.clamp(-100.0, 100.0),
                "A" => airiness = value.clamp(0.0, 100.0),
                "W" => warmth = value.clamp(-100.0, 100.0),
                "E" => attack_edge = value.clamp(-100.0, 100.0),
                "M" => modulation_depth = value.clamp(0.0, 100.0),
                "s" => deesser = value.clamp(0.0, 100.0),
                "G" => growl = value.clamp(0.0, 100.0),
                "U" => saturation = value.clamp(-100.0, 100.0),
                "J" => humanize = value.clamp(0.0, 100.0),
                "K" => adaptive_larynx = value.clamp(-100.0, 100.0),
                "d" => f0_method_override = Some(if value >= 1.0 { 2 } else { 1 }),
                "N" => nasality_flag = Some((value / 100.0).clamp(0.0, 1.0)),
                "S" => singers_flag = Some((value / 100.0).clamp(-1.0, 1.0)),
                "R" => rhotic_flag = Some((value / 100.0).clamp(0.0, 1.0)),
                "V" => vowel_open_flag = Some(value.clamp(-100.0, 100.0)),
                "D" => vowel_front_flag = Some(value.clamp(-100.0, 100.0)),
                _ => {}
            }
        }
        let config = crate::dsp::world_resampler::get_runtime_config();
        let f0_method = match f0_method_override {
            Some(m) => m,
            None => world_detector_method(&config.f0_detection_method)?,
        };
        let nyquist = sample_rate as f64 / 2.0;
        let high_hz = if high <= 0.0 || nyquist <= 1000.0 {
            0.0
        } else {
            nyquist * (1000.0 / nyquist).powf(high / 99.0)
        };

        let base_f1 = args
            .vowel_formant
            .map_or(1.0, |vf| vf.f1_ratio.clamp(0.5, 2.0));
        let base_f2 = args
            .vowel_formant
            .map_or(1.0, |vf| vf.f2_ratio.clamp(0.5, 2.0));
        let base_f3 = args
            .vowel_formant
            .map_or(1.0, |vf| vf.f3_ratio.clamp(0.5, 2.0));
        let base_nas = args
            .vowel_formant
            .map_or(0.0, |vf| vf.nasality.clamp(0.0, 1.0));
        let base_sig = args
            .vowel_formant
            .map_or(0.0, |vf| vf.singers_formant.clamp(-1.0, 1.0));

        let f1_ratio = vowel_open_flag
            .map(|vop| (2.0_f64).powf(vop * 0.5 / 100.0))
            .unwrap_or(base_f1)
            .clamp(0.5, 2.0);
        let f2_ratio = vowel_front_flag
            .map(|vfr| (2.0_f64).powf(vfr * 0.5 / 100.0))
            .unwrap_or(base_f2)
            .clamp(0.5, 2.0);
        let f3_ratio = rhotic_flag
            .map(|rho| {
                if rho > 1e-6 {
                    (1.0 - 0.45 * rho).clamp(0.5, 1.0)
                } else {
                    1.0
                }
            })
            .unwrap_or(base_f3)
            .clamp(0.5, 2.0);
        let nasality = nasality_flag.unwrap_or(base_nas).clamp(0.0, 1.0);
        let singers_formant = singers_flag.unwrap_or(base_sig).clamp(-1.0, 1.0);

        let has_vowel_formant = u32::from(
            args.vowel_formant.is_some()
                || (f1_ratio - 1.0).abs() > 1e-4
                || (f2_ratio - 1.0).abs() > 1e-4
                || (f3_ratio - 1.0).abs() > 1e-4
                || nasality > 1e-4
                || singers_formant.abs() > 1e-4,
        );

        let options = Options {
            struct_size: std::mem::size_of::<Options>() as u32,
            sample_rate,
            input: input.as_ptr(),
            input_length: input.len() as u64,
            duration_ms: args.duration_ms,
            offset_ms: args.offset_ms,
            consonant_ms: args.source_consonant_ms,
            cutoff_ms: args.cutoff_ms,
            pitch_hz: args.pitch_freq,
            pitch_points: points.as_ptr(),
            pitch_point_count: points.len() as u32,
            gender,
            pitch_cents,
            breathiness,
            high_frequency_cutoff: high_hz,
            frame_period_ms: config.frame_period_ms,
            f0_floor: config.f0_floor_hz,
            f0_ceiling: config.f0_ceil_hz,
            f0_method,
            loop_start_ms: args.loop_start_ms.unwrap_or(f64::NAN),
            loop_end_ms: args.loop_end_ms.unwrap_or(f64::NAN),
            tail_start_ms: args.tail_start_ms.unwrap_or(f64::NAN),
            cancel: cancel.map(|_| cancelled as unsafe extern "C" fn(*mut c_void) -> c_int),
            cancel_user_data: cancel.map_or(std::ptr::null_mut(), |flag| {
                flag as *const AtomicBool as *mut c_void
            }),
            formant_shift,
            consonant_adjustment,
            target_consonant_ms: args.consonant_ms.max(0.0),
            has_target_consonant: 1,
            f1_ratio,
            f2_ratio,
            has_vowel_formant,
            f3_ratio,
            nasality,
            singers_formant,
            tension,
            airiness,
            warmth,
            attack_edge,
            modulation_depth,
            deesser,
            growl,
            saturation,
            humanize,
            adaptive_larynx,
        };
        let mut pcm = Pcm {
            struct_size: std::mem::size_of::<Pcm>() as u32,
            samples: std::ptr::null_mut(),
            length: 0,
            sample_rate: 0,
        };
        let mut error = Error {
            struct_size: std::mem::size_of::<Error>() as u32,
            code: 0,
            message: [0; 256],
        };
        let status = render(&options, &mut pcm, &mut error);
        if status != 0 {
            free(&mut pcm);
            return Err(format!(
                "WORLD code {status}: {}",
                CStr::from_ptr(error.message.as_ptr()).to_string_lossy()
            ));
        }
        let expected = (args.duration_ms * sample_rate as f64 / 1000.0).round() as usize;
        if pcm.samples.is_null() || pcm.length != expected as u64 || pcm.sample_rate != sample_rate
        {
            free(&mut pcm);
            return Err("WORLD output has incorrect duration or sample rate".into());
        }
        let samples = std::slice::from_raw_parts(pcm.samples, expected).to_vec();
        free(&mut pcm);
        Ok(samples)
    }
}

pub fn analyze_formants(
    input: &[f32],
    sample_rate: u32,
    offset_ms: f64,
    consonant_ms: f64,
    cutoff_ms: f64,
) -> Result<FormantAnalysis, String> {
    let path = library_path().ok_or("cannot locate executable for Tainah library")?;
    let loaded = load_or_get_library(&path)?;
    let analyze = loaded.analyze_fn.ok_or_else(|| {
        "Tainah library does not export lt_analyze_formants (recompile Tainah)".to_string()
    })?;
    let config = crate::dsp::world_resampler::get_runtime_config();
    let f0_method = world_detector_method(&config.f0_detection_method)?;
    unsafe {
        let options = Options {
            struct_size: std::mem::size_of::<Options>() as u32,
            sample_rate,
            input: input.as_ptr(),
            input_length: input.len() as u64,
            duration_ms: 500.0,
            offset_ms,
            consonant_ms,
            cutoff_ms,
            pitch_hz: 220.0,
            pitch_points: std::ptr::null(),
            pitch_point_count: 0,
            gender: 0.0,
            pitch_cents: 0.0,
            breathiness: 0.0,
            high_frequency_cutoff: 0.0,
            frame_period_ms: config.frame_period_ms,
            f0_floor: config.f0_floor_hz,
            f0_ceiling: config.f0_ceil_hz,
            f0_method,
            loop_start_ms: f64::NAN,
            loop_end_ms: f64::NAN,
            tail_start_ms: f64::NAN,
            cancel: None,
            cancel_user_data: std::ptr::null_mut(),
            formant_shift: 0.0,
            consonant_adjustment: 0.0,
            target_consonant_ms: consonant_ms.max(0.0),
            has_target_consonant: 1,
            f1_ratio: 1.0,
            f2_ratio: 1.0,
            has_vowel_formant: 0,
            f3_ratio: 1.0,
            nasality: 0.0,
            singers_formant: 0.0,
            tension: 0.0,
            airiness: 0.0,
            warmth: 0.0,
            attack_edge: 0.0,
            modulation_depth: 0.0,
            deesser: 0.0,
            growl: 0.0,
            saturation: 0.0,
            humanize: 0.0,
            adaptive_larynx: 0.0,
        };
        let mut raw = FormantAnalysisRaw {
            struct_size: std::mem::size_of::<FormantAnalysisRaw>() as u32,
            f0_hz: 0.0,
            f1_hz: 0.0,
            f2_hz: 0.0,
            f3_hz: 0.0,
            envelope_len: 0,
            envelope_max_hz: 0.0,
            envelope_db: [0.0; FORMANT_ENVELOPE_POINTS],
        };
        let mut error = Error {
            struct_size: std::mem::size_of::<Error>() as u32,
            code: 0,
            message: [0; 256],
        };
        let status = analyze(&options, &mut raw, &mut error);
        if status != 0 {
            return Err(format!(
                "WORLD analysis code {status}: {}",
                CStr::from_ptr(error.message.as_ptr()).to_string_lossy()
            ));
        }
        let len = (raw.envelope_len as usize).min(FORMANT_ENVELOPE_POINTS);
        Ok(FormantAnalysis {
            f0_hz: raw.f0_hz,
            f1_hz: raw.f1_hz,
            f2_hz: raw.f2_hz,
            f3_hz: raw.f3_hz,
            envelope_max_hz: raw.envelope_max_hz,
            envelope_db: raw.envelope_db[..len].to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::world_detector_method;

    #[test]
    fn app_wide_pitch_trackers_map_to_world_harvest_for_tainah() {
        assert_eq!(
            world_detector_method("YIN (Pitch Fundamental Adaptativo)"),
            Ok(1)
        );
        assert_eq!(world_detector_method("pyIN (Probabilístico)"), Ok(1));
        assert_eq!(world_detector_method("Harvest/DIO (Espectral)"), Ok(1));
        assert_eq!(world_detector_method("DIO"), Ok(2));
        assert!(world_detector_method("unknown tracker").is_err());
    }

    #[test]
    fn options_struct_size_matches_tainah_abi_v2() {
        assert_eq!(std::mem::size_of::<super::Options>(), 344);
    }

    #[test]
    fn clear_memory_cache_is_safe_before_and_after_parallel_render() {
        // Must be a safe no-op even if the library is not loaded yet.
        super::clear_memory_cache();

        let Some(path) = super::library_path() else {
            return;
        };
        if !path.is_file() {
            return;
        }
        let sample: Vec<f32> = (0..22_050)
            .map(|i| {
                let phase = 2.0 * std::f64::consts::PI * 220.0 * i as f64 / 44_100.0;
                (0.15 * phase.sin() + 0.05 * (2.0 * phase).sin()) as f32
            })
            .collect();
        let args = super::ResamplerArgs {
            input_wav: std::path::PathBuf::new(),
            output_wav: std::path::PathBuf::new(),
            pitch_name: "A3".to_string(),
            pitch_freq: 220.0,
            velocity: 100.0,
            flags: String::new(),
            offset_ms: 0.0,
            duration_ms: 300.0,
            source_consonant_ms: 50.0,
            consonant_ms: 50.0,
            cutoff_ms: 0.0,
            volume: 100.0,
            modulation: 0.0,
            normalization: None,
            tempo: 120.0,
            pitch_bend_str: String::new(),
            pitch_points: Vec::new(),
            loop_start_ms: None,
            loop_end_ms: None,
            tail_start_ms: None,
            vowel_formant: None,
        };

        let baseline = super::render(&sample, 44_100, &args, None).expect("tainah baseline render");
        super::clear_memory_cache();

        let handles: Vec<_> = (0..4)
            .map(|_| {
                let s = sample.clone();
                let a = args.clone();
                std::thread::spawn(move || super::render(&s, 44_100, &a, None).unwrap())
            })
            .collect();
        for handle in handles {
            let rendered = handle.join().unwrap();
            assert_eq!(rendered, baseline);
        }
        super::clear_memory_cache();
    }
}
