//! Track model, subtitle styling and LibVLC option mapping.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackKind {
    Video,
    Audio,
    Sub,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    pub id: i64,
    pub kind: TrackKind,
    pub title: Option<String>,
    pub lang: Option<String>,
    pub codec: Option<String>,
    pub channels: Option<String>,
    pub selected: bool,
    pub external: bool,
    pub forced: bool,
    pub default: bool,
    pub image: bool,
}

/// One audio output device reported by VLC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioDevice {
    /// Device identifier passed to VLC's audio output device call.
    pub name: String,
    /// Human-readable description shown in the picker.
    pub description: String,
}

impl Track {
    /// Friendly language name for common ISO codes, or the raw tag otherwise.
    #[must_use]
    pub fn language_name(&self) -> Option<String> {
        let code = self.lang.as_deref()?;
        let lower = code.to_ascii_lowercase();
        let full = match lower.as_str() {
            "eng" | "en" | "english" => "English",
            "hin" | "hi" | "hindi" => "Hindi",
            "ben" | "bn" | "bengali" => "Bengali",
            "tam" | "ta" | "tamil" => "Tamil",
            "tel" | "te" | "telugu" => "Telugu",
            "mal" | "ml" | "malayalam" => "Malayalam",
            "kan" | "kn" | "kannada" => "Kannada",
            "kor" | "ko" | "korean" => "Korean",
            "jpn" | "ja" | "japanese" => "Japanese",
            "chi" | "zho" | "zh" | "chinese" => "Chinese",
            "fre" | "fra" | "fr" | "french" => "French",
            "spa" | "es" | "spanish" => "Spanish",
            "ger" | "deu" | "de" | "german" => "German",
            "ara" | "ar" | "arabic" => "Arabic",
            "urd" | "ur" | "urdu" => "Urdu",
            "tur" | "tr" | "turkish" => "Turkish",
            "rus" | "ru" | "russian" => "Russian",
            "por" | "pt" | "portuguese" => "Portuguese",
            "ita" | "it" | "italian" => "Italian",
            "tha" | "th" | "thai" => "Thai",
            "ind" | "id" | "indonesian" => "Indonesian",
            "vie" | "vi" | "vietnamese" => "Vietnamese",
            "swe" | "sv" | "swedish" => "Swedish",
            "dan" | "da" | "danish" => "Danish",
            "dut" | "nld" | "nl" | "dutch" => "Dutch",
            "pol" | "pl" | "polish" => "Polish",
            "nor" | "no" | "norwegian" => "Norwegian",
            "pan" | "pa" | "punjabi" => "Punjabi",
            "mar" | "mr" | "marathi" => "Marathi",
            "guj" | "gu" | "gujarati" => "Gujarati",
            "sin" | "si" | "sinhala" => "Sinhala",
            "nep" | "ne" | "nepali" => "Nepali",
            "may" | "msa" | "ms" | "malay" => "Malay",
            "und" | "unknown" => return None,
            _ => return Some(code.to_ascii_uppercase()),
        };
        Some(full.to_owned())
    }

    /// Primary label for a menu row.
    #[must_use]
    pub fn display_name(&self) -> String {
        let base = self
            .title
            .clone()
            .filter(|title| !title.trim().is_empty())
            .or_else(|| self.language_name())
            .unwrap_or_else(|| match self.kind {
                TrackKind::Audio => format!("Audio track {}", self.id),
                TrackKind::Sub => format!("Subtitle track {}", self.id),
                TrackKind::Video => format!("Video track {}", self.id),
                TrackKind::Other => format!("Track {}", self.id),
            });
        let mut parts = vec![base];
        if let Some(codec) = &self.codec {
            parts.push(codec.clone());
        }
        if let Some(channels) = &self.channels {
            parts.push(channels.clone());
        }
        if let Some(language) = self.language_name()
            && self.title.is_some() && !parts.iter().any(|part| part == &language) {
                parts.insert(1, language);
            }
        let mut line = parts.join("  ·  ");
        if self.forced {
            line.push_str("  ·  Forced");
        }
        line
    }

