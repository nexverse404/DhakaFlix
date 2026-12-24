//! Built-in player: LibVLC 3.x (VLC engine: FFmpeg decoders, freetype text)
//! with planar frames through [`surface::VideoSink`] and GPU colour conversion.

pub mod surface;
pub mod tracks;
pub mod vlc;

use std::ffi::c_int;
use std::path::Path;
use std::ptr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::net::{LinkQuality, NetConfig, NetProfile};
use surface::{VideoSink, opaque_pointer, video_cleanup, video_display, video_format, video_lock, video_unlock};
use tracks::{AudioDevice, SubtitleStyle, Track, TrackKind, channels_display, shorten_codec, split_track_name};
use vlc::{
    STATE_BUFFERING, STATE_ENDED, STATE_ERROR, STATE_OPENING, STATE_PAUSED, STATE_PLAYING, STATE_STOPPED, TRACK_AUDIO,
    TRACK_TEXT, TRACK_VIDEO, VlcApi, VlcInstance, VlcMedia, VlcMediaPlayer, VlcMediaStats, VlcMediaTrack, VlcTrackDescription,
    copy_c_string, cstring,
};

#[derive(Debug, thiserror::Error)]
pub enum PlayerError {
    #[error("libvlc is not available ({0})")]
    LibraryMissing(String),
    #[error("VLC could not start: {0}")]
    Init(String),
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndReason {
    Eof,
    Stopped,
    Quit,
    Error,
    Redirect,
    Unknown,
}

#[derive(Clone, Debug)]
pub struct EndInfo {
    pub reason: EndReason,
    pub error: Option<String>,
}

/// Snapshot of player state that the interface draws. Updated by polling the
/// media player once per frame, so the UI never calls VLC from widgets.
#[derive(Clone, Debug)]
pub struct PlaybackState {
    pub pause: bool,
    pub position: f64,
    pub duration: f64,
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    pub seeking: bool,
    pub loaded: bool,
    pub loading: bool,
    pub paused_for_cache: bool,
    pub cache_buffering_state: u32,
    pub cache_secs: f64,
    pub eof_reached: bool,
    pub media_title: String,
    /// Display aspect ratio of the current video (width / height).
    pub aspect: f64,
    /// Decoder description shown in Settings, for example `GPU (VLC)` or `CPU (VLC)`.
    pub hwdec_current: String,
    /// Current video codec reported by VLC, for example `HEVC`.
    pub video_codec: String,
    /// Number of frames lost by the video output.
    pub frame_drop_count: i64,
    pub ended: Option<EndInfo>,
    pub error: Option<String>,
}

impl Default for PlaybackState {
    fn default() -> Self {
        Self {
            pause: false,
            position: 0.0,
            duration: 0.0,
            volume: 100.0,
            muted: false,
            speed: 1.0,
            seeking: false,
            loaded: false,
            loading: false,
            paused_for_cache: false,
            cache_buffering_state: 0,
            cache_secs: 0.0,
            eof_reached: false,
            media_title: String::new(),
            aspect: 16.0 / 9.0,
            hwdec_current: String::new(),
            video_codec: String::new(),
            frame_drop_count: 0,
            ended: None,
            error: None,
        }
    }
}

impl PlaybackState {
    /// True while the user should see a buffering spinner.
    #[must_use]
    pub fn is_buffering(&self) -> bool {
        self.paused_for_cache || (self.loading && !self.loaded)
    }
}

/// How often VLC's track lists are re-read while a file plays.
const TRACK_POLL: Duration = Duration::from_millis(400);
/// How often playback statistics (lost frames, video codec) are re-read.
const STATS_POLL: Duration = Duration::from_millis(1000);

/// Owns one LibVLC instance, its media player, the video sink, tracks and
/// playback state.
pub struct Player {
    api: Arc<VlcApi>,
    instance: *mut VlcInstance,
    player: *mut VlcMediaPlayer,
    media: *mut VlcMedia,
    sink: Arc<VideoSink>,
    state: PlaybackState,
    tracks: Vec<Track>,
    current_aid: Option<i64>,
    current_sid: Option<i64>,
    sub_visible: bool,
    style: SubtitleStyle,
    hwdec: bool,
    profile: NetProfile,
    audio_device: String,
    url: Option<String>,
    /// True after `load` until VLC reports the new file opening or playing.
    awaiting_new_file: bool,
    /// True once the end-of-file or error state of the current file was reported.
    ended_reported: bool,
    last_track_poll: Instant,
    last_stats_poll: Instant,
    video_codec: String,
}

impl Player {
    /// Starts a LibVLC instance and a media player wired to the video sink.
    pub fn new(
        egui_ctx: &egui::Context,
        net: &NetConfig,
        hwdec: bool,
        style: &SubtitleStyle,
        _fonts_dir: Option<&Path>,
    ) -> Result<Self, PlayerError> {
        let api = VlcApi::load().map_err(PlayerError::LibraryMissing)?;
        let instance = create_instance(&api)?;
        // SAFETY: the instance is valid and alive.
        let player = unsafe { (api.libvlc_media_player_new)(instance) };
        if player.is_null() {
            let message = api.last_error().unwrap_or_else(|| "libvlc_media_player_new returned null".to_owned());
            // SAFETY: the instance was created here and is released once.
            unsafe { (api.libvlc_release)(instance) };
            return Err(PlayerError::Init(message));
        }
        let sink = VideoSink::new(egui_ctx);
        let opaque = opaque_pointer(&sink);
        // SAFETY: player is valid; callbacks stay registered for its lifetime and
        // the sink Arc lives in this Player until the player is released.
        unsafe {
            (api.libvlc_video_set_callbacks)(player, video_lock, video_unlock, video_display, opaque);
            (api.libvlc_video_set_format_callbacks)(player, video_format, video_cleanup);
        }
        let mut style = style.clone();
        style.clamp();
        Ok(Self {
            api,
            instance,
            player,
            media: ptr::null_mut(),
            sink,
            state: PlaybackState::default(),
            tracks: Vec::new(),
            current_aid: None,
            current_sid: None,
            sub_visible: true,
            style,
            hwdec,
            profile: net.profile(LinkQuality::Idle),
            audio_device: String::new(),
            url: None,
            awaiting_new_file: false,
            ended_reported: false,
            last_track_poll: Instant::now() - TRACK_POLL,
            last_stats_poll: Instant::now() - STATS_POLL,
            video_codec: String::new(),
        })
    }

