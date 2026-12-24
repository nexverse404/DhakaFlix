//! Turns messy release file and folder names into structured metadata.
//!
//! The parser is deliberately layered: strict season/episode forms win, then
//! looser "Episode 4" / "1x04" / anime " - 04" forms, then folder hints. New
//! naming schemes are handled by these fallbacks instead of a lookup table.

// The parser's regexes are compile-time constants compiled once into OnceLock
// cells; an invalid pattern would be a programming error, not user input.
#![allow(clippy::expect_used)]

use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Quality {
    #[default]
    Unknown,
    P480,
    P720,
    P1080,
    P1440,
    P2160,
}

impl Quality {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unknown => "",
            Self::P480 => "480p",
            Self::P720 => "720p",
            Self::P1080 => "1080p",
            Self::P1440 => "1440p",
            Self::P2160 => "4K",
        }
    }

    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Unknown => 0,
            Self::P480 => 1,
            Self::P720 => 2,
            Self::P1080 => 3,
            Self::P1440 => 4,
            Self::P2160 => 5,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VideoCodec {
    #[default]
    Unknown,
    H264,
    Hevc,
    Mpeg4,
    Av1,
    Vp9,
    Xvid,
    Vc1,
    Mpeg2,
}

impl VideoCodec {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unknown => "",
            Self::H264 => "H.264",
            Self::Hevc => "H.265",
            Self::Mpeg4 => "MPEG-4",
            Self::Av1 => "AV1",
            Self::Vp9 => "VP9",
            Self::Xvid => "Xvid",
            Self::Vc1 => "VC-1",
            Self::Mpeg2 => "MPEG-2",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AudioCodec {
    #[default]
    Unknown,
    Aac,
    Ac3,
    Eac3,
    Dts,
    TrueHd,
    Mp3,
    Flac,
    Opus,
    Vorbis,
    Pcm,
}

impl AudioCodec {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unknown => "",
            Self::Aac => "AAC",
            Self::Ac3 => "AC-3",
            Self::Eac3 => "E-AC-3",
            Self::Dts => "DTS",
            Self::TrueHd => "TrueHD",
            Self::Mp3 => "MP3",
            Self::Flac => "FLAC",
            Self::Opus => "Opus",
            Self::Vorbis => "Vorbis",
            Self::Pcm => "PCM",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    #[default]
    Unknown,
    WebDl,
    WebRip,
    BluRay,
    BrRip,
    Remux,
    Hdtv,
    HdRip,
    DvdRip,
    Dvd,
    PreHd,
    Cam,
    TvRip,
}

impl Source {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unknown => "",
            Self::WebDl => "WEB-DL",
            Self::WebRip => "WEBRip",
            Self::BluRay => "BluRay",
            Self::BrRip => "BRRip",
            Self::Remux => "Remux",
            Self::Hdtv => "HDTV",
            Self::HdRip => "HDRip",
            Self::DvdRip => "DVDRip",
            Self::Dvd => "DVD",
            Self::PreHd => "Pre-HD",
            Self::Cam => "CAM",
            Self::TvRip => "TVRip",
        }
    }
}

/// Metadata parsed from one release name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileInfo {
    pub season: Option<u16>,
    pub episode: Option<u16>,
    pub episode_end: Option<u16>,
    pub episode_title: Option<String>,
    pub year: Option<u16>,
    pub quality: Quality,
    pub source: Source,
    pub video: VideoCodec,
    pub audio: AudioCodec,
    pub channels: Option<String>,
    pub bit_depth: Option<u8>,
    pub languages: Vec<String>,
    pub group: Option<String>,
    pub dual_audio: bool,
    pub multi_audio: bool,
    pub subbed: bool,
    pub hdr: bool,
    pub three_d: bool,
}

impl FileInfo {
    /// Short badge labels, strongest facts first. No invented metadata.
    #[must_use]
    pub fn badges(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(8);
        if self.quality != Quality::Unknown {
            out.push(self.quality.label().to_owned());
        }
        if self.video != VideoCodec::Unknown {
            out.push(self.video.label().to_owned());
        }
        if self.bit_depth == Some(10) {
            out.push("10-bit".to_owned());
        }
        if self.source != Source::Unknown {
            out.push(self.source.label().to_owned());
        }
        if self.hdr {
            out.push("HDR".to_owned());
        }
        if self.three_d {
            out.push("3D".to_owned());
        }
        if !self.audio_codec_label().is_empty() {
            out.push(self.audio_codec_label());
        }
        if self.dual_audio {
            out.push("Dual audio".to_owned());
        } else if self.multi_audio {
            out.push("Multi audio".to_owned());
        }
        if self.subbed {
            out.push("Subtitles".to_owned());
        }
        for language in &self.languages {
            if !out.iter().any(|badge| badge == language) {
                out.push(language.clone());
            }
        }
        out
    }

    #[must_use]
    pub fn audio_codec_label(&self) -> String {
        let mut label = self.audio.label().to_owned();
        if let Some(channels) = &self.channels {
            if !label.is_empty() {
                label.push(' ');
            }
            label.push_str(channels);
        }
        label
    }

