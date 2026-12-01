// SPDX-FileCopyrightText: 2026 Froststrap
//
// SPDX-License-Identifier: MPL-2.0

use std::{
    collections::{HashMap, HashSet},
    ffi::{CStr, CString, c_char, c_int},
    path::{Path, PathBuf},
    sync::OnceLock,
};

use std::cell::RefCell;

use crate::{
    color::Gradient,
    error::Result,
    font::{RecolorOptions, parse_image_pair},
    generate::{GenerateConfig, Progress, generate, zip_directory},
    process::recolor_directory,
    texture::{
        Fill, recolor_images as recolor_image_list, recolor_sprite_sheets as recolor_sheets,
    },
};

const DEFAULT_MAX_COLORS: u8 = 64;

/// Levels are 1 = error, 2 = warn, 3 = info, 4 = debug, 5 = trace.
pub type LoggerCallback =
    extern "C" fn(level: c_int, target: *const c_char, message: *const c_char);

static CALLBACK: OnceLock<LoggerCallback> = OnceLock::new();

struct HostLogger;

impl log::Log for HostLogger {
    fn enabled(&self, _: &log::Metadata) -> bool {
        CALLBACK.get().is_some()
    }

    fn log(&self, record: &log::Record) {
        let Some(callback) = CALLBACK.get() else {
            return;
        };
        let level = match record.level() {
            log::Level::Error => 1,
            log::Level::Warn => 2,
            log::Level::Info => 3,
            log::Level::Debug => 4,
            log::Level::Trace => 5,
        };
        let target = CString::new(record.target()).unwrap_or_default();
        let message =
            CString::new(record.args().to_string().replace('\0', "\\0")).unwrap_or_default();
        callback(level, target.as_ptr(), message.as_ptr());
    }

    fn flush(&self) {}
}

static LOGGER: HostLogger = HostLogger;

#[unsafe(no_mangle)]
pub extern "C" fn set_logger(callback: LoggerCallback) {
    let _ = CALLBACK.set(callback);
    let _ = log::set_logger(&LOGGER);
    log::set_max_level(log::LevelFilter::Debug);
}

unsafe fn read_str<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    let s = unsafe { CStr::from_ptr(ptr) }.to_str().ok()?.trim();
    (!s.is_empty()).then_some(s)
}

fn split_list(s: Option<&str>) -> impl Iterator<Item = &str> {
    s.into_iter()
        .flat_map(|s| s.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn count_failures<T>(results: &[Result<T>]) -> i32 {
    results
        .iter()
        .filter_map(|r| r.as_ref().err())
        .inspect(|e| log::error!("{e}"))
        .count() as i32
}

fn parse_fill(color: Option<&str>, angle: f32) -> Option<Fill> {
    let color = color.or_else(|| {
        log::error!("no color given");
        None
    })?;
    match color.parse::<Gradient>() {
        Ok(gradient) => Some(Fill::new(&gradient, angle)),
        Err(e) => {
            log::error!("{e}");
            None
        }
    }
}

fn build_font_options(
    color: &str,
    angle: i32,
    bands: u16,
    image_map: Option<&str>,
    skip_glyphs: Option<&str>,
) -> Result<RecolorOptions> {
    Ok(RecolorOptions {
        gradient: color.parse::<Gradient>()?,
        angle,
        bands: (bands != 0).then_some(bands),
        image_map: split_list(image_map)
            .map(parse_image_pair)
            .collect::<Result<HashMap<_, _>>>()?,
        skip_glyphs: split_list(skip_glyphs)
            .map(str::to_owned)
            .collect::<HashSet<_>>(),
        skip_color_matching: false,
        max_colors: DEFAULT_MAX_COLORS,
    })
}

/// Recolors every `.ttf` under `path`, writing a colored `.otf` next to each one.
///
/// `color` is `RRGGBB[,RRGGBB...]` or `offset:RRGGBB[,offset:RRGGBB...]`.
/// `bands` of 0 picks the default. `image_map` (`glyph:path,...`) and
/// `skip_glyphs` (`glyph,...`) may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn recolor_fonts(
    path: *const c_char,
    color: *const c_char,
    angle: i32,
    bands: u16,
    image_map: *const c_char,
    skip_glyphs: *const c_char,
) -> i32 {
    let (Some(path), Some(color)) = (unsafe { read_str(path) }, unsafe { read_str(color) }) else {
        log::error!("recolor_fonts called without a path or color");
        return -1;
    };

    let opts = match build_font_options(
        color,
        angle,
        bands,
        unsafe { read_str(image_map) },
        unsafe { read_str(skip_glyphs) },
    ) {
        Ok(opts) => opts,
        Err(e) => {
            log::error!("{e}");
            return -1;
        }
    };

    match recolor_directory(Path::new(path), &opts) {
        Ok(results) => {
            let failed = count_failures(&results);
            log::info!("Recolored {} fonts ({failed} failed)", results.len());
            failed
        }
        Err(e) => {
            log::error!("{e}");
            -1
        }
    }
}

/// Recolors `count` PNGs in place. Null or empty entries in `paths` are skipped.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn recolor_images(
    paths: *const *const c_char,
    count: usize,
    color: *const c_char,
    angle: f32,
) -> i32 {
    let Some(fill) = parse_fill(unsafe { read_str(color) }, angle) else {
        return -1;
    };
    if paths.is_null() && count != 0 {
        log::error!("recolor_images called without paths");
        return -1;
    }

    let paths: Vec<PathBuf> = (0..count)
        .filter_map(|i| unsafe { read_str(*paths.add(i)) })
        .map(PathBuf::from)
        .collect();

    let results = recolor_image_list(&paths, &fill);
    let failed = count_failures(&results);
    log::info!("Recolored {} images ({failed} failed)", results.len());
    failed
}