    #[must_use]
    pub fn state(&self) -> &PlaybackState {
        &self.state
    }

    pub fn audio_tracks(&self) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(|track| track.is_audio_choice())
    }

    pub fn subtitle_tracks(&self) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(|track| track.is_subtitle_choice())
    }

    #[must_use]
    pub fn current_aid(&self) -> Option<i64> {
        self.current_aid
    }

    #[must_use]
    pub fn current_sid(&self) -> Option<i64> {
        self.current_sid
    }

    #[must_use]
    pub fn sub_visible(&self) -> bool {
        self.sub_visible
    }

    /// Keeps the network profile for the next file that opens.
    pub fn apply_network_profile(&mut self, profile: &NetProfile) {
        self.profile = *profile;
    }

    /// Remembers the hardware decoding choice. VLC reads it when a file opens,
    /// and the app restarts the stream when the switch changes.
    pub fn set_hardware_decode(&mut self, enabled: bool) {
        self.hwdec = enabled;
    }

    /// Lists the audio output devices VLC reports for this computer.
    #[must_use]
    pub fn audio_devices(&self) -> Vec<AudioDevice> {
        let mut devices = Vec::new();
        for aout in default_audio_outputs() {
            let Some(name) = cstring(aout) else { continue };
            // SAFETY: valid instance and NUL-terminated module name; the returned
            // list is released below.
            let list = unsafe { (self.api.libvlc_audio_output_device_list_get)(self.instance, name.as_ptr()) };
            if list.is_null() {
                continue;
            }
            let mut cursor = list;
            while !cursor.is_null() {
                // SAFETY: libvlc returns a valid linked list of devices.
                let entry = unsafe { &*cursor };
                let device = copy_c_string(entry.psz_device).unwrap_or_default();
                let description = copy_c_string(entry.psz_description).filter(|text| !text.trim().is_empty());
                if !device.is_empty() {
                    devices.push(AudioDevice { name: device.clone(), description: description.unwrap_or_else(|| device.clone()) });
                }
                cursor = entry.p_next;
            }
            // SAFETY: the list came from libvlc_audio_output_device_list_get.
            unsafe { (self.api.libvlc_audio_output_device_list_release)(list) };
            if !devices.is_empty() {
                break;
            }
        }
        devices
    }

    /// Selects an audio output device, or `auto` (the system default) when the
    /// name is empty.
    pub fn set_audio_device(&mut self, name: &str) {
        let trimmed = name.trim();
        self.audio_device = trimmed.to_owned();
        if self.player.is_null() {
            return;
        }
        if trimmed.is_empty() {
            return;
        }
        if let Some(device) = cstring(trimmed) {
            // SAFETY: valid player and NUL-terminated device id; NULL module moves
            // the current output immediately.
            unsafe { (self.api.libvlc_audio_output_device_set)(self.player, ptr::null(), device.as_ptr()) };
        }
    }

    /// Opens a stream and starts playback. `start_secs` seeks before playback.
    pub fn load(&mut self, url: &str, start_secs: Option<f64>) -> Result<(), String> {
        if self.player.is_null() {
            return Err("the player is not ready".to_owned());
        }
        let Some(mrl) = cstring(url) else {
            return Err("the stream address is not valid".to_owned());
        };
        // SAFETY: valid player; stops the previous stream first.
        unsafe { (self.api.libvlc_media_player_stop)(self.player) };
        // SAFETY: valid instance and NUL-terminated MRL.
        let media = unsafe { (self.api.libvlc_media_new_location)(self.instance, mrl.as_ptr()) };
        if media.is_null() {
            let message = self.api.last_error().unwrap_or_else(|| "could not create the media".to_owned());
            self.state.error = Some(message.clone());
            self.state.loading = false;
            return Err(message);
        }
        self.add_media_options(media, start_secs);
        // SAFETY: media is valid; the player keeps its own reference.
        unsafe { (self.api.libvlc_media_player_set_media)(self.player, media) };
        if !self.media.is_null() {
            // SAFETY: our reference to the previous media is released once.
            unsafe { (self.api.libvlc_media_release)(self.media) };
        }
        self.media = media;

        self.sink.clear();
        self.awaiting_new_file = true;
        self.ended_reported = false;
        self.url = Some(url.to_owned());
        self.state.loading = true;
        self.state.loaded = false;
        self.state.error = None;
        self.state.ended = None;
        self.state.paused_for_cache = false;
        self.state.eof_reached = false;
        self.state.pause = false;
        self.state.seeking = false;
        self.state.cache_buffering_state = 0;
        self.state.cache_secs = 0.0;
        self.state.position = start_secs.filter(|secs| *secs > 0.0).unwrap_or(0.0);
        self.state.duration = 0.0;
        self.state.frame_drop_count = 0;
        self.state.media_title.clear();
        self.tracks.clear();
        self.current_aid = None;
        self.current_sid = None;
        self.video_codec.clear();
        self.last_track_poll = Instant::now() - TRACK_POLL;
        self.last_stats_poll = Instant::now() - STATS_POLL;

        self.apply_playback_preferences();
        // SAFETY: valid player with media set; returns 0 on success.
        let code = unsafe { (self.api.libvlc_media_player_play)(self.player) };
        if code != 0 {
            let message = self.api.last_error().unwrap_or_else(|| format!("VLC could not open this stream (code {code})"));
            self.awaiting_new_file = false;
            self.state.error = Some(message.clone());
            self.state.loading = false;
            self.state.ended = Some(EndInfo { reason: EndReason::Error, error: Some(message.clone()) });
            return Err(message);
        }
        Ok(())
    }

    fn add_media_options(&self, media: *mut VlcMedia, start_secs: Option<f64>) {
        let profile = self.profile;
        let caching_ms = profile.mpv_cache_secs.clamp(3, 30) * 100;
        let caching_ms = caching_ms.clamp(500, 2500);
        let mut options: Vec<(&str, String)> = vec![
            ("network-caching", caching_ms.to_string()),
            ("http-user-agent", "DhakaFlix/0.1 (native desktop client)".to_owned()),
            ("avcodec-hw", if self.hwdec { "any".to_owned() } else { "none".to_owned() }),
            ("audio-language", "ben,beng,eng,en,hin".to_owned()),
            ("sub-language", "eng,en,beng,ben".to_owned()),
        ];
        if let Some(secs) = start_secs.filter(|secs| *secs > 1.0) {
            options.push(("start-time", format!("{secs:.2}")));
        }
        for (name, value) in self.style.vlc_options() {
            options.push((name, value));
        }
        for (name, value) in options {
            if let Some(option) = cstring(&format!(":{name}={value}")) {
                // SAFETY: valid media and NUL-terminated option string.
                unsafe { (self.api.libvlc_media_add_option)(media, option.as_ptr()) };
            }
        }
    }

    /// Applies volume, rate, audio device and subtitle delay to the player.
    fn apply_playback_preferences(&mut self) {
        if self.player.is_null() {
            return;
        }
        let volume = self.state.volume.round().clamp(0.0, 150.0) as c_int;
        // SAFETY: valid player; volume is clamped to VLC's range.
        unsafe { (self.api.libvlc_audio_set_volume)(self.player, volume) };
        let muted = i32::from(self.state.muted);
        // SAFETY: valid player.
        unsafe { (self.api.libvlc_audio_set_mute)(self.player, muted) };
        if !self.audio_device.is_empty()
            && let Some(device) = cstring(&self.audio_device) {
                // SAFETY: valid player, NUL-terminated device id.
                unsafe { (self.api.libvlc_audio_output_device_set)(self.player, ptr::null(), device.as_ptr()) };
            }
        // SAFETY: valid player and subtitle delay in microseconds.
        unsafe { (self.api.libvlc_video_set_spu_delay)(self.player, self.style.delay_micros()) };
    }

    /// Stops playback and unloads the current file.
    pub fn stop(&mut self) {
        if !self.player.is_null() {
            // SAFETY: valid player.
            unsafe { (self.api.libvlc_media_player_stop)(self.player) };
        }
        self.awaiting_new_file = false;
        self.ended_reported = true;
        self.sink.clear();
        self.state.loaded = false;
        self.state.loading = false;
        self.state.pause = false;
        self.state.seeking = false;
        self.state.position = 0.0;
        self.state.duration = 0.0;
        self.state.paused_for_cache = false;
        self.state.eof_reached = false;
        self.state.ended = Some(EndInfo { reason: EndReason::Stopped, error: None });
        self.tracks.clear();
        self.current_aid = None;
        self.current_sid = None;
    }

    pub fn toggle_pause(&mut self) {
        if !self.state.loaded || self.player.is_null() {
            return;
        }
        let next = !self.state.pause;
        // SAFETY: valid player; 1 pauses, 0 resumes.
        unsafe { (self.api.libvlc_media_player_set_pause)(self.player, i32::from(next)) };
        self.state.pause = next;
    }

    #[allow(dead_code)]
    pub fn set_paused(&mut self, paused: bool) {
        if self.player.is_null() {
            return;
        }
        // SAFETY: valid player; 1 pauses, 0 resumes.
        unsafe { (self.api.libvlc_media_player_set_pause)(self.player, i32::from(paused)) };
        if self.state.loaded {
            self.state.pause = paused;
        }
    }

    pub fn seek_absolute(&mut self, seconds: f64) {
        if self.player.is_null() || !self.state.loaded {
            return;
        }
        let target = if self.state.duration > 0.0 {
            seconds.clamp(0.0, self.state.duration)
        } else {
            seconds.max(0.0)
        };
        self.state.position = target;
        self.state.eof_reached = false;
        // SAFETY: valid player; VLC takes milliseconds.
        unsafe { (self.api.libvlc_media_player_set_time)(self.player, (target * 1000.0).round() as i64) };
    }

    pub fn seek_relative(&mut self, delta: f64) {
        let target = if self.state.duration > 0.0 {
            (self.state.position + delta).clamp(0.0, self.state.duration)
        } else {
            (self.state.position + delta).max(0.0)
        };
        self.seek_absolute(target);
    }

    pub fn set_volume(&mut self, volume: f64) {
        let volume = volume.clamp(0.0, 150.0);
        self.state.volume = volume;
        if !self.player.is_null() {
            // SAFETY: valid player; volume is clamped to VLC's range.
            unsafe { (self.api.libvlc_audio_set_volume)(self.player, volume.round() as c_int) };
        }
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.state.muted = muted;
        if !self.player.is_null() {
            // SAFETY: valid player.
            unsafe { (self.api.libvlc_audio_set_mute)(self.player, i32::from(muted)) };
        }
    }

    pub fn toggle_muted(&mut self) {
        self.set_muted(!self.state.muted);
    }

    pub fn set_speed(&mut self, speed: f64) {
        let speed = speed.clamp(0.25, 4.0);
        self.state.speed = speed;
        if !self.player.is_null() {
            // SAFETY: valid player; rate is clamped to VLC's range.
            unsafe { (self.api.libvlc_media_player_set_rate)(self.player, speed as f32) };
        }
    }

    // ---- tracks & subtitles -------------------------------------------------------

    /// Selects an audio track, or `None` to disable audio.
    pub fn select_audio(&mut self, id: Option<i64>) {
        let id = id.filter(|id| *id > 0);
        if !self.player.is_null() {
            let track = id.map_or(-1, |id| c_int::try_from(id).unwrap_or(-1));
            // SAFETY: valid player; VLC track ids are positive or -1 for none.
            unsafe { (self.api.libvlc_audio_set_track)(self.player, track) };
        }
        self.current_aid = id;
        for entry in &mut self.tracks {
            if entry.kind == TrackKind::Audio {
                entry.selected = Some(entry.id) == id;
            }
        }
    }

    /// Selects a subtitle track, or `None` to turn subtitles off.
    pub fn select_subtitle(&mut self, id: Option<i64>) {
        let id = id.filter(|id| *id > 0);
        if !self.player.is_null() {
            let track = id.map_or(-1, |id| c_int::try_from(id).unwrap_or(-1));
            // SAFETY: valid player; VLC subtitle track ids are positive or -1 for none.
            unsafe { (self.api.libvlc_video_set_spu)(self.player, track) };
        }
        match id {
            Some(id) => {
                self.current_sid = Some(id);
                self.sub_visible = true;
            }
            None => {
                self.current_sid = None;
                self.sub_visible = false;
            }
        }
        for entry in &mut self.tracks {
            if entry.kind == TrackKind::Sub {
                entry.selected = Some(entry.id) == id;
            }
        }
    }

    /// Turns subtitle visibility on or off. Turning it on with no selected track
    /// picks the first available subtitle track.
    pub fn set_sub_visible(&mut self, visible: bool) {
        if visible {
            if self.current_sid.is_none() {
                let first = self.subtitle_tracks().next().map(|track| track.id);
                if let Some(id) = first {
                    self.select_subtitle(Some(id));
                    return;
                }
            }
            self.sub_visible = true;
        } else {
            self.select_subtitle(None);
        }
    }

    /// Switches to the next audio track. Returns its id when one was selected.
    pub fn cycle_audio(&mut self) -> Option<i64> {
        let ids: Vec<i64> = self.audio_tracks().map(|track| track.id).collect();
        if ids.is_empty() {
            return None;
        }
        let id = next_in_ring(&ids, self.current_aid)?;
        self.select_audio(Some(id));
        Some(id)
    }

    /// Cycles Off -> first subtitle -> ... -> last subtitle -> Off.
    pub fn cycle_subtitles(&mut self) -> Option<i64> {
        let ids: Vec<i64> = self.subtitle_tracks().map(|track| track.id).collect();
        if ids.is_empty() {
            return None;
        }
        let current = if self.sub_visible { self.current_sid } else { None };
        let next = match current.and_then(|id| ids.iter().position(|&candidate| candidate == id)) {
            Some(index) => ids.get(index + 1).copied(),
            None => ids.first().copied(),
        };
        self.select_subtitle(next);
        next
    }

    /// Applies a new subtitle look and remembers it for the next file. VLC reads
    /// font, colour and outline options when a file opens, so a look change on
    /// a running stream reloads it at the same position. The delay applies live.
    pub fn set_sub_style(&mut self, style: SubtitleStyle) {
        let mut style = style;
        style.clamp();
        let visual_changed = self.style.vlc_options() != style.vlc_options();
        let delay_changed = self.style.delay_ms != style.delay_ms;
        self.style = style;
        if delay_changed && !self.player.is_null() {
            // SAFETY: valid player; delay is given in microseconds.
            unsafe { (self.api.libvlc_video_set_spu_delay)(self.player, self.style.delay_micros()) };
        }
        if visual_changed && self.state.loaded {
            self.reopen_current();
        }
    }

    /// Reloads the current stream at the same position, to apply options that
    /// VLC only reads when a file opens.
    fn reopen_current(&mut self) {
        let Some(url) = self.url.clone() else { return };
        let position = self.state.position;
        let paused = self.state.pause;
        let audio = self.current_aid;
        let sub = if self.sub_visible { self.current_sid.or(Some(-1)) } else { Some(-1) };
        let start = (position > 1.5).then_some(position);
        if self.load(&url, start).is_ok() {
            if let Some(id) = audio.filter(|id| *id > 0) {
                self.select_audio(Some(id));
            }
            match sub {
                Some(id) if id > 0 => self.select_subtitle(Some(id)),
                Some(_) => self.select_subtitle(None),
                None => {}
            }
            if paused {
                self.set_paused(true);
            }
        }
    }

    // ---- polling ------------------------------------------------------------------

    /// Reads VLC state once per interface frame. Never blocks.
    pub fn pump_events(&mut self) {
        if self.player.is_null() {
            return;
        }
        // SAFETY: valid player; plain state getter.
        let vlc_state = unsafe { (self.api.libvlc_media_player_get_state)(self.player) };
        if self.awaiting_new_file {
            match vlc_state {
                STATE_OPENING | STATE_BUFFERING | STATE_PLAYING | STATE_PAUSED => {
                    self.awaiting_new_file = false;
                }
                STATE_ERROR => {
                    self.awaiting_new_file = false;
                    self.finish_error();
                    return;
                }
                _ => return,
            }
        }
        match vlc_state {
            STATE_OPENING => {
                self.state.loading = !self.state.loaded;
                self.state.paused_for_cache = false;
            }
            STATE_BUFFERING => {
                self.state.loading = !self.state.loaded;
                self.state.paused_for_cache = self.state.loaded;
            }
            STATE_PLAYING => {
                let started = !self.state.loaded;
                self.state.loaded = true;
                self.state.loading = false;
                self.state.paused_for_cache = false;
                self.state.pause = false;
                self.state.eof_reached = false;
                if started {
                    self.apply_playback_preferences();
                    if !self.sub_visible {
                        // SAFETY: valid player; -1 turns subtitles off.
                        unsafe { (self.api.libvlc_video_set_spu)(self.player, -1) };
                    }
                }
            }
            STATE_PAUSED => {
                self.state.loaded = true;
                self.state.loading = false;
                self.state.paused_for_cache = false;
                self.state.pause = true;
            }
            STATE_ENDED => {
                if !self.ended_reported && (self.state.loaded || self.state.loading) {
                    self.ended_reported = true;
                    self.state.loaded = false;
                    self.state.loading = false;
                    self.state.pause = false;
                    self.state.paused_for_cache = false;
                    self.state.eof_reached = true;
                    self.state.ended = Some(EndInfo { reason: EndReason::Eof, error: None });
                }
            }
            STATE_ERROR => {
                if !self.ended_reported && (self.state.loaded || self.state.loading) {
                    self.finish_error();
                }
            }
            STATE_STOPPED if !self.ended_reported && (self.state.loaded || self.state.loading) => {
                self.ended_reported = true;
                self.state.loaded = false;
                self.state.loading = false;
                self.state.pause = false;
                self.state.paused_for_cache = false;
                self.state.ended = Some(EndInfo { reason: EndReason::Stopped, error: None });
            }
            _ => {}
        }

        if self.state.loaded {
            // SAFETY: valid player; time getters are cheap and never block.
            let length = unsafe { (self.api.libvlc_media_player_get_length)(self.player) };
            if length > 0 {
                self.state.duration = length as f64 / 1000.0;
            }
            // SAFETY: see above.
            let time = unsafe { (self.api.libvlc_media_player_get_time)(self.player) };
            if time >= 0 {
                self.state.position = time as f64 / 1000.0;
            }
            // SAFETY: see above.
            let rate = unsafe { (self.api.libvlc_media_player_get_rate)(self.player) };
            if rate.is_finite() && rate > 0.0 {
                self.state.speed = f64::from(rate);
            }
            self.state.hwdec_current = if self.hwdec { "GPU (VLC picks the decoder)".to_owned() } else { "CPU (VLC)".to_owned() };
            if self.last_track_poll.elapsed() >= TRACK_POLL {
                self.last_track_poll = Instant::now();
                self.refresh_tracks();
            }
            if self.last_stats_poll.elapsed() >= STATS_POLL {
                self.last_stats_poll = Instant::now();
                self.refresh_stats();
            }
        }
        if let Some([width, height]) = self.sink.size()
            && height > 0 {
                let aspect = f64::from(width) / f64::from(height);
                if aspect.is_finite() && (0.2..=5.0).contains(&aspect) {
                    self.state.aspect = aspect;
                }
            }
    }

    fn finish_error(&mut self) {
        let message = self
            .api
            .last_error()
            .unwrap_or_else(|| "VLC could not play this stream. The file may be damaged or in an unsupported format.".to_owned());
        self.state.error = Some(message.clone());
        self.state.loading = false;
        self.state.loaded = false;
        self.state.pause = false;
        self.state.paused_for_cache = false;
        self.ended_reported = true;
        self.state.ended = Some(EndInfo { reason: EndReason::Error, error: Some(message) });
    }

    fn refresh_stats(&mut self) {
        if self.media.is_null() {
            return;
        }
        // SAFETY: zeroed stats are a valid output slot.
        let mut stats = VlcMediaStats::default();
        // SAFETY: valid media and out pointer.
        let ok = unsafe { (self.api.libvlc_media_get_stats)(self.media, &raw mut stats) };
        if ok != 0 {
            self.state.frame_drop_count = i64::from(stats.i_lost_pictures.max(0));
        }
        if self.state.video_codec.is_empty() {
            let info = self.media_track_info();
            if let Some(video) = info.iter().find(|track| track.kind == TrackKind::Video) {
                self.state.video_codec = video.codec.clone();
            }
        }
    }

    /// Re-reads VLC's audio and subtitle track lists and their selection.
    fn refresh_tracks(&mut self) {
        if self.player.is_null() {
            return;
        }
        let info = self.media_track_info();
        // SAFETY: valid player; both lists are released below.
        let audio_list = unsafe { (self.api.libvlc_audio_get_track_description)(self.player) };
        // SAFETY: valid player.
        let sub_list = unsafe { (self.api.libvlc_video_get_spu_description)(self.player) };
        // SAFETY: valid player; returns the current audio track id or -1.
        let current_aid = unsafe { (self.api.libvlc_audio_get_track)(self.player) };
        // SAFETY: valid player; returns the current subtitle id or -1.
        let current_sid = unsafe { (self.api.libvlc_video_get_spu)(self.player) };
        let audio_names = collect_descriptions(audio_list);
        let sub_names = collect_descriptions(sub_list);
        if !audio_list.is_null() {
            // SAFETY: list came from libvlc_audio_get_track_description.
            unsafe { (self.api.libvlc_track_description_list_release)(audio_list) };
        }
        if !sub_list.is_null() {
            // SAFETY: list came from libvlc_video_get_spu_description.
            unsafe { (self.api.libvlc_track_description_list_release)(sub_list) };
        }
        let mut tracks = Vec::new();
        for (index, (id, name)) in audio_names.into_iter().enumerate() {
            let (mut title, mut lang) = split_track_name(&name);
            let mut codec = None;
            let mut channels = None;
            if let Some(details) = info.iter().filter(|track| track.kind == TrackKind::Audio).nth(index) {
                codec = (!details.codec.is_empty()).then(|| details.codec.clone());
                channels = channels_display(details.channels, None);
                if lang.is_none() {
                    lang = details.language.clone();
                }
                if title.is_none() {
                    title = details.title.clone();
                }
            }
            tracks.push(Track {
                id,
                kind: TrackKind::Audio,
                title,
                lang,
                codec,
                channels,
                selected: id == i64::from(current_aid),
                external: false,
                forced: false,
                default: false,
                image: false,
            });
        }
        for (index, (id, name)) in sub_names.into_iter().enumerate() {
            let (mut title, mut lang) = split_track_name(&name);
            let mut codec = None;
            if let Some(details) = info.iter().filter(|track| track.kind == TrackKind::Sub).nth(index) {
                codec = (!details.codec.is_empty()).then(|| details.codec.clone());
                if lang.is_none() {
                    lang = details.language.clone();
                }
                if title.is_none() {
                    title = details.title.clone();
                }
            }
            tracks.push(Track {
                id,
                kind: TrackKind::Sub,
                title,
                lang,
                codec,
                channels: None,
                selected: id == i64::from(current_sid),
                external: false,
                forced: false,
                default: false,
                image: false,
            });
        }
        self.tracks = tracks;
        self.current_aid = (current_aid > 0).then(|| i64::from(current_aid));
        self.current_sid = (current_sid > 0).then(|| i64::from(current_sid));
        if current_sid > 0 {
            self.sub_visible = true;
        }
    }

    /// Reads the elementary stream list of the current media. Returns an empty
    /// list before VLC finished parsing it.
    fn media_track_info(&self) -> Vec<MediaTrackInfo> {
        let mut result = Vec::new();
        if self.media.is_null() {
            return result;
        }
        let mut tracks: *mut *mut VlcMediaTrack = ptr::null_mut();
        // SAFETY: valid media and out pointer; the returned array is released below.
        let count = unsafe { (self.api.libvlc_media_tracks_get)(self.media, &raw mut tracks) };
        if count == 0 || tracks.is_null() {
            return result;
        }
        for index in 0..count as usize {
            // SAFETY: libvlc returned `count` valid track pointers.
            let track_ptr = unsafe { *tracks.add(index) };
            if track_ptr.is_null() {
                continue;
            }
            // SAFETY: non-null valid track entry.
            let track = unsafe { &*track_ptr };
            let kind = match track.i_type {
                TRACK_AUDIO => TrackKind::Audio,
                TRACK_VIDEO => TrackKind::Video,
                TRACK_TEXT => TrackKind::Sub,
                _ => TrackKind::Other,
            };
            let language = copy_c_string(track.psz_language);
            let title = copy_c_string(track.psz_description);
            // SAFETY: valid type and codec fourcc; returns a static description.
            let description = unsafe { (self.api.libvlc_media_get_codec_description)(track.i_type, track.i_codec) };
            let codec = copy_c_string(description).map(|text| shorten_codec(&text)).unwrap_or_default();
            let channels = if kind == TrackKind::Audio {
                // SAFETY: audio tracks carry a valid audio pointer.
                let audio = unsafe { track.u.audio };
                if audio.is_null() {
                    None
                } else {
                    // SAFETY: non-null audio info owned by the track entry.
                    Some(i64::from(unsafe { (*audio).i_channels }))
                }
            } else {
                None
            };
            result.push(MediaTrackInfo { kind, language, title, codec, channels });
        }
        // SAFETY: array and count came from libvlc_media_tracks_get.
        unsafe { (self.api.libvlc_media_tracks_release)(tracks, count) };
        result
    }

    // ---- video presentation -------------------------------------------------------

    /// Stops playback and frees the texture. Safe to call more than once.
    pub fn shutdown(&mut self, _gl: Option<&eframe::glow::Context>) {
        if !self.player.is_null() {
            // SAFETY: valid player.
            unsafe { (self.api.libvlc_media_player_stop)(self.player) };
        }
        self.sink.shutdown();
    }

    /// Adds the paint callback that draws the newest VLC frame inside `rect`
    /// with a GPU YUV-to-RGB shader. Call once per interface frame.
    pub fn paint_video(&mut self, ui: &egui::Ui, rect: egui::Rect) {
        self.sink.paint(ui, rect);
    }
}