    /// Human summary line for lists: `1080p · H.265 · WEB-DL · AAC 5.1`.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut parts: Vec<String> = Vec::with_capacity(5);
        if self.quality != Quality::Unknown {
            parts.push(self.quality.label().to_owned());
        }
        if self.video != VideoCodec::Unknown {
            parts.push(self.video.label().to_owned());
        }
        if self.source != Source::Unknown {
            parts.push(self.source.label().to_owned());
        }
        let audio = self.audio_codec_label();
        if !audio.is_empty() {
            parts.push(audio);
        }
        if self.three_d {
            parts.push("3D".to_owned());
        }
        parts.join(" · ")
    }

    /// Merges facts from another file or folder into this one without losing
    /// existing values.
    pub fn absorb(&mut self, other: FileInfo) {
        if self.year.is_none() {
            self.year = other.year;
        }
        if other.quality.rank() > self.quality.rank() {
            self.quality = other.quality;
        }
        if self.source == Source::Unknown {
            self.source = other.source;
        }
        if self.video == VideoCodec::Unknown {
            self.video = other.video;
        }
        if self.audio == AudioCodec::Unknown {
            self.audio = other.audio;
        }
        if self.channels.is_none() {
            self.channels = other.channels;
        }
        if self.bit_depth.is_none() {
            self.bit_depth = other.bit_depth;
        }
        for language in other.languages {
            if !self.languages.iter().any(|known| known.eq_ignore_ascii_case(&language)) {
                self.languages.push(language);
            }
        }
        self.dual_audio |= other.dual_audio;
        self.multi_audio |= other.multi_audio;
        self.subbed |= other.subbed;
        self.hdr |= other.hdr;
        self.three_d |= other.three_d;
    }
}

/// Folder-level facts. `title` has year and technical tags removed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderMeta {
    pub title: String,
    pub year: Option<u16>,
    pub end_year: Option<u16>,
    pub info: FileInfo,
}

fn re_season_episode() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:^|[^a-z0-9])s(\d{1,2})[ ._\-]*e(\d{1,3})(?:[ ._\-]*(?:-|to)[ ._\-]*e?(\d{1,3})|[ ._\-]*e(\d{1,3}))?(?:[^0-9]|$)",
        )
        .expect("valid season/episode regex")
    })
}

fn re_season_word() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[^a-z0-9])season[ ._\-]*(\d{1,2})[ ._\-]*(?:episode|ep|e)[ ._\-]*(\d{1,3})(?:[^0-9]|$)")
            .expect("valid season word regex")
    })
}

fn re_alt_episode() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[^a-z0-9])(\d{1,2})x(\d{2,3})(?:[^0-9]|$)")
            .expect("valid NxNN regex")
    })
}

fn re_episode_word() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[^a-z0-9])(?:episode|ep|e)[ ._\-]*(\d{1,3})(?:[^0-9a-z]|$)")
            .expect("valid episode word regex")
    })
}

fn re_season_only() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[^a-z0-9])season[ ._\-]*(\d{1,2})(?:[^0-9]|$)")
            .expect("valid season-only regex")
    })
}

fn re_anime_dash() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?:^|\s)-\s*(\d{1,3})(?:v\d)?(?:[^0-9]|$)").expect("valid anime dash regex")
    })
}

fn re_quality() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[^a-z0-9])(2160p|4k|1440p|1080p|720p|576p|480p|360p|240p)(?:[^a-z0-9]|$)")
            .expect("valid quality regex")
    })
}

fn re_year_paren() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\(\s*(?:tv\s+)?(?:mini\s+)?(?:web\s+)?(?:series|cartoon|documentary|show|movie|animation|special)?\s*((?:19|20)\d{2})(?:\s*(?:–|—|-|to)\s*((?:19|20)\d{2})?)?\s*\)",
        )
        .expect("valid year regex")
    })
}

fn re_group() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"-([A-Za-z0-9][A-Za-z0-9.]{1,23})$").expect("valid group regex")
    })
}

fn re_lang() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[^a-z])(english|eng|hindi|hin|bengali|bangla|ben|tamil|telugu|malayalam|kannada|korean|kor|japanese|jpn|jap|chinese|mandarin|french|fre|spanish|spa|german|ger|arabic|urdu|turkish|russian|rus|portuguese|italian|ita|thai|indonesian|vietnamese|swedish|danish|dutch|polish|norwegian|punjabi|marathi|gujarati|sinhala|nepali|malay)")
            .expect("valid language regex")
    })
}

fn canonical_language(token: &str) -> Option<&'static str> {
    Some(match token.to_ascii_lowercase().as_str() {
        "english" | "eng" => "English",
        "hindi" | "hin" => "Hindi",
        "bengali" | "bangla" | "ben" => "Bengali",
        "tamil" => "Tamil",
        "telugu" => "Telugu",
        "malayalam" => "Malayalam",
        "kannada" => "Kannada",
        "korean" | "kor" => "Korean",
        "japanese" | "jpn" | "jap" => "Japanese",
        "chinese" | "mandarin" => "Chinese",
        "french" | "fre" => "French",
        "spanish" | "spa" => "Spanish",
        "german" | "ger" => "German",
        "arabic" => "Arabic",
        "urdu" => "Urdu",
        "turkish" => "Turkish",
        "russian" | "rus" => "Russian",
        "portuguese" => "Portuguese",
        "italian" | "ita" => "Italian",
        "thai" => "Thai",
        "indonesian" => "Indonesian",
        "vietnamese" => "Vietnamese",
        "swedish" => "Swedish",
        "danish" => "Danish",
        "dutch" => "Dutch",
        "polish" => "Polish",
        "norwegian" => "Norwegian",
        "punjabi" => "Punjabi",
        "marathi" => "Marathi",
        "gujarati" => "Gujarati",
        "sinhala" => "Sinhala",
        "nepali" => "Nepali",
        "malay" => "Malay",
        _ => return None,
    })
}

