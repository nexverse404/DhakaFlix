//! Minimal, dynamically loaded LibVLC 3.x ABI.
//!
//! Loading at run time keeps `cargo build` free of native dependencies. The
//! same binary uses the VLC runtime from the program folder on Windows
//! (`libvlc.dll`, `libvlccore.dll` and `plugins/`), or the system VLC on Linux
//! and macOS. Layouts mirror `vlc/libvlc.h`, `vlc/libvlc_media.h` and
//! `vlc/libvlc_media_player.h` (LibVLC 3.0.x); no VLC code is linked at build
//! time.

#![allow(non_camel_case_types)]
#![allow(dead_code)]

use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::path::{Path, PathBuf};
#[cfg(target_os = "windows")]
use std::ptr;
use std::sync::Arc;

use libloading::Library;

#[repr(C)]
pub struct VlcInstance {
    _private: [u8; 0],
}

#[repr(C)]
pub struct VlcMedia {
    _private: [u8; 0],
}

#[repr(C)]
pub struct VlcMediaPlayer {
    _private: [u8; 0],
}

pub type LibvlcTime = i64;

pub const STATE_NOTHING_SPECIAL: c_int = 0;
pub const STATE_OPENING: c_int = 1;
pub const STATE_BUFFERING: c_int = 2;
pub const STATE_PLAYING: c_int = 3;
pub const STATE_PAUSED: c_int = 4;
pub const STATE_STOPPED: c_int = 5;
pub const STATE_ENDED: c_int = 6;
pub const STATE_ERROR: c_int = 7;

pub const TRACK_AUDIO: c_int = 0;
pub const TRACK_VIDEO: c_int = 1;
pub const TRACK_TEXT: c_int = 2;

/// `libvlc_track_description_t`: id and a display name, as a linked list.
#[repr(C)]
pub struct VlcTrackDescription {
    pub i_id: c_int,
    pub psz_name: *mut c_char,
    pub p_next: *mut VlcTrackDescription,
}

#[repr(C)]
pub struct VlcAudioOutputDevice {
    pub p_next: *mut VlcAudioOutputDevice,
    pub psz_device: *mut c_char,
    pub psz_description: *mut c_char,
}

#[repr(C)]
pub struct VlcAudioTrack {
    pub i_channels: c_uint,
    pub i_rate: c_uint,
}

#[repr(C)]
pub union VlcTrackData {
    pub audio: *mut VlcAudioTrack,
    pub video: *mut c_void,
    pub subtitle: *mut c_void,
}

/// `libvlc_media_track_t` (LibVLC 3.0).
#[repr(C)]
pub struct VlcMediaTrack {
    pub i_codec: u32,
    pub i_original_fourcc: u32,
    pub i_id: c_int,
    pub i_type: c_int,
    pub i_profile: c_int,
    pub i_level: c_int,
    pub u: VlcTrackData,
    pub i_bitrate: c_uint,
    pub psz_language: *mut c_char,
    pub psz_description: *mut c_char,
}

/// `libvlc_media_stats_t` (LibVLC 3.0). Field order matches the C header.
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct VlcMediaStats {
    pub i_read_bytes: c_int,
    pub f_input_bitrate: f32,
    pub i_demux_read_bytes: c_int,
    pub f_demux_bitrate: f32,
    pub i_demux_corrupted: c_int,
    pub i_demux_discontinuity: c_int,
    pub i_decoded_video: c_int,
    pub i_decoded_audio: c_int,
    pub i_displayed_pictures: c_int,
    pub i_lost_pictures: c_int,
    pub i_played_abuffers: c_int,
    pub i_lost_abuffers: c_int,
    pub i_sent_packets: c_int,
    pub i_sent_bytes: c_int,
    pub f_send_bitrate: f32,
}

pub type LockCb = unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> *mut c_void;
pub type UnlockCb = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *const c_void);
pub type DisplayCb = unsafe extern "C" fn(*mut c_void, *mut c_void);
pub type FormatCb = unsafe extern "C" fn(
    *mut *mut c_void,
    *mut c_char,
    *mut c_uint,
    *mut c_uint,
    *mut c_uint,
    *mut c_uint,
) -> c_uint;
pub type CleanupCb = unsafe extern "C" fn(*mut c_void);

