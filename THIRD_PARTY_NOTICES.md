# Third-Party Notices

DhakaFlix is free software under the GNU General Public License, version 3
or later. See `LICENSE` for the full licence of DhakaFlix itself.

DhakaFlix uses the third-party components listed below. Each component stays
under its own licence. These notices are provided for attribution and licence
information.

## Playback engine: VLC / LibVLC

- Component: VLC media player runtime: `libvlc.dll`, `libvlccore.dll` and the
  plugins folder (`plugins\`) in the Windows build.
- Copyright: VideoLAN and the VLC authors and contributors.
- Licence: GPL-2.0-or-later (LibVLC core) and LGPL-2.1-or-later for parts of the
  runtime. The full licence text of the bundled package is installed as
  `VLC-COPYING.txt`.
- Bundled Windows build: VLC 3.0.24 win64 package
  `vlc-3.0.24-win64.zip` from https://get.videolan.org/vlc/.
- Source: https://github.com/videolan/vlc (tag 3.0.24).

DhakaFlix loads LibVLC at runtime through its C API and drives the VLC engine
with the DhakaFlix controls. No VLC source code is compiled into
`dhakaflix.exe`. The installer copies the VLC runtime and only the plugin
groups the player uses.

## Libraries included inside the VLC runtime

The distributed VLC runtime includes other libraries, including:

- **FFmpeg** (libavcodec, libavformat, libavutil, libswscale, libswresample,
  libavfilter) - copyright the FFmpeg developers. Licence: LGPL-2.1-or-later
  or GPL-2.0-or-later, depending on build configuration. Source:
  https://ffmpeg.org and https://github.com/FFmpeg/FFmpeg
- **freetype** (subtitle text rendering) - copyright the FreeType Project.
  Licence: FreeType License (FTL) or GPL-2.0. Source: https://freetype.org
- **libaom**, **dav1d**, **x265** and other codec libraries shipped as VLC
  plugins - each under its own licence. See the VLC package `COPYING.txt`,
  `AUTHORS.txt` and the VLC source tree for details.

The full source for GPL/LGPL components is available from the upstream
projects above and from their source archives for the version in that build.

## Rust user-interface crates

DhakaFlix uses egui, eframe, epaint, egui_glow and glow for its native window
and drawing layer. Copyright: Emil Ernerfeldt and contributors.
Licence: MIT OR Apache-2.0. Sources: https://github.com/emilk/egui and
https://github.com/grovesNL/glow.

The egui family is listed again in the dependency table below.

## Fonts

- **Manrope** - copyright 2018 The Manrope Project Authors
  (https://github.com/googlefonts/manrope).
  Licence: SIL Open Font License 1.1. The licence text is installed as
  `licenses/OFL-Manrope.txt`.
- **Bricolage Grotesque** - copyright 2022 The Bricolage Grotesque Project Authors
  (https://github.com/ateliertriay/bricolage).
  Licence: SIL Open Font License 1.1. The licence text is installed as
  `licenses/OFL-BricolageGrotesque.txt`.

The fonts are embedded in `dhakaflix.exe` and are not sold separately.

## Rust dependencies

The table lists Rust crates from `Cargo.lock` for the Windows build. Each
crate keeps its own copyright and licence. Common terms are MIT, Apache-2.0,
BSD, ISC, MPL-2.0, Zlib and Unicode-3.0. Full licence texts and copyright
notices are in each crate's package on crates.io
(https://crates.io/crates/<name>) and in its source distribution.

| Crate | Version | Licence |
| --- | --- | --- |
| accesskit | 0.25.2 | MIT OR Apache-2.0 |
| accesskit_consumer | 0.39.3 | MIT OR Apache-2.0 |
| accesskit_windows | 0.35.3 | MIT OR Apache-2.0 |
| accesskit_winit | 0.34.3 | Apache-2.0 |
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| ahash | 0.8.17 | MIT OR Apache-2.0 |
| aho-corasick | 1.1.5 | Unlicense OR MIT |
| arboard | 3.7.0 | MIT OR Apache-2.0 |
| arrayvec | 0.7.9 | MIT OR Apache-2.0 |
| autocfg | 1.5.2 | Apache-2.0 OR MIT |
| base64 | 0.23.1 | MIT OR Apache-2.0 |
| bit-set | 0.10.0 | Apache-2.0 OR MIT |
| bit-vec | 0.9.1 | Apache-2.0 OR MIT |
| bitflags | 2.13.2 | MIT OR Apache-2.0 |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT |
| bytemuck_derive | 1.12.1 | Zlib OR Apache-2.0 OR MIT |
| byteorder-lite | 0.1.0 | Unlicense OR MIT |
| bytes | 1.12.2 | MIT |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 |
| cfg_aliases | 0.2.2 | MIT |
| clipboard-win | 5.5.0 | BSL-1.0 |
| codespan-reporting | 0.13.1 | Apache-2.0 |
| color | 0.3.3 | Apache-2.0 OR MIT |
| color_quant | 1.1.0 | MIT |
| crc32fast | 1.5.6 | MIT OR Apache-2.0 |
| cursor-icon | 1.2.0 | MIT OR Apache-2.0 OR Zlib |
| displaydoc | 0.2.7 | MIT OR Apache-2.0 |
| document-features | 0.2.12 | MIT OR Apache-2.0 |
| dpi | 0.1.2 | Apache-2.0 AND MIT |
| ecolor | 0.38.1 | MIT OR Apache-2.0 |
| eframe | 0.38.1 | MIT OR Apache-2.0 |
| egui | 0.38.1 | MIT OR Apache-2.0 |
| egui-wgpu | 0.38.1 | MIT OR Apache-2.0 |
| egui-winit | 0.38.1 | MIT OR Apache-2.0 |
| egui_glow | 0.38.1 | MIT OR Apache-2.0 |
| either | 1.19.0 | MIT OR Apache-2.0 |
| emath | 0.38.1 | MIT OR Apache-2.0 |
| enumn | 0.1.14 | MIT OR Apache-2.0 |
| epaint | 0.38.1 | MIT OR Apache-2.0 |
| epaint_default_fonts | 0.38.1 | (MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0 |
| equivalent | 1.0.3 | Apache-2.0 OR MIT |
| error-code | 3.4.0 | BSL-1.0 |
| euclid | 0.22.14 | MIT OR Apache-2.0 |
| fax | 0.2.7 | MIT |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 |
| fearless_simd | 1.4.0 | Apache-2.0 OR MIT |
| fearless_simd_macros | 0.1.0 | Apache-2.0 OR MIT |
| flate2 | 1.1.11 | MIT OR Apache-2.0 |
| foldhash | 0.2.0 | Zlib |
| font-types | 0.12.7 | MIT OR Apache-2.0 |
| form_urlencoded | 1.2.3 | MIT OR Apache-2.0 |
| getrandom | 0.4.4 | MIT OR Apache-2.0 |
| gif | 0.14.2 | MIT OR Apache-2.0 |
| gl_generator | 0.14.0 | Apache-2.0 |
| glifo | 0.5.0 | Apache-2.0 OR MIT |
| glow | 0.17.0 | MIT OR Apache-2.0 OR Zlib |
| glutin | 0.32.3 | Apache-2.0 |
| glutin-winit | 0.5.0 | MIT |
| glutin_egl_sys | 0.7.1 | Apache-2.0 |
| glutin_wgl_sys | 0.6.1 | Apache-2.0 |
| guillotiere | 0.7.0 | MIT/Apache-2.0 |
| half | 2.7.1 | MIT OR Apache-2.0 |
| harfrust | 0.15.0 | MIT |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 |
| http | 1.6.0 | MIT OR Apache-2.0 |
| httparse | 1.10.1 | MIT OR Apache-2.0 |
| icu_collections | 2.4.0 | Unicode-3.0 |
| icu_locale_core | 2.4.0 | Unicode-3.0 |
| icu_normalizer | 2.4.0 | Unicode-3.0 |
| icu_normalizer_data | 2.4.0 | Unicode-3.0 |
| icu_properties | 2.4.0 | Unicode-3.0 |
| icu_properties_data | 2.4.0 | Unicode-3.0 |
| icu_provider | 2.4.0 | Unicode-3.0 |
| idna | 1.1.0 | MIT OR Apache-2.0 |
| idna_adapter | 1.2.2 | Apache-2.0 OR MIT |
| image | 0.25.10 | MIT OR Apache-2.0 |
| image-webp | 0.2.5 | MIT OR Apache-2.0 |
| indexmap | 2.15.0 | Apache-2.0 OR MIT |
| itertools | 0.15.0 | MIT OR Apache-2.0 |
| itoa | 1.0.19 | MIT OR Apache-2.0 |
| khronos_api | 3.1.0 | Apache-2.0 |
| kurbo | 0.13.2 | Apache-2.0 OR MIT |
| libloading | 0.8.9 | ISC |
| libm | 0.2.16 | MIT |
| linebender_resource_handle | 0.1.1 | Apache-2.0 OR MIT |
| litemap | 0.8.3 | Unicode-3.0 |
| litrs | 1.1.0 | MIT OR Apache-2.0 |
| lock_api | 0.4.14 | MIT OR Apache-2.0 |
| log | 0.4.35 | MIT OR Apache-2.0 |
| memchr | 2.8.4 | Unlicense OR MIT |
| miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| moxcms | 0.8.2 | BSD-3-Clause OR Apache-2.0 |
| naga | 30.0.2 | MIT OR Apache-2.0 |
| naga-types | 30.0.2 | MIT OR Apache-2.0 |
| nohash-hasher | 0.2.0 | Apache-2.0 OR MIT |
| num-traits | 0.2.19 | MIT OR Apache-2.0 |
| once_cell | 1.21.4 | MIT OR Apache-2.0 |
| parking_lot | 0.12.5 | MIT OR Apache-2.0 |
| parking_lot_core | 0.9.12 | MIT OR Apache-2.0 |
| peniko | 0.6.1 | Apache-2.0 OR MIT |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 |
| pin-project-lite | 0.2.19 | Apache-2.0 OR MIT |
| png | 0.18.1 | MIT OR Apache-2.0 |
| polycool | 0.4.0 | MIT OR Apache-2.0 |
| potential_utf | 0.1.6 | Unicode-3.0 |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 |
| profiling | 1.0.18 | MIT OR Apache-2.0 |
| pxfm | 0.2.2 | BSD-3-Clause OR Apache-2.0 |
| quick-error | 2.0.1 | MIT/Apache-2.0 |
| quote | 1.0.47 | MIT OR Apache-2.0 |
| raw-window-handle | 0.6.2 | MIT OR Apache-2.0 OR Zlib |
| read-fonts | 0.46.0 | MIT OR Apache-2.0 |
| regex | 1.13.2 | MIT OR Apache-2.0 |
| regex-automata | 0.4.19 | MIT OR Apache-2.0 |
| regex-syntax | 0.8.12 | MIT OR Apache-2.0 |
| renderdoc-sys | 1.1.0 | MIT OR Apache-2.0 |
| ron | 0.12.3 | MIT OR Apache-2.0 |
| rustc-hash | 1.1.0 | Apache-2.0/MIT |
| rustc-hash | 2.1.5 | Apache-2.0 OR MIT |
| scopeguard | 1.2.0 | MIT OR Apache-2.0 |
| self_cell | 1.3.0 | Apache-2.0 OR GPL-2.0-only |
| serde | 1.0.230 | MIT OR Apache-2.0 |
| serde_core | 1.0.230 | MIT OR Apache-2.0 |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 |
| serde_json | 1.0.157 | MIT OR Apache-2.0 |
| simd-adler32 | 0.3.10 | MIT |
| skrifa | 0.49.0 | MIT OR Apache-2.0 |
| smallvec | 1.16.7 | MIT OR Apache-2.0 |
| smol_str | 0.2.2 | MIT OR Apache-2.0 |
| stable_deref_trait | 1.2.1 | MIT OR Apache-2.0 |
| static_assertions | 1.1.0 | MIT OR Apache-2.0 |
| syn | 2.0.119 | MIT OR Apache-2.0 |
| syn | 3.0.10 | MIT OR Apache-2.0 |
| synstructure | 0.14.0 | MIT |
| thiserror | 2.0.21 | MIT OR Apache-2.0 |
| thiserror-impl | 2.0.21 | MIT OR Apache-2.0 |
| tiff | 0.11.3 | MIT |
| tinystr | 0.8.5 | Unicode-3.0 |
| tracing | 0.1.45 | MIT |
| tracing-attributes | 0.1.32 | MIT |
| tracing-core | 0.1.37 | MIT |
| type-map | 0.5.1 | MIT/Apache-2.0 |
| typeid | 1.0.3 | MIT OR Apache-2.0 |
| unicode-general-category | 1.1.0 | Apache-2.0 |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| unicode-properties | 0.1.5 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| unicode-segmentation | 1.14.0 | MIT OR Apache-2.0 |
| unicode-width | 0.2.3 | MIT OR Apache-2.0 |
| ureq | 3.6.0 | MIT OR Apache-2.0 |
| ureq-proto | 0.7.2 | MIT OR Apache-2.0 |
| url | 2.5.9 | MIT OR Apache-2.0 |
| utf8-zero | 0.8.1 | MIT OR Apache-2.0 |
| utf8_iter | 1.1.0 | Apache-2.0 OR MIT |
| utf_types | 1.0.0 | Apache-2.0 OR MIT |
| uuid | 1.29.3 | Apache-2.0 OR MIT |
| vello_common | 0.4.0 | Apache-2.0 OR MIT |
| vello_cpu | 0.4.0 | Apache-2.0 OR MIT |
| version_check | 0.9.5 | MIT/Apache-2.0 |
| web-time | 1.1.0 | MIT OR Apache-2.0 |
| webbrowser | 1.2.8 | MIT OR Apache-2.0 |
| weezl | 0.1.12 | MIT OR Apache-2.0 |
| wgpu | 30.0.2 | MIT OR Apache-2.0 |
| wgpu-core | 30.0.2 | MIT OR Apache-2.0 |
| wgpu-core-deps-windows-linux-android | 30.0.2 | MIT OR Apache-2.0 |
| wgpu-hal | 30.0.2 | MIT OR Apache-2.0 |
| wgpu-naga-bridge | 30.0.2 | MIT OR Apache-2.0 |
| wgpu-types | 30.0.2 | MIT OR Apache-2.0 |
| windows | 0.62.2 | MIT OR Apache-2.0 |
| windows-collections | 0.3.2 | MIT OR Apache-2.0 |
| windows-core | 0.62.2 | MIT OR Apache-2.0 |
| windows-future | 0.3.2 | MIT OR Apache-2.0 |
| windows-implement | 0.60.2 | MIT OR Apache-2.0 |
| windows-interface | 0.59.3 | MIT OR Apache-2.0 |
| windows-link | 0.2.1 | MIT OR Apache-2.0 |
| windows-numerics | 0.3.1 | MIT OR Apache-2.0 |
| windows-result | 0.4.1 | MIT OR Apache-2.0 |
| windows-strings | 0.5.1 | MIT OR Apache-2.0 |
| windows-sys | 0.52.0 | MIT OR Apache-2.0 |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 |
| windows-targets | 0.52.6 | MIT OR Apache-2.0 |
| windows-threading | 0.2.1 | MIT OR Apache-2.0 |
| windows_x86_64_gnu | 0.52.6 | MIT OR Apache-2.0 |
| winit | 0.30.13 | Apache-2.0 |
| writeable | 0.6.4 | Unicode-3.0 |
| xml-rs | 0.8.29 | MIT |
| yoke | 0.8.4 | Unicode-3.0 |
| yoke-derive | 0.8.4 | Unicode-3.0 |
| zerocopy | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT |
| zerocopy-derive | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT |
| zerofrom | 0.1.8 | Unicode-3.0 |
| zerofrom-derive | 0.1.8 | Unicode-3.0 |
| zerotrie | 0.2.5 | Unicode-3.0 |
| zerovec | 0.11.9 | Unicode-3.0 |
| zerovec-derive | 0.11.7 | Unicode-3.0 |
| zlib-rs | 0.6.10 | Zlib |
| zmij | 1.0.23 | MIT |
| zune-core | 0.5.5 | MIT OR Apache-2.0 OR Zlib |
| zune-jpeg | 0.5.17 | MIT OR Apache-2.0 OR Zlib |

## Source code

DhakaFlix is GPL-3.0-or-later. Its source code is the repository that
produced this build. Third-party GPL/LGPL components are available from the
upstream projects listed above. If you received a binary without the
corresponding source, ask the distributor for the source or obtain it from
the project's public repository.