/// Lowercase alphanumeric tokens; `h.264` becomes `h`, `264`.
fn tokens(lower: &str) -> Vec<&str> {
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect()
}

fn has_pair(tokens: &[&str], a: &str, b: &str) -> bool {
    tokens.windows(2).any(|w| w[0] == a && w[1] == b)
}

/// Canonical language names found in arbitrary text (folder paths, names).
#[must_use]
pub fn languages_in(text: &str) -> Vec<String> {
    detect_languages(&text.to_lowercase())
}

fn detect_languages(lower: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // `ESub` / `ESubs` is a release tag for English subtitles.
    let has_esub = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|token| token == "esub" || token == "esubs");
    if has_esub {
        out.push("English".to_owned());
    }
    for caps in re_lang().captures_iter(lower) {
        let Some(matched) = caps.get(1) else { continue };
        // The pattern has no look-ahead (unsupported by `regex`), so the word
        // boundary after the token is checked here.
        if lower[matched.end()..].chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
            continue;
        }
        let Some(language) = canonical_language(matched.as_str()) else {
            continue;
        };
        if !out.iter().any(|known| known == language) {
            out.push(language.to_owned());
        }
    }
    out
}

fn detect_quality(lower: &str) -> Quality {
    let mut best = Quality::Unknown;
    for caps in re_quality().captures_iter(lower) {
        let Some(token) = caps.get(1) else { continue };
        let quality = match token.as_str().to_ascii_lowercase().as_str() {
            "2160p" | "4k" => Quality::P2160,
            "1440p" => Quality::P1440,
            "1080p" => Quality::P1080,
            "720p" => Quality::P720,
            "576p" | "480p" | "360p" | "240p" => Quality::P480,
            _ => Quality::Unknown,
        };
        if quality.rank() > best.rank() {
            best = quality;
        }
    }
    best
}

fn detect_source(lower: &str, tokens: &[&str]) -> Source {
    if has_pair(tokens, "web", "dl") || lower.contains("web-dl") || lower.contains("webdl") {
        return Source::WebDl;
    }
    if lower.contains("web-rip") || lower.contains("webrip") || has_pair(tokens, "web", "rip") {
        return Source::WebRip;
    }
    if lower.contains("blu-ray") || lower.contains("bluray") || has_pair(tokens, "blu", "ray") {
        return Source::BluRay;
    }
    if tokens.iter().any(|t| matches!(*t, "brrip" | "bdrip" | "bdremux")) {
        return if tokens.contains(&"remux") { Source::Remux } else { Source::BrRip };
    }
    if tokens.contains(&"remux") {
        return Source::Remux;
    }
    if tokens.iter().any(|t| matches!(*t, "hdtc" | "hdts" | "predvd" | "predvdrip" | "prehd" | "prehdrip" | "hdtsrip")) {
        return Source::PreHd;
    }
    if tokens.contains(&"hdtv") {
        return Source::Hdtv;
    }
    if tokens.iter().any(|t| matches!(*t, "hdrip" | "hd-rip")) {
        return Source::HdRip;
    }
    if tokens.iter().any(|t| matches!(*t, "dvdrip" | "dvdscr" | "dvdr")) {
        return Source::DvdRip;
    }
    if tokens.contains(&"dvd") {
        return Source::Dvd;
    }
    if tokens.iter().any(|t| matches!(*t, "cam" | "camrip" | "hdcam" | "ts")) {
        return Source::Cam;
    }
    if tokens.contains(&"tvrip") {
        return Source::TvRip;
    }
    Source::Unknown
}

fn detect_video(lower: &str, tokens: &[&str]) -> VideoCodec {
    if tokens.iter().any(|t| matches!(*t, "x265" | "h265" | "hevc")) || lower.contains("h.265") || lower.contains("h-265") {
        return VideoCodec::Hevc;
    }
    if tokens.iter().any(|t| matches!(*t, "x264" | "h264" | "avc")) || lower.contains("h.264") || lower.contains("h-264") {
        return VideoCodec::H264;
    }
    if tokens.iter().any(|t| matches!(*t, "xvid" | "divx")) {
        return VideoCodec::Xvid;
    }
    if tokens.iter().any(|t| matches!(*t, "av1" | "av01")) {
        return VideoCodec::Av1;
    }
    if tokens.contains(&"vp9") {
        return VideoCodec::Vp9;
    }
    if tokens.contains(&"vc1") {
        return VideoCodec::Vc1;
    }
    if tokens.iter().any(|t| matches!(*t, "mpeg2" | "mpg2")) {
        return VideoCodec::Mpeg2;
    }
    if tokens.iter().any(|t| matches!(*t, "mpeg4" | "mp4v" | "xvid4")) {
        return VideoCodec::Mpeg4;
    }
    VideoCodec::Unknown
}