macro_rules! vlc_api {
    ($($field:ident : $ty:ty),+ $(,)?) => {
        pub struct VlcApi {
            _library: Library,
            $(pub $field: $ty,)+
        }

        impl VlcApi {
            fn load_from(library: Library) -> Result<Self, String> {
                $(
                    let $field: $ty = {
                        // SAFETY: symbols stay valid while `_library` is alive.
                        let symbol = unsafe { library.get::<$ty>(concat!(stringify!($field), "\0").as_bytes()) }
                            .map_err(|error| format!("missing symbol {}: {error}", stringify!($field)))?;
                        *symbol
                    };
                )+
                Ok(Self { _library: library, $($field,)+ })
            }
        }
    };
}

vlc_api! {
    libvlc_new: unsafe extern "C" fn(c_int, *const *const c_char) -> *mut VlcInstance,
    libvlc_release: unsafe extern "C" fn(*mut VlcInstance),
    libvlc_get_version: unsafe extern "C" fn() -> *const c_char,
    libvlc_errmsg: unsafe extern "C" fn() -> *const c_char,
    libvlc_media_new_location: unsafe extern "C" fn(*mut VlcInstance, *const c_char) -> *mut VlcMedia,
    libvlc_media_add_option: unsafe extern "C" fn(*mut VlcMedia, *const c_char),
    libvlc_media_release: unsafe extern "C" fn(*mut VlcMedia),
    libvlc_media_tracks_get: unsafe extern "C" fn(*mut VlcMedia, *mut *mut *mut VlcMediaTrack) -> c_uint,
    libvlc_media_tracks_release: unsafe extern "C" fn(*mut *mut VlcMediaTrack, c_uint),
    libvlc_media_get_codec_description: unsafe extern "C" fn(c_int, u32) -> *const c_char,
    libvlc_media_get_stats: unsafe extern "C" fn(*mut VlcMedia, *mut VlcMediaStats) -> c_int,
    libvlc_media_player_new: unsafe extern "C" fn(*mut VlcInstance) -> *mut VlcMediaPlayer,
    libvlc_media_player_set_media: unsafe extern "C" fn(*mut VlcMediaPlayer, *mut VlcMedia),
    libvlc_media_player_release: unsafe extern "C" fn(*mut VlcMediaPlayer),
    libvlc_media_player_play: unsafe extern "C" fn(*mut VlcMediaPlayer) -> c_int,
    libvlc_media_player_set_pause: unsafe extern "C" fn(*mut VlcMediaPlayer, c_int),
    libvlc_media_player_stop: unsafe extern "C" fn(*mut VlcMediaPlayer),
    libvlc_media_player_get_state: unsafe extern "C" fn(*mut VlcMediaPlayer) -> c_int,
    libvlc_media_player_get_time: unsafe extern "C" fn(*mut VlcMediaPlayer) -> LibvlcTime,
    libvlc_media_player_set_time: unsafe extern "C" fn(*mut VlcMediaPlayer, LibvlcTime),
    libvlc_media_player_get_length: unsafe extern "C" fn(*mut VlcMediaPlayer) -> LibvlcTime,
    libvlc_media_player_set_rate: unsafe extern "C" fn(*mut VlcMediaPlayer, f32) -> c_int,
    libvlc_media_player_get_rate: unsafe extern "C" fn(*mut VlcMediaPlayer) -> f32,
    libvlc_media_player_is_playing: unsafe extern "C" fn(*mut VlcMediaPlayer) -> c_int,
    libvlc_video_set_callbacks: unsafe extern "C" fn(*mut VlcMediaPlayer, LockCb, UnlockCb, DisplayCb, *mut c_void),
    libvlc_video_set_format_callbacks: unsafe extern "C" fn(*mut VlcMediaPlayer, FormatCb, CleanupCb),
    libvlc_video_get_spu: unsafe extern "C" fn(*mut VlcMediaPlayer) -> c_int,
    libvlc_video_set_spu: unsafe extern "C" fn(*mut VlcMediaPlayer, c_int) -> c_int,
    libvlc_video_get_spu_description: unsafe extern "C" fn(*mut VlcMediaPlayer) -> *mut VlcTrackDescription,
    libvlc_video_set_spu_delay: unsafe extern "C" fn(*mut VlcMediaPlayer, i64) -> c_int,
    libvlc_video_get_spu_delay: unsafe extern "C" fn(*mut VlcMediaPlayer) -> i64,
    libvlc_audio_get_track: unsafe extern "C" fn(*mut VlcMediaPlayer) -> c_int,
    libvlc_audio_set_track: unsafe extern "C" fn(*mut VlcMediaPlayer, c_int) -> c_int,
    libvlc_audio_get_track_description: unsafe extern "C" fn(*mut VlcMediaPlayer) -> *mut VlcTrackDescription,
    libvlc_audio_get_volume: unsafe extern "C" fn(*mut VlcMediaPlayer) -> c_int,
    libvlc_audio_set_volume: unsafe extern "C" fn(*mut VlcMediaPlayer, c_int) -> c_int,
    libvlc_audio_get_mute: unsafe extern "C" fn(*mut VlcMediaPlayer) -> c_int,
    libvlc_audio_set_mute: unsafe extern "C" fn(*mut VlcMediaPlayer, c_int),
    libvlc_audio_output_device_list_get: unsafe extern "C" fn(*mut VlcInstance, *const c_char) -> *mut VlcAudioOutputDevice,
    libvlc_audio_output_device_list_release: unsafe extern "C" fn(*mut VlcAudioOutputDevice),
    libvlc_audio_output_device_set: unsafe extern "C" fn(*mut VlcMediaPlayer, *const c_char, *const c_char),
    libvlc_track_description_list_release: unsafe extern "C" fn(*mut VlcTrackDescription),
}