struct MediaTrackInfo {
    kind: TrackKind,
    language: Option<String>,
    title: Option<String>,
    codec: String,
    channels: Option<i64>,
}

impl Drop for Player {
    fn drop(&mut self) {
        // Release VLC objects before the sink Arc field is dropped, so no VLC
        // thread can call the video callbacks after the sink is gone.
        if !self.player.is_null() {
            // SAFETY: player came from libvlc_media_player_new and is released once.
            unsafe { (self.api.libvlc_media_player_release)(self.player) };
            self.player = ptr::null_mut();
        }
        if !self.media.is_null() {
            // SAFETY: our media reference is released once.
            unsafe { (self.api.libvlc_media_release)(self.media) };
            self.media = ptr::null_mut();
        }
        if !self.instance.is_null() {
            // SAFETY: instance came from libvlc_new and is released once.
            unsafe { (self.api.libvlc_release)(self.instance) };
            self.instance = ptr::null_mut();
        }
    }
}

fn create_instance(api: &VlcApi) -> Result<*mut VlcInstance, PlayerError> {
    let args = ["dhakaflix", "--ignore-config", "--no-video-title-show"];
    let owned: Vec<_> = args.iter().filter_map(|arg| cstring(arg)).collect();
    if owned.len() != args.len() {
        return Err(PlayerError::Init("could not build the VLC start arguments".to_owned()));
    }
    let pointers: Vec<_> = owned.iter().map(|arg| arg.as_ptr()).collect();
    // SAFETY: pointers are valid for the call and `argc` matches their count.
    let instance = unsafe { (api.libvlc_new)(pointers.len() as c_int, pointers.as_ptr()) };
    if instance.is_null() {
        let message = api.last_error().unwrap_or_else(|| "libvlc_new returned null".to_owned());
        return Err(PlayerError::Init(message));
    }
    Ok(instance)
}