fn detect_audio(lower: &str, tokens: &[&str]) -> AudioCodec {
    if tokens.iter().any(|t| matches!(*t, "truehd" | "atmos")) {
        return AudioCodec::TrueHd;
    }
    if tokens.contains(&"dts") || tokens.iter().any(|t| t.starts_with("dts")) || lower.contains("dts-hd") {
        return AudioCodec::Dts;
    }
    if tokens.iter().any(|t| matches!(*t, "eac3" | "ddp" | "ddp5" | "ddp2" | "ddplus")) || lower.contains("e-ac3") || lower.contains("dd+") {
        return AudioCodec::Eac3;
    }
    if tokens.contains(&"ac3") || tokens.contains(&"dd") || tokens.contains(&"dd5") || lower.contains("dolby digital") {
        return AudioCodec::Ac3;
    }
    if tokens.iter().any(|t| t.starts_with("aac")) || has_pair(tokens, "aac", "2") || lower.contains("aac2") {
        return AudioCodec::Aac;
    }
    if tokens.iter().any(|t| matches!(*t, "flac" | "flac2")) {
        return AudioCodec::Flac;
    }
    if tokens.contains(&"opus") {
        return AudioCodec::Opus;
    }
    if tokens.contains(&"vorbis") {
        return AudioCodec::Vorbis;
    }
    if tokens.iter().any(|t| matches!(*t, "mp3" | "mp3l")) {
        return AudioCodec::Mp3;
    }
    if tokens.iter().any(|t| matches!(*t, "pcm" | "lpcm")) {
        return AudioCodec::Pcm;
    }
    AudioCodec::Unknown
}

fn detect_channels(lower: &str, tokens: &[&str]) -> Option<String> {
    for channels in ["7.1", "5.1", "2.0"] {
        if lower.contains(channels) {
            return Some(channels.to_owned());
        }
    }
    for token in tokens {
        match *token {
            "8ch" => return Some("7.1".to_owned()),
            "6ch" => return Some("5.1".to_owned()),
            "2ch" => return Some("2.0".to_owned()),
            _ => {}
        }
    }
    None
}

fn detect_bit_depth(lower: &str, tokens: &[&str]) -> Option<u8> {
    for depth in [12_u8, 10, 8] {
        let glued = format!("{depth}bit");
        if tokens.contains(&glued.as_str()) || lower.contains(&format!("{depth}-bit")) {
            return Some(depth);
        }
    }
    None
}

fn is_tech_token(token: &str) -> bool {
    let token = token.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    if token.is_empty() {
        return false;
    }
    let lower = token.to_ascii_lowercase();
    const EXACT: &[&str] = &[
        "4k", "2160p", "1440p", "1080p", "1080", "720p", "720", "576p", "480p", "480", "360p", "240p",
        "web", "dl", "webdl", "webrip", "web-dl", "bluray", "blu-ray", "brrip", "bdrip", "remux",
        "hdtv", "hdrip", "dvdrip", "dvdscr", "dvd", "predvd", "prehd", "hdts", "hdtc", "cam", "camrip",
        "tvrip", "x264", "x265", "h264", "h265", "h.264", "h.265", "hevc", "avc", "xvid", "divx",
        "av1", "vp9", "vc1", "mpeg2", "mpeg4", "mp4v", "aac", "ac3", "eac3", "e-ac3", "ddp", "dd+",
        "dd", "dts", "dts-hd", "truehd", "atmos", "flac", "mp3", "opus", "vorbis", "pcm", "lpcm",
        "10bit", "10-bit", "8bit", "12bit", "esub", "esubs", "msub", "msubs", "subs", "sub", "subbed",
        "dual", "multi", "hdr", "hdr10", "dovi", "3d", "hsbs", "sbs", "half-sbs", "5.1", "7.1",
        "2.0", "6ch", "2ch", "8ch", "x", "hindi", "english", "dubbed", "org", "hq", "predvdrip",
        "prehdrip", "hd-rip", "hdtsrip", "bdremux", "amzn", "nf", "dsnp", "hulu", "zee5", "sonyliv",
    ];
    if EXACT.contains(&lower.as_str()) {
        return true;
    }
    if lower.starts_with("aac") || lower.starts_with("ddp") || lower.starts_with("dd") && lower.chars().nth(2).is_some_and(|c| c.is_ascii_digit()) {
        return true;
    }
    if lower.starts_with("dts") || lower.ends_with("bit") && lower[..lower.len() - 3].chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    if lower.starts_with("x26") || lower.starts_with("h26") {
        return true;
    }
    // Only a token that is itself a language name counts as a tag: "hindi"
    // is a tag, but "Ben-Hur" and "Hindustan" must stay in the title.
    re_lang().find(&lower).is_some_and(|m| m.start() == 0 && m.end() == lower.len())
}

/// Like [`is_tech_token`], but also treats `HEVC-PSA` or `6CH-MRN` (a
/// technical token followed by a release-group suffix) as technical.
fn is_tech_segment(segment: &str) -> bool {
    if is_tech_token(segment) {
        return true;
    }
    // Compound tags such as "1080p+720p" or "1080p-WEB-DL" are technical only
    // when every hyphen/plus separated part is a tag; "Ben-Hur" is a title.
    let mut parts = segment.split(['-', '+']).filter(|part| !part.is_empty());
    let mut any = false;
    for part in &mut parts {
        any = true;
        if !is_tech_token(part) {
            return false;
        }
    }
    any
}