impl VlcApi {
    /// Finds and binds libvlc. `DHAKAFLIX_VLC_LIB` overrides the search path.
    /// When the program folder holds a `plugins` directory, VLC is told to use
    /// it so a bundled runtime never mixes with a system VLC.
    pub fn load() -> Result<Arc<Self>, String> {
        Self::load_with_source().map(|(api, _)| api)
    }

    /// Same as [`Self::load`], also returning the library path that was opened.
    pub fn load_with_source() -> Result<(Arc<Self>, String), String> {
        let explicit = std::env::var("DHAKAFLIX_VLC_LIB").ok().map(|path| path.trim().to_owned()).filter(|path| !path.is_empty());
        let exe_dir = std::env::current_exe().ok().and_then(|exe| exe.parent().map(PathBuf::from));
        let mut candidates: Vec<String> = Vec::new();
        if let Some(path) = &explicit {
            candidates.push(path.clone());
        }
        if let Some(dir) = &exe_dir {
            for name in library_names() {
                candidates.push(dir.join(name).to_string_lossy().into_owned());
            }
        }
        for name in library_names() {
            candidates.push((*name).to_owned());
        }

        let mut file_errors: Vec<String> = Vec::new();
        let mut other_error: Option<String> = None;
        for candidate in &candidates {
            let path = Path::new(candidate);
            let exists = path.is_file();
            let is_explicit = explicit.as_deref() == Some(candidate.as_str());
            let is_local = exists && (is_explicit || path.is_absolute());
            if path.is_absolute() && !exists && !is_explicit {
                continue;
            }
            // The bundled Windows runtime reads its plugins from this folder.
            if is_local && let Some(dir) = path.parent() {
                let plugins = dir.join("plugins");
                if plugins.is_dir() && std::env::var_os("VLC_PLUGIN_PATH").is_none() {
                    // SAFETY: called once during start-up before any thread reads the environment.
                    unsafe {
                        std::env::set_var("VLC_PLUGIN_PATH", &plugins);
                    }
                }
            }
            // SAFETY: loading a library runs its initialisers; the file comes
            // from the app folder, the system search path or an explicit env var.
            let library = match unsafe { Library::new(candidate) } {
                Ok(library) => library,
                Err(error) => {
                    let message = format!("{candidate}: {}", load_error_detail(candidate, &error.to_string()));
                    if is_local || is_explicit {
                        file_errors.push(message);
                    } else {
                        other_error = Some(message);
                    }
                    continue;
                }
            };
            match Self::load_from(library) {
                Ok(api) => return Ok((Arc::new(api), candidate.clone())),
                Err(error) => {
                    let message = format!("{candidate}: the file was found but is not a compatible libvlc ({error})");
                    if is_local || is_explicit {
                        file_errors.push(message);
                    } else {
                        other_error = Some(message);
                    }
                }
            }
        }
        if let Some(error) = file_errors.first() {
            let extra = if file_errors.len() > 1 {
                format!(" (other copies also failed: {})", file_errors[1..].join("; "))
            } else {
                String::new()
            };
            return Err(format!("{error}{extra}"));
        }
        if let Some(path) = &explicit {
            return Err(format!("DHAKAFLIX_VLC_LIB points to {path}, but that file was not found"));
        }
        let expected = expected_library_path().map_or_else(|| library_names()[0].to_owned(), |path| path.display().to_string());
        let mut message = if cfg!(target_os = "windows") {
            format!(
                "libvlc.dll was not found in the program folder (expected: {expected}). Run the DhakaFlix setup installer again to restore libvlc.dll, libvlccore.dll and the plugins folder."
            )
        } else {
            format!("{} was not found next to the program (expected: {expected})", library_names()[0])
        };
        if let Some(error) = other_error {
            message.push_str(&format!(" Last error: {error}"));
        }
        Err(message)
    }