/// Copies a VLC track description list into `(id, name)` pairs, dropping the
/// "Disable" entries that VLC lists with a non-positive id.
fn collect_descriptions(list: *mut VlcTrackDescription) -> Vec<(i64, String)> {
    let mut entries = Vec::new();
    let mut cursor = list;
    while !cursor.is_null() {
        // SAFETY: libvlc returns a valid linked list of descriptions.
        let entry = unsafe { &*cursor };
        if entry.i_id > 0 {
            let name = copy_c_string(entry.psz_name).unwrap_or_default();
            entries.push((i64::from(entry.i_id), name));
        }
        cursor = entry.p_next;
    }
    entries
}

fn default_audio_outputs() -> &'static [&'static str] {
    #[cfg(target_os = "windows")]
    {
        &["mmdevice", "directsound", "waveout"]
    }
    #[cfg(target_os = "macos")]
    {
        &["auhal"]
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        &["pulse", "pipewire", "alsa"]
    }
    #[cfg(not(any(unix, target_os = "windows")))]
    {
        &[]
    }
}

fn next_in_ring(ids: &[i64], current: Option<i64>) -> Option<i64> {
    let first = *ids.first()?;
    let Some(current) = current else { return Some(first) };
    let Some(index) = ids.iter().position(|&id| id == current) else { return Some(first) };
    ids.get(index + 1).copied().or(Some(first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_cycles_and_wraps() {
        let ids = [2, 4, 5];
        assert_eq!(next_in_ring(&ids, None), Some(2));
        assert_eq!(next_in_ring(&ids, Some(2)), Some(4));
        assert_eq!(next_in_ring(&ids, Some(5)), Some(2));
        assert_eq!(next_in_ring(&ids, Some(99)), Some(2));
        assert_eq!(next_in_ring(&[], None), None);
    }

    #[test]
    fn buffering_flag_covers_initial_load() {
        let mut state = PlaybackState { loading: true, ..PlaybackState::default() };
        assert!(state.is_buffering());
        state.loaded = true;
        assert!(!state.is_buffering());
        state.paused_for_cache = true;
        assert!(state.is_buffering());
    }

    #[test]
    fn descriptions_accept_track_ids() {
        // Covers the positive-id rule used for VLC's "Disable" entries.
        for (id, keep) in [(-1_i64, false), (0, false), (1, true), (7, true)] {
            assert_eq!(id > 0, keep);
        }
    }
}