    /// Short second line shown next to a track row.
    #[must_use]
    pub fn secondary(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.external {
            parts.push("External file".to_owned());
        }
        if self.default {
            parts.push("Default".to_owned());
        }
        if self.forced {
            parts.push("Forced".to_owned());
        }
        parts.join("  ·  ")
    }

    /// Video tracks and album art are not offered in the audio menu.
    #[must_use]
    pub fn is_audio_choice(&self) -> bool {
        self.kind == TrackKind::Audio && !self.image
    }

    #[must_use]
    pub fn is_subtitle_choice(&self) -> bool {
        self.kind == TrackKind::Sub && !self.image
    }
}

/// Splits a VLC track name such as `Track 1 - [English]` into a title and a
/// language tag. Names without brackets become the title alone.
#[must_use]
pub fn split_track_name(name: &str) -> (Option<String>, Option<String>) {
    let name = name.trim();
    if name.is_empty() {
        return (None, None);
    }
    if let Some(open) = name.rfind('[')
        && let Some(close) = name[open..].find(']') {
            let lang = name[open + 1..open + close].trim();
            let title = name[..open].trim().trim_end_matches('-').trim();
            return (
                (!title.is_empty()).then(|| title.to_owned()),
                (!lang.is_empty()).then(|| lang.to_owned()),
            );
        }
    (Some(name.to_owned()), None)
}

/// Shortens a VLC codec description to a menu-friendly label.
#[must_use]
pub fn shorten_codec(description: &str) -> String {
    let text = description.trim();
    if text.is_empty() {
        return String::new();
    }
    let lower = text.to_ascii_lowercase();
    for (needle, label) in [
        ("hevc", "HEVC"),
        ("h265", "HEVC"),
        ("h.265", "HEVC"),
        ("avc", "H.264"),
        ("h264", "H.264"),
        ("h.264", "H.264"),
        ("mpeg-4", "MPEG-4"),
        ("mpeg-2", "MPEG-2"),
        ("av1", "AV1"),
        ("vp9", "VP9"),
        ("vp8", "VP8"),
        ("aac", "AAC"),
        ("ac-3", "AC-3"),
        ("e-ac-3", "E-AC-3"),
        ("eac3", "E-AC-3"),
        ("dts", "DTS"),
        ("truehd", "TrueHD"),
        ("flac", "FLAC"),
        ("opus", "Opus"),
        ("mp3", "MP3"),
        ("subrip", "SubRip"),
        ("ssa", "ASS"),
        ("ass", "ASS"),
        ("pgs", "PGS"),
        ("vobsub", "VobSub"),
        ("webvtt", "WebVTT"),
    ] {
        if lower.contains(needle) {
            return label.to_owned();
        }
    }
    text.to_owned()
}