/// Removes technical release tags that follow an episode title.
fn cut_tech_tail(candidate: &str) -> &str {
    let mut segment_start = 0_usize;
    for (idx, ch) in candidate.char_indices() {
        let technical_stop = matches!(ch, '[' | '(' | ']' | ')' | '{' | '}');
        if technical_stop {
            return &candidate[..idx];
        }
        if ch.is_whitespace() || ch == '.' || ch == '_' || ch == '-' || ch == '+' {
            if idx > segment_start && is_tech_segment(&candidate[segment_start..idx]) {
                return &candidate[..segment_start];
            }
            segment_start = idx + ch.len_utf8();
        }
    }
    if segment_start < candidate.len() && is_tech_segment(&candidate[segment_start..]) {
        return &candidate[..segment_start];
    }
    candidate
}

fn clean_episode_title(raw: &str) -> Option<String> {
    let trimmed = raw.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
    let cut = cut_tech_tail(trimmed);
    let cleaned = cut
        .trim_matches(|c: char| matches!(c, ' ' | '.' | '_' | '-' | '–' | '—' | ':' | ',' | ']' | '[' | ')' | '('))
        .replace(['.', '_'], " ");
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() || is_tech_segment(&collapsed) {
        return None;
    }
    let mut title = collapsed;
    if title.chars().count() > 96 {
        let boundary = title.char_indices().nth(93).map_or(title.len(), |(i, _)| i);
        title.truncate(boundary);
        title = title.trim_end().to_owned();
        title.push('…');
    }
    Some(title)
}


fn re_eps_range() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)eps?\.?\s*(\d{1,3})\s*[–\-~]\s*(\d{1,3})").expect("valid episode range regex"))
}

fn re_brackets() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[[^\]]*\]").expect("valid bracket regex"))
}

fn re_leading_index() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\s*\d{1,3}\.\s+").expect("valid leading index regex"))
}

fn season_folder_res() -> &'static [Regex] {
    static RES: OnceLock<Vec<Regex>> = OnceLock::new();
    RES.get_or_init(|| {
        [
            r"(?i)^\s*season[ ._\-]*(\d{1,2})\b",
            r"(?i)^\s*s(\d{1,2})\b",
            r"(?i)^\s*series[ ._\-]*(\d{1,2})\b",
            r"(?i)^\s*(?:complete[ ._\-]*)?season[ ._\-]*(\d{1,2})\b",
        ]
        .into_iter()
        .filter_map(|pattern| Regex::new(pattern).ok())
        .collect()
    })
}

/// Parses a media file name. `season_hint` and `series` come from its folder.
#[must_use]
pub fn parse_file(name: &str, season_hint: Option<u16>, series: bool) -> FileInfo {
    let stem = name.rsplit_once('.').map_or(name, |(left, _)| left);
    let lower = stem.to_lowercase();
    let toks = tokens(&lower);

    let mut info = FileInfo {
        quality: detect_quality(&lower),
        source: detect_source(&lower, &toks),
        video: detect_video(&lower, &toks),
        audio: detect_audio(&lower, &toks),
        channels: detect_channels(&lower, &toks),
        bit_depth: detect_bit_depth(&lower, &toks),
        languages: detect_languages(&lower),
        dual_audio: lower.contains("dual audio") || lower.contains("dual-audio") || lower.contains("dual.audio") || toks.contains(&"dual"),
        multi_audio: lower.contains("multi audio") || lower.contains("multi-audio") || lower.contains("multi.audio") || lower.contains("tri audio") || toks.contains(&"multi"),
        subbed: toks.iter().any(|t| matches!(*t, "esub" | "esubs" | "msub" | "msubs" | "subs" | "subbed" | "softsub" | "hardsub"))
            || lower.contains("eng sub") || lower.contains("english sub"),
        hdr: toks.iter().any(|t| matches!(*t, "hdr" | "hdr10" | "dovi")) || lower.contains("dolby vision"),
        three_d: toks.contains(&"3d") || lower.contains("hsbs") || lower.contains("half-sbs") || toks.contains(&"sbs"),
        ..FileInfo::default()
    };
    info.year = extract_year(&lower, &toks);
    if let Some(group) = re_group().captures(stem).and_then(|caps| caps.get(1)).map(|m| m.as_str()) {
        let group_lower = group.to_ascii_lowercase();
        if !is_tech_token(&group_lower) && group.chars().any(|c| c.is_ascii_alphabetic()) {
            info.group = Some(group.to_owned());
        }
    }

    // 1. S01E02 forms, including two-episode ranges.
    let mut episode_span: Option<(usize, usize)> = None;
    if let Some(caps) = re_season_episode().captures(stem) {
        info.season = caps.get(1).and_then(|m| m.as_str().parse().ok());
        info.episode = caps.get(2).and_then(|m| m.as_str().parse().ok());
        let range_end = caps.get(3).or_else(|| caps.get(4)).and_then(|m| m.as_str().parse::<u16>().ok());
        if let (Some(start), Some(end)) = (info.episode, range_end)
            && end > start && end <= 999 {
                info.episode_end = Some(end);
            }
        if let Some(m) = caps.get(0) {
            episode_span = Some((m.start(), m.end()));
        }
    }

    // 2. "Season 1 Episode 02" and "1x02".
    if info.episode.is_none()
        && let Some(caps) = re_season_word().captures(stem) {
            info.season = caps.get(1).and_then(|m| m.as_str().parse().ok());
            info.episode = caps.get(2).and_then(|m| m.as_str().parse().ok());
            if let Some(m) = caps.get(0) {
                episode_span = Some((m.start(), m.end()));
            }
        }
    if info.episode.is_none() && (series || season_hint.is_some())
        && let Some(caps) = re_alt_episode().captures(stem) {
            let season = caps.get(1).and_then(|m| m.as_str().parse::<u16>().ok());
            let episode = caps.get(2).and_then(|m| m.as_str().parse::<u16>().ok());
            // Reject camera names like "10x10 (2018)" even inside a series section.
            let plausible = episode.is_some_and(|e| e >= 1)
                && caps.get(0).is_some_and(|m| !stem[m.end()..].trim_start().starts_with('('));
            if plausible {
                info.season = season;
                info.episode = episode;
                if let Some(m) = caps.get(0) {
                    episode_span = Some((m.start(), m.end()));
                }
            }
        }

    // 3. Season without episode.
    if info.season.is_none()
        && let Some(caps) = re_season_only().captures(stem) {
            info.season = caps.get(1).and_then(|m| m.as_str().parse().ok());
        }
    if info.season.is_none() {
        info.season = season_hint;
    }

    // 4. "Episode 12" / "Ep 12" / standalone "E12".
    if info.episode.is_none()
        && let Some(caps) = re_episode_word().captures(stem)
            && let Some(m) = caps.get(1) {
                info.episode = m.as_str().parse().ok();
                episode_span = Some((m.start(), m.end()));
            }

    // 5. Anime style "Show Name - 04 [720p]".
    if info.episode.is_none() && series
        && let Some(caps) = re_anime_dash().captures(stem)
            && let Some(m) = caps.get(1) {
                let value: u16 = m.as_str().parse().unwrap_or_default();
                let after = &stem[m.end()..];
                let looks_like_year = (1900..=2035).contains(&value) && after.trim().is_empty();
                if value > 0 && value < 1000 && !looks_like_year {
                    info.episode = Some(value);
                    episode_span = Some((m.start(), m.end()));
                }
            }

    // Episode title sits between the episode marker and the first tech tag.
    if series {
        info.episode_title = episode_span
            .and_then(|(_, end)| stem.get(end..))
            .and_then(clean_episode_title);
        // Multi-episode packs: "Parasite Dolls - Eps. 01–03".
        if info.episode.is_none()
            && let Some(caps) = re_eps_range().captures(stem) {
                info.episode = caps.get(1).and_then(|m| m.as_str().parse().ok());
                info.episode_end = caps.get(2).and_then(|m| m.as_str().parse().ok());
            }
    }

    if info.dual_audio && !info.languages.is_empty() && info.languages.len() > 2 {
        info.multi_audio = true;
    }
    info
}