    /// LibVLC version text, for example `3.0.24 Vetinari`.
    #[must_use]
    pub fn version(&self) -> String {
        // SAFETY: plain getter returning a static string.
        let pointer = unsafe { (self.libvlc_get_version)() };
        copy_c_string(pointer).unwrap_or_default()
    }

    /// Last error message on the calling thread, if any.
    #[must_use]
    pub fn last_error(&self) -> Option<String> {
        // SAFETY: plain getter returning a static string or null.
        let pointer = unsafe { (self.libvlc_errmsg)() };
        copy_c_string(pointer)
    }
}

/// Path where the program expects its bundled LibVLC file.
#[must_use]
pub fn expected_library_path() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join(library_names()[0])))
}

fn load_error_detail(candidate: &str, fallback: &str) -> String {
    #[cfg(target_os = "windows")]
    {
        let detail = windows_load_error(candidate);
        if !detail.is_empty() {
            return detail;
        }
    }
    let _ = candidate;
    fallback.to_owned()
}

/// Asks Windows for the real reason `LoadLibraryExW` failed. libloading does not
/// include the system error code in its message.
#[cfg(target_os = "windows")]
fn windows_load_error(candidate: &str) -> String {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    unsafe extern "system" {
        fn LoadLibraryExW(file_name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
        fn GetLastError() -> u32;
    }
    let wide: Vec<u16> = OsStr::new(candidate).encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 path.
    let handle = unsafe { LoadLibraryExW(wide.as_ptr(), ptr::null_mut(), 0) };
    if handle.is_null() {
        // SAFETY: GetLastError has no preconditions; call it before any other API.
        let code = unsafe { GetLastError() };
        let reason = match code {
            2 | 3 => "the file was not found",
            5 => "access was denied",
            126 => "a DLL that libvlc needs is missing (libvlccore.dll or a plugin)",
            193 => "the file is not a valid 64-bit DLL (it may be corrupted or for a different CPU)",
            1114 => "the DLL could not start (the file may be damaged); run the DhakaFlix installer again",
            _ => "Windows could not load the DLL",
        };
        return format!("Windows error {code}: {reason}");
    }
    // SAFETY: the handle was just returned by LoadLibraryExW.
    unsafe { FreeLibrary(handle) };
    String::new()
}

fn library_names() -> &'static [&'static str] {
    #[cfg(target_os = "windows")]
    {
        &["libvlc.dll"]
    }
    #[cfg(target_os = "macos")]
    {
        &["libvlc.5.dylib", "libvlc.dylib"]
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        &["libvlc.so.5", "libvlc.so"]
    }
    #[cfg(not(any(unix, target_os = "windows")))]
    {
        &["libvlc"]
    }
}

pub fn cstring(text: &str) -> Option<CString> {
    CString::new(text).ok()
}

/// Copies a C string into an owned `String`. More than one VLC call can return
/// an empty pointer; those become `None`.
#[must_use]
pub fn copy_c_string(pointer: *const c_char) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    // SAFETY: caller passes a valid NUL-terminated string.
    let text = unsafe { CStr::from_ptr(pointer) }.to_string_lossy().into_owned();
    if text.is_empty() { None } else { Some(text) }
}