#[must_use]
pub fn channels_display(count: Option<i64>, fallback: Option<String>) -> Option<String> {
    if let Some(count) = count {
        return Some(match count {
            1 => "Mono".to_owned(),
            2 => "2.0".to_owned(),
            6 => "5.1".to_owned(),
            8 => "7.1".to_owned(),
            other if other > 2 => format!("{other} channels"),
            _ => return fallback,
        });
    }
    fallback.map(|text| {
        let lower = text.to_ascii_lowercase();
        match lower.as_str() {
            "mono" => "Mono".to_owned(),
            "stereo" | "2.0" => "2.0".to_owned(),
            "5.1" | "5.1(side)" => "5.1".to_owned(),
            "7.1" => "7.1".to_owned(),
            _ => text,
        }
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubtitleFont {
    Manrope,
    Sans,
    Serif,
    Monospace,
}

impl SubtitleFont {
    pub const ALL: [Self; 4] = [Self::Manrope, Self::Sans, Self::Serif, Self::Monospace];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Manrope => "Manrope",
            Self::Sans => "Sans serif",
            Self::Serif => "Serif",
            Self::Monospace => "Monospace",
        }
    }

    /// Font family name understood by VLC's text renderer.
    #[must_use]
    pub const fn vlc_font(self) -> &'static str {
        match self {
            Self::Manrope => "Manrope",
            Self::Sans => "Sans Serif",
            Self::Serif => "Serif",
            Self::Monospace => "Monospace",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubtitleColor {
    White,
    Warm,
    Yellow,
    Cyan,
    Green,
}

impl SubtitleColor {
    pub const ALL: [Self; 5] = [Self::White, Self::Warm, Self::Yellow, Self::Cyan, Self::Green];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::White => "White",
            Self::Warm => "Warm",
            Self::Yellow => "Yellow",
            Self::Cyan => "Cyan",
            Self::Green => "Green",
        }
    }

    #[must_use]
    pub const fn rgb(self) -> [u8; 3] {
        match self {
            Self::White => [255, 255, 255],
            Self::Warm => [246, 231, 200],
            Self::Yellow => [255, 224, 102],
            Self::Cyan => [165, 243, 252],
            Self::Green => [185, 246, 202],
        }
    }
}

/// Subtitle look and timing. Every value maps directly to a VLC option.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleStyle {
    pub font: SubtitleFont,
    /// Font size in scaled pixels. Range 24..=84.
    pub size: u32,
    pub color: SubtitleColor,
    /// Outline width, 0.0..=6.0.
    pub outline: f32,
    /// Shadow size, 0.0..=6.0.
    pub shadow: f32,
    /// Vertical position, 5..=95 percent from the top.
    pub position: u32,
    /// Positive values show subtitles later, in milliseconds.
    pub delay_ms: i32,
    /// Opaque box behind each line instead of an outline.
    pub boxed: bool,
    /// Kept for saved settings from older builds; VLC always uses its own layout.
    pub override_ass: bool,
}

impl Default for SubtitleStyle {
    fn default() -> Self {
        Self {
            font: SubtitleFont::Manrope,
            size: 46,
            color: SubtitleColor::White,
            outline: 2.5,
            shadow: 1.0,
            position: 90,
            delay_ms: 0,
            boxed: false,
            override_ass: true,
        }
    }
}

impl SubtitleStyle {
    /// Clamps every field to the range the sliders share.
    pub fn clamp(&mut self) {
        self.size = self.size.clamp(24, 84);
        self.outline = self.outline.clamp(0.0, 6.0);
        self.shadow = self.shadow.clamp(0.0, 6.0);
        self.position = self.position.clamp(5, 95);
        self.delay_ms = self.delay_ms.clamp(-30_000, 30_000);
    }