fn extract_year(lower: &str, tokens: &[&str]) -> Option<u16> {
    if let Some(caps) = re_year_paren().captures(lower)
        && let Some(year) = caps.get(1).and_then(|m| m.as_str().parse::<u16>().ok()) {
            return Some(year);
        }
    for token in tokens.iter().rev() {
        if token.len() == 4
            && let Ok(year) = token.parse::<u16>()
                && (1900..=2035).contains(&year) {
                    return Some(year);
                }
    }
    None
}

/// Cleans a folder name: `Show Name (TV Series 2018–2020) 720p [Dual Audio]`
/// becomes `Show Name`, plus its year range and aggregate tags.
#[must_use]
pub fn parse_folder(name: &str) -> FolderMeta {
    let raw = name.trim().trim_end_matches('/');
    let lower = raw.to_lowercase();
    let toks = tokens(&lower);
    let info = FileInfo {
        quality: detect_quality(&lower),
        source: detect_source(&lower, &toks),
        video: detect_video(&lower, &toks),
        audio: detect_audio(&lower, &toks),
        channels: detect_channels(&lower, &toks),
        bit_depth: detect_bit_depth(&lower, &toks),
        languages: detect_languages(&lower),
        dual_audio: lower.contains("dual audio") || toks.contains(&"dual"),
        multi_audio: lower.contains("multi audio") || toks.contains(&"multi"),
        subbed: toks.iter().any(|t| matches!(*t, "esub" | "esubs" | "msub" | "msubs" | "subs")),
        hdr: toks.iter().any(|t| matches!(*t, "hdr" | "hdr10" | "dovi")),
        three_d: toks.contains(&"3d"),
        ..FileInfo::default()
    };

    let mut title = raw.to_owned();
    let mut year = None;
    let mut end_year = None;

    // Drop bracketed release tags before inspecting the title.
    title = re_brackets().replace_all(&title, " ").into_owned();

    if let Some(caps) = re_year_paren().captures(&title) {
        year = caps.get(1).and_then(|m| m.as_str().parse::<u16>().ok());
        end_year = caps.get(2).and_then(|m| m.as_str().parse::<u16>().ok());
        if let Some(m) = caps.get(0) {
            let start = m.start();
            let end = m.end();
            title.replace_range(start..end, " ");
        }
    }

    // Cut at the first stand-alone technical token. Folder names often use
    // dots or underscores instead of spaces (`Some.Movie.2024.1080p...`).
    let mut cut_at = None;
    let mut segment_start = 0_usize;
    for (idx, ch) in title.char_indices() {
        if ch.is_whitespace() || ch == '.' || ch == '_' {
            // A leading token stays part of the title: "3D Kanojo-Real Girl ...".
            if segment_start > 0 && idx > segment_start && is_tech_segment(&title[segment_start..idx]) {
                cut_at = Some(segment_start);
                break;
            }
            segment_start = idx + ch.len_utf8();
        }
    }
    if cut_at.is_none() && segment_start > 0 && segment_start < title.len() && is_tech_segment(&title[segment_start..]) {
        cut_at = Some(segment_start);
    }
    if let Some(pos) = cut_at {
        title.truncate(pos);
    }

    // Leading index numbers from chart folders: "001. The Shawshank Redemption".
    if let Some(m) = re_leading_index().find(&title) {
        title.replace_range(m.start()..m.end(), "");
    }

    // Dots and underscores between words become spaces in the display name.
    title = title.replace(['.', '_'], " ");

    // Remove a plain trailing release year when no parenthesised year existed.
    if year.is_none() {
        let trimmed = title.trim();
        if let Some((head, tail)) = trimmed.rsplit_once(' ')
            && tail.len() == 4 && tail.chars().all(|c| c.is_ascii_digit())
                && let Ok(value) = tail.parse::<u16>()
                    && (1900..=2035).contains(&value) && !head.trim().is_empty() {
                        year = Some(value);
                        title = head.to_owned();
                    }
    }

    let mut cleaned = title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    cleaned = cleaned.trim_matches(|c: char| matches!(c, '-' | '–' | '—' | ',' | ';' | '.' | ':' | '(' | ')')).to_owned();
    // A dangling empty pair from a stripped parenthetical.
    while cleaned.contains("()") {
        cleaned = cleaned.replace("()", "");
    }
    cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");

    if cleaned.is_empty() {
        cleaned = raw.to_owned();
    }
    if year.is_none() {
        year = extract_year(&lower, &toks);
    }
    let mut info = info;
    info.year = year;
    FolderMeta { title: cleaned, year, end_year, info }
}