/// Recolors the sprite sheets described by `image_set_data` (`GetImageSetData.lua`),
/// optionally replacing the Roblox logo and loading spinner with custom images.
/// `custom_logo` and `custom_spinner` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn recolor_sprite_sheets(
    image_set_data: *const c_char,
    color: *const c_char,
    angle: f32,
    custom_logo: *const c_char,
    custom_spinner: *const c_char,
) -> i32 {
    let Some(data) = (unsafe { read_str(image_set_data) }) else {
        log::error!("recolor_sprite_sheets called without image set data");
        return -1;
    };
    let Some(fill) = parse_fill(unsafe { read_str(color) }, angle) else {
        return -1;
    };
    let logo = unsafe { read_str(custom_logo) }.map(Path::new);
    let spinner = unsafe { read_str(custom_spinner) }.map(Path::new);

    match recolor_sheets(Path::new(data), &fill, logo, spinner) {
        Ok(results) => {
            let failed = count_failures(&results);
            let changed = results.iter().filter(|r| matches!(r, Ok(true))).count();
            log::info!(
                "Recolored {changed} of {} sprite sheets ({failed} failed)",
                results.len()
            );
            failed
        }
        Err(e) => {
            log::error!("{e}");
            -1
        }
    }
}

fn run_and_release<R: Send>(work: impl FnOnce() -> R + Send) -> R {
    pin_allocator_thresholds();

    let mut work = Some(work);

    let result = rayon::ThreadPoolBuilder::new()
        .thread_name(|i| format!("mod-generator-{i}"))
        .build_scoped(|thread| thread.run(), |pool| {
            let work = work.take().expect("the pool runs the work once");
            pool.install(work)
        });

    let result = match result {
        Ok(result) => result,
        Err(e) => {
            log::warn!("Couldn't start dedicated worker threads, using the shared pool: {e}");
            let work = work.take().expect("the work didn't run on the failed pool");
            work()
        }
    };

    release_freed_memory();
    result
}

fn pin_allocator_thresholds() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        use std::sync::Once;

        const M_TRIM_THRESHOLD: c_int = -1;
        const M_MMAP_THRESHOLD: c_int = -3;
        const THRESHOLD: c_int = 128 * 1024;

        unsafe extern "C" {
            fn mallopt(param: c_int, value: c_int) -> c_int;
        }

        static PINNED: Once = Once::new();
        PINNED.call_once(|| unsafe {
            mallopt(M_MMAP_THRESHOLD, THRESHOLD);
            mallopt(M_TRIM_THRESHOLD, THRESHOLD);
        });
    }
}

fn release_freed_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> c_int;
        }
        unsafe { malloc_trim(0) };
    }

    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
        }
        unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
    }

    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetProcessHeap() -> *mut std::ffi::c_void;
            fn HeapCompact(heap: *mut std::ffi::c_void, flags: u32) -> usize;
        }
        unsafe { HeapCompact(GetProcessHeap(), 0) };
    }
}

thread_local! {
    static LAST_ERROR: RefCell<CString> = RefCell::new(CString::default());
}

fn set_last_error(message: impl std::fmt::Display) {
    let message = message.to_string();
    log::error!("{message}");
    let message = CString::new(message.replace('\0', "\\0")).unwrap_or_default();
    LAST_ERROR.with(|e| *e.borrow_mut() = message);
}

/// Message of the last failed call on this thread. The pointer stays valid
/// until the next failing call on the same thread.
#[unsafe(no_mangle)]
pub extern "C" fn last_error() -> *const c_char {
    LAST_ERROR.with(|e| e.borrow().as_ptr())
}

/// Stages are 1 = downloading, 2 = extracting, 3 = recoloring, 4 = finishing.
pub type ProgressCallback = extern "C" fn(stage: c_int, done: u64, total: u64);

/// Generates a complete mod from a JSON `GenerateConfig`.
/// Returns 0 on success, or -1 with the reason available from `last_error`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn generate_mod(
    config_json: *const c_char,
    progress: Option<ProgressCallback>,
) -> i32 {
    let Some(json) = (unsafe { read_str(config_json) }) else {
        set_last_error("generate_mod called without a configuration");
        return -1;
    };
    let config: GenerateConfig = match serde_json::from_str(json) {
        Ok(config) => config,
        Err(e) => {
            set_last_error(format!("invalid configuration: {e}"));
            return -1;
        }
    };

    let report = |p: Progress| {
        if let Some(callback) = progress {
            callback(p.stage as c_int, p.done, p.total);
        }
    };

    match run_and_release(|| generate(&config, &report)) {
        Ok(generated) => {
            log::info!(
                "Generated mod for Roblox {} ({})",
                generated.roblox_version,
                generated.version_hash
            );
            0
        }
        Err(e) => {
            set_last_error(e);
            -1
        }
    }
}

/// Zips the contents of `source` into `destination`.
/// Returns 0 on success, or -1 with the reason available from `last_error`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zip_mod(source: *const c_char, destination: *const c_char) -> i32 {
    let (Some(source), Some(destination)) = (unsafe { read_str(source) }, unsafe {
        read_str(destination)
    }) else {
        set_last_error("zip_mod called without a source or destination");
        return -1;
    };
    match zip_directory(Path::new(source), Path::new(destination)) {
        Ok(()) => 0,
        Err(e) => {
            set_last_error(e);
            -1
        }
    }
}