    /// VLC text renderer options for this look. Names and values go to a
    /// media option (`:name=value`) when a file opens. The delay is applied
    /// live through the subtitle delay call, and the vertical position is not
    /// supported by VLC's text renderer.
    #[must_use]
    pub fn vlc_options(&self) -> Vec<(&'static str, String)> {
        let mut style = self.clone();
        style.clamp();
        let [r, g, b] = style.color.rgb();
        let color = u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b);
        let rel_fontsize = ((f32::from(u16::try_from(style.size).unwrap_or(46)) * 12.0 / 46.0).round() as u32).clamp(4, 40);
        let outline_opacity = if style.outline > 0.05 { 255 } else { 0 };
        let outline_thickness = (style.outline * 4.0).round().clamp(0.0, 50.0) as u32;
        let shadow_opacity = if style.shadow > 0.05 { (style.shadow / 6.0 * 255.0).round().clamp(16.0, 255.0) as u32 } else { 0 };
        let shadow_distance = (style.shadow * 0.05).clamp(0.0, 0.30);
        let background_opacity = if style.boxed { 255 } else { 0 };
        vec![
            ("freetype-font", style.font.vlc_font().to_owned()),
            ("freetype-rel-fontsize", rel_fontsize.to_string()),
            ("freetype-color", color.to_string()),
            ("freetype-opacity", "255".to_owned()),
            ("freetype-background-color", "0x0B0F0D".to_owned()),
            ("freetype-background-opacity", background_opacity.to_string()),
            ("freetype-outline-color", "0x0B0F0D".to_owned()),
            ("freetype-outline-opacity", outline_opacity.to_string()),
            ("freetype-outline-thickness", outline_thickness.to_string()),
            ("freetype-shadow-color", "0x000000".to_owned()),
            ("freetype-shadow-opacity", shadow_opacity.to_string()),
            ("freetype-shadow-distance", format!("{shadow_distance:.2}")),
        ]
    }

    /// Subtitle delay in microseconds, as VLC expects it.
    #[must_use]
    pub fn delay_micros(&self) -> i64 {
        i64::from(self.delay_ms) * 1000
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_display_names_without_duplicate_language() {
        let track = Track {
            id: 2,
            kind: TrackKind::Audio,
            title: Some("Hindi 5.1".to_owned()),
            lang: Some("hin".to_owned()),
            codec: Some("E-AC-3".to_owned()),
            channels: Some("5.1".to_owned()),
            selected: true,
            external: false,
            forced: false,
            default: false,
            image: false,
        };
        assert_eq!(track.display_name(), "Hindi 5.1  ·  Hindi  ·  E-AC-3  ·  5.1");
        assert_eq!(track.language_name().as_deref(), Some("Hindi"));

        let plain = Track { title: None, codec: Some("AAC".to_owned()), channels: Some("2.0".to_owned()), ..track };
        assert_eq!(plain.display_name(), "Hindi  ·  AAC  ·  2.0");
    }

    #[test]
    fn splits_vlc_track_names() {
        assert_eq!(split_track_name("Track 1 - [English]"), (Some("Track 1".to_owned()), Some("English".to_owned())));
        assert_eq!(split_track_name("Bengali subtitles"), (Some("Bengali subtitles".to_owned()), None));
        assert_eq!(split_track_name("  "), (None, None));
    }

    #[test]
    fn style_options_are_clamped() {
        let mut style = SubtitleStyle { size: 500, outline: -3.0, position: 200, delay_ms: 99_999, ..SubtitleStyle::default() };
        style.clamp();
        assert_eq!(style.delay_micros(), 30_000_000);
        let options = style.vlc_options();
        let get = |name: &str| options.iter().find(|(key, _)| *key == name).map(|(_, value)| value.as_str());
        assert_eq!(get("freetype-rel-fontsize"), Some("22"));
        assert_eq!(get("freetype-outline-thickness"), Some("0"));
        assert_eq!(get("freetype-outline-opacity"), Some("0"));
        assert_eq!(get("freetype-font"), Some("Manrope"));
        assert_eq!(get("freetype-color"), Some("16777215"));
        assert_eq!(get("freetype-background-opacity"), Some("0"));
    }

    #[test]
    fn boxed_style_uses_opaque_box() {
        let style = SubtitleStyle { boxed: true, override_ass: false, ..SubtitleStyle::default() };
        let options = style.vlc_options();
        assert!(options.iter().any(|(key, value)| *key == "freetype-background-opacity" && value == "255"));
        let default_rel = SubtitleStyle::default().vlc_options();
        assert!(default_rel.iter().any(|(key, value)| *key == "freetype-rel-fontsize" && value == "12"));
    }

    #[test]
    fn shortens_codec_descriptions() {
        assert_eq!(shorten_codec("MPEG-H Part2/HEVC (H.265)"), "HEVC");
        assert_eq!(shorten_codec("MPEG AAC Audio"), "AAC");
        assert_eq!(shorten_codec(""), "");
    }
}