/// Parses `Season 2 - Railgun S` style folder names.
#[must_use]
pub fn parse_season_folder(name: &str) -> Option<(u16, String)> {
    let lower = name.to_ascii_lowercase();
    for re in season_folder_res() {
        if let Some(caps) = re.captures(name)
            && let Some(number) = caps.get(1).and_then(|m| m.as_str().parse::<u16>().ok()) {
                let label = name.trim().to_owned();
                return Some((number, label));
            }
    }
    if lower.starts_with("complete") || lower.starts_with("specials") {
        let number = if lower.starts_with("specials") { 0 } else { 1 };
        return Some((number, name.trim().to_owned()));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_episode_release() {
        let info = parse_file(
            "365 Repeat the Year S01E01  720p AMZN WEBRip x265 HEVC ESub [Dual Audio][Hindi 2.0+Korean 2.0] -MsMod.mkv",
            None,
            true,
        );
        assert_eq!(info.season, Some(1));
        assert_eq!(info.episode, Some(1));
        assert_eq!(info.quality, Quality::P720);
        assert_eq!(info.video, VideoCodec::Hevc);
        assert_eq!(info.source, Source::WebRip);
        // No audio codec is named in this release, only channel layouts.
        assert_eq!(info.audio, AudioCodec::Unknown);
        assert_eq!(info.channels.as_deref(), Some("2.0"));
        assert!(info.dual_audio);
        assert!(info.subbed);
        assert_eq!(info.languages, vec!["English", "Hindi", "Korean"]);
        assert_eq!(info.group.as_deref(), Some("MsMod"));
        assert!(info.episode_title.is_none());
    }

    #[test]
    fn parses_episode_titles_and_multi_episode() {
        let info = parse_file("12.Monkeys.S01E02.The.Kill.Floor.1080p.BluRay.x265.HEVC.6CH-MRN.mkv", None, true);
        assert_eq!(info.season, Some(1));
        assert_eq!(info.episode, Some(2));
        assert_eq!(info.episode_title.as_deref(), Some("The Kill Floor"));
        assert_eq!(info.quality, Quality::P1080);
        assert_eq!(info.channels.as_deref(), Some("5.1"));
        assert_eq!(info.source, Source::BluRay);

        let multi = parse_file("Some.Show.S02E03E04.720p.WEB-DL.mkv", None, true);
        assert_eq!(multi.season, Some(2));
        assert_eq!(multi.episode, Some(3));
        assert_eq!(multi.episode_end, Some(4));

        let range = parse_file("Parasite Dolls - Eps. 01–03 (480p - DUAL Audio).mkv", None, true);
        assert_eq!(range.episode, Some(1));
        assert_eq!(range.episode_end, Some(3));

        // A quality tag right after the episode marker is not an episode title.
        let tagged = parse_file("A Certain Scientific Railgun - S00E02 [576p][.mkv", None, true);
        assert_eq!(tagged.episode_title, None);
    }

    #[test]
    fn parses_unseen_episode_patterns() {
        let alt = parse_file("Ai Tenchi Muyo! - 1x01 - Tenchi's Arrival.mkv", None, true);
        assert_eq!((alt.season, alt.episode), (Some(1), Some(1)));
        assert_eq!(alt.episode_title.as_deref(), Some("Tenchi's Arrival"));

        let words = parse_file("Ling Yu - Spirit Realm - Season 1 - Episode 04 Eng Sub.mkv", None, true);
        assert_eq!((words.season, words.episode), (Some(1), Some(4)));

        let anime = parse_file("[AnimeKayo] 3D Kanojo Real Girl E07 720p BD Dual Audio HEVC [Marshall].mkv", Some(1), true);
        assert_eq!(anime.episode, Some(7));
        assert_eq!(anime.season, Some(1));
        assert_eq!(anime.video, VideoCodec::Hevc);
        assert!(anime.dual_audio);

        let dash = parse_file("[SubsPlease] Frieren - 12v2 (1080p) [A1B2C3D4].mkv", Some(1), true);
        assert_eq!(dash.episode, Some(12));
        assert_eq!(dash.quality, Quality::P1080);
    }

    #[test]
    fn movie_numbers_are_not_episodes() {
        let info = parse_file("10x10.2018.720p.BluRay.x264.ESub.[Dual Audio].mkv", None, false);
        assert_eq!(info.episode, None);
        assert_eq!(info.year, Some(2018));
        assert_eq!(info.video, VideoCodec::H264);
        assert_eq!(info.quality, Quality::P720);
    }

    #[test]
    fn parses_tricky_folder_names() {
        // A bracketed title keeps its raw folder name rather than losing "[Rec]".
        let rec = parse_folder("[Rec] (2007) 1080p (Spain)");
        assert!(rec.title.contains("[Rec]"));
        assert_eq!(rec.year, Some(2007));

        let reborn = parse_folder("Katei Kyoshi Hitman Reborn! (TV Cartoon 2006– ) 480p+720p");
        assert_eq!(reborn.title, "Katei Kyoshi Hitman Reborn!");
        assert_eq!(reborn.year, Some(2006));

        let whip = parse_folder("Whip It (2009) 1080pp");
        assert_eq!(whip.title, "Whip It 1080pp");
        assert_eq!(whip.year, Some(2009));

        // Language aliases and hyphenated titles must not trigger tag cutting.
        let ben_hur = parse_folder("187. Ben-Hur (1959) 1080p [Dual Audio]");
        assert_eq!(ben_hur.title, "Ben-Hur");
        assert_eq!(ben_hur.year, Some(1959));
        assert!(ben_hur.info.dual_audio);
    }

    #[test]
    fn parses_folder_names() {
        let series = parse_folder("365-Repeat the Year (TV Series 2020) 720p [Dual Audio]");
        assert_eq!(series.title, "365-Repeat the Year");
        assert_eq!(series.year, Some(2020));
        assert!(series.info.dual_audio);
        assert_eq!(series.info.quality, Quality::P720);

        let cartoon = parse_folder("009-1 (TV Cartoon 2006–2007) 480p [Dual Audio]");
        assert_eq!(cartoon.title, "009-1");
        assert_eq!(cartoon.year, Some(2006));
        assert_eq!(cartoon.end_year, Some(2007));

        let starts_with_tech = parse_folder("3D Kanojo-Real Girl (TV Cartoon 2018– ) 720p [Dual Audio]");
        assert_eq!(starts_with_tech.title, "3D Kanojo-Real Girl");
        assert_eq!(starts_with_tech.year, Some(2018));

        let movie = parse_folder("300-Rise of an Empire (2014) 1080p [3D]");
        assert_eq!(movie.title, "300-Rise of an Empire");
        assert_eq!(movie.year, Some(2014));
        assert!(movie.info.three_d);
        assert_eq!(movie.info.quality, Quality::P1080);

        let ranked = parse_folder("001. The Shawshank Redemption (1994) 1080p [Dual Audio]");
        assert_eq!(ranked.title, "The Shawshank Redemption");
        assert_eq!(ranked.year, Some(1994));

        let loose = parse_folder("Some.Movie.2024.1080p.WEB-DL.x265");
        assert_eq!(loose.title, "Some Movie");
        assert_eq!(loose.year, Some(2024));
        assert_eq!(loose.info.video, VideoCodec::Hevc);
    }

    #[test]
    fn parses_season_folders() {
        assert_eq!(parse_season_folder("Season 2 - Railgun S").map(|v| v.0), Some(2));
        assert_eq!(parse_season_folder("Season 1 (Part-2)").map(|v| v.0), Some(1));
        assert_eq!(parse_season_folder("S03").map(|v| v.0), Some(3));
        assert_eq!(parse_season_folder("Complete Series").map(|v| v.0), Some(1));
        assert_eq!(parse_season_folder("Behind the Scenes"), None);
    }

    #[test]
    fn audio_and_legacy_tags() {
        let info = parse_file("Ready.Player.One.2018.1080p.3D.10bit.BluRay.H-SBS.6CH.x265.HEVC-PSA.mkv", None, false);
        assert_eq!(info.quality, Quality::P1080);
        assert_eq!(info.bit_depth, Some(10));
        // `6CH` describes the channel layout; no audio codec tag is present.
        assert_eq!(info.audio, AudioCodec::Unknown);
        assert_eq!(info.channels.as_deref(), Some("5.1"));
        assert!(info.three_d);
        assert!(!info.hdr);

        let dts = parse_file("Coco 2017 1080p 3D BluRay Half-SBS x264 DTS 5.1 - Hon3y.mkv", None, false);
        assert_eq!(dts.audio, AudioCodec::Dts);
        assert_eq!(dts.channels.as_deref(), Some("5.1"));
        assert_eq!(dts.video, VideoCodec::H264);

        let eac3 = parse_file("Film.2024.2160p.NF.WEB-DL.DDP5.1.Atmos.HDR10.HEVC.mkv", None, false);
        assert_eq!(eac3.audio, AudioCodec::TrueHd);
        assert!(eac3.hdr);
        assert_eq!(eac3.source, Source::WebDl);
    }
}
