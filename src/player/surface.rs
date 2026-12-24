//! Video presentation for libvlc through its memory (vmem) callbacks, with
//! colour conversion on the GPU.
//!
//! VLC decodes frames in its own threads and copies them as planar I420
//! (one Y, one U and one V plane) into the buffers below. The interface
//! uploads the three planes to three single-channel OpenGL textures and draws
//! them with a small shader that converts YUV to RGB on the GPU. The CPU
//! never converts a frame to RGB and never copies it into an interface image.
//!
//! Two buffers per plane are enough: VLC writes only into `back`, the
//! interface reads only `front`, and `video_display` swaps them after VLC
//! finished the picture.

use std::ffi::{c_char, c_uint, c_void};
use std::sync::{Arc, Mutex, MutexGuard};

use eframe::egui::{self, PaintCallbackInfo};
use eframe::egui_glow::{CallbackFn, Painter, ShaderVersion};
use eframe::glow::{self, HasContext};

const PLANES: usize = 3;

#[derive(Clone, Copy, Default)]
struct PlaneSize {
    width: u32,
    height: u32,
}

struct Buffers {
    width: u32,
    height: u32,
    sizes: [PlaneSize; PLANES],
    front: [Vec<u8>; PLANES],
    back: [Vec<u8>; PLANES],
    /// Incremented for every displayed frame and for every clear.
    generation: u64,
}

impl Buffers {
    fn new() -> Self {
        Self {
            width: 0,
            height: 0,
            sizes: [PlaneSize::default(); PLANES],
            front: std::array::from_fn(|_| Vec::new()),
            back: std::array::from_fn(|_| Vec::new()),
            generation: 0,
        }
    }
}

/// OpenGL objects that draw the video. Created on the render thread on first use.
struct GlVideo {
    program: glow::Program,
    vao: glow::VertexArray,
    textures: [glow::Texture; PLANES],
    sizes: [PlaneSize; PLANES],
    uploaded: u64,
    u_y: Option<glow::UniformLocation>,
    u_u: Option<glow::UniformLocation>,
    u_v: Option<glow::UniformLocation>,
    u_bt709: Option<glow::UniformLocation>,
}

impl GlVideo {
    fn new(gl: &glow::Context) -> Result<Self, String> {
        let version = ShaderVersion::get(gl);
        let prelude = format!(
            "{}\n#define NEW_SHADER_INTERFACE {}\n",
            version.version_declaration(),
            i32::from(version.is_new_shader_interface()),
        );
        let program = build_program(gl, &format!("{prelude}{VERTEX_SHADER}"), &format!("{prelude}{FRAGMENT_SHADER}"))?;

        let vao = unsafe { gl.create_vertex_array() }.map_err(|error| format!("create vertex array: {error}"))?;
        let vbo = unsafe { gl.create_buffer() }.map_err(|error| format!("create vertex buffer: {error}"))?;
        let position = unsafe { gl.get_attrib_location(program, "a_pos") };
        let Some(position) = position else {
            return Err("the video shader has no a_pos attribute".to_owned());
        };
        // One quad in normalized device coordinates: (x, y) pairs from -1 to 1.
        let vertices: [f32; 8] = [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0];
        // SAFETY: the byte view covers exactly the eight f32 values above.
        let bytes = unsafe { std::slice::from_raw_parts(vertices.as_ptr().cast::<u8>(), std::mem::size_of_val(&vertices)) };
        unsafe {
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
            gl.enable_vertex_attrib_array(position);
            gl.vertex_attrib_pointer_f32(position, 2, glow::FLOAT, false, 8, 0);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
        }

        let textures = [
            create_video_texture(gl)?,
            create_video_texture(gl)?,
            create_video_texture(gl)?,
        ];

        Ok(Self {
            program,
            vao,
            textures,
            sizes: [PlaneSize::default(); PLANES],
            uploaded: 0,
            u_y: unsafe { gl.get_uniform_location(program, "u_tex_y") },
            u_u: unsafe { gl.get_uniform_location(program, "u_tex_u") },
            u_v: unsafe { gl.get_uniform_location(program, "u_tex_v") },
            u_bt709: unsafe { gl.get_uniform_location(program, "u_bt709") },
        })
    }

    /// Uploads changed planes and draws the picture into the current viewport.
    fn draw(&mut self, gl: &glow::Context, buffers: &Buffers) {
        let ready = (0..PLANES).all(|index| {
            let needed = buffers.sizes[index].width as usize * buffers.sizes[index].height as usize;
            needed > 0 && buffers.front[index].len() >= needed
        });
        if !ready {
            return;
        }
        if self.uploaded != buffers.generation {
            unsafe {
                // Plane rows are packed with no padding, so byte alignment 1 is safe.
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                let Self { textures, sizes, .. } = self;
                for (index, texture) in textures.iter().enumerate() {
                    let size = buffers.sizes[index];
                    let needed = size.width as usize * size.height as usize;
                    gl.active_texture(glow::TEXTURE0 + index as u32);
                    gl.bind_texture(glow::TEXTURE_2D, Some(*texture));
                    let data = glow::PixelUnpackData::Slice(Some(&buffers.front[index][..needed]));
                    if sizes[index].width != size.width || sizes[index].height != size.height {
                        gl.tex_image_2d(
                            glow::TEXTURE_2D,
                            0,
                            glow::R8 as i32,
                            size.width as i32,
                            size.height as i32,
                            0,
                            glow::RED,
                            glow::UNSIGNED_BYTE,
                            data,
                        );
                        sizes[index] = size;
                    } else {
                        gl.tex_sub_image_2d(
                            glow::TEXTURE_2D,
                            0,
                            0,
                            0,
                            size.width as i32,
                            size.height as i32,
                            glow::RED,
                            glow::UNSIGNED_BYTE,
                            data,
                        );
                    }
                }
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            }
            self.uploaded = buffers.generation;
        }
        unsafe {
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            for (index, texture) in self.textures.iter().enumerate() {
                gl.active_texture(glow::TEXTURE0 + index as u32);
                gl.bind_texture(glow::TEXTURE_2D, Some(*texture));
            }
            gl.uniform_1_i32(self.u_y.as_ref(), 0);
            gl.uniform_1_i32(self.u_u.as_ref(), 1);
            gl.uniform_1_i32(self.u_v.as_ref(), 2);
            gl.uniform_1_i32(self.u_bt709.as_ref(), i32::from(buffers.height > 576));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        }
    }
}

pub struct VideoSink {
    buffers: Mutex<Buffers>,
    gl_state: Mutex<Option<GlVideo>>,
    ctx: egui::Context,
}

impl VideoSink {
    pub fn new(ctx: &egui::Context) -> Arc<Self> {
        Arc::new(Self {
            buffers: Mutex::new(Buffers::new()),
            gl_state: Mutex::new(None),
            ctx: ctx.clone(),
        })
    }

    /// Size of the current video frames, when a video was decoded.
    pub fn size(&self) -> Option<[u32; 2]> {
        let buffers = lock(&self.buffers);
        (buffers.width > 0 && buffers.height > 0).then_some([buffers.width, buffers.height])
    }

    /// Drops the current picture, for example when a new file starts.
    pub fn clear(&self) {
        let mut buffers = lock(&self.buffers);
        buffers.width = 0;
        buffers.height = 0;
        buffers.generation = buffers.generation.wrapping_add(1);
    }

    /// Adds the paint callback that draws the newest frame inside `rect`.
    /// Call once per interface frame.
    pub fn paint(self: &Arc<Self>, ui: &egui::Ui, rect: egui::Rect) {
        let sink = Arc::clone(self);
        let callback = CallbackFn::new(move |info, painter| sink.paint_gl(info, painter));
        ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(callback) });
    }

    fn paint_gl(&self, _info: PaintCallbackInfo, painter: &Painter) {
        let gl = painter.gl();
        // The lock is held during the texture upload. VLC waits on this lock
        // for a few milliseconds when it publishes the next frame.
        let buffers = lock(&self.buffers);
        if buffers.width < 2 || buffers.height < 2 || buffers.generation == 0 {
            return;
        }
        let mut state = lock(&self.gl_state);
        if state.is_none() {
            match GlVideo::new(gl) {
                Ok(video) => *state = Some(video),
                Err(error) => {
                    crate::logging::error(format!("video paint setup failed: {error}"));
                    return;
                }
            }
        }
        let Some(video) = state.as_mut() else { return };
        video.draw(gl, &buffers);
    }

    /// Drops the current picture. OpenGL objects are released when the window
    /// closes, so nothing is deleted here.
    pub fn shutdown(&self) {
        self.clear();
    }
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn create_video_texture(gl: &glow::Context) -> Result<glow::Texture, String> {
    let texture = unsafe { gl.create_texture() }.map_err(|error| format!("create video texture: {error}"))?;
    unsafe {
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
    }
    Ok(texture)
}

fn compile_shader(gl: &glow::Context, kind: u32, source: &str) -> Result<glow::Shader, String> {
    unsafe {
        let shader = gl.create_shader(kind).map_err(|error| format!("create shader: {error}"))?;
        gl.shader_source(shader, source);
        gl.compile_shader(shader);
        if gl.get_shader_compile_status(shader) {
            return Ok(shader);
        }
        let log = gl.get_shader_info_log(shader);
        gl.delete_shader(shader);
        Err(format!("compile video shader: {log}"))
    }
}

fn build_program(gl: &glow::Context, vertex_source: &str, fragment_source: &str) -> Result<glow::Program, String> {
    let vertex = compile_shader(gl, glow::VERTEX_SHADER, vertex_source)?;
    let fragment = match compile_shader(gl, glow::FRAGMENT_SHADER, fragment_source) {
        Ok(shader) => shader,
        Err(error) => {
            unsafe { gl.delete_shader(vertex) };
            return Err(error);
        }
    };
    unsafe {
        let program = match gl.create_program() {
            Ok(program) => program,
            Err(error) => {
                gl.delete_shader(vertex);
                gl.delete_shader(fragment);
                return Err(format!("create video program: {error}"));
            }
        };
        gl.attach_shader(program, vertex);
        gl.attach_shader(program, fragment);
        gl.link_program(program);
        let linked = gl.get_program_link_status(program);
        gl.detach_shader(program, vertex);
        gl.detach_shader(program, fragment);
        gl.delete_shader(vertex);
        gl.delete_shader(fragment);
        if linked {
            return Ok(program);
        }
        let log = gl.get_program_info_log(program);
        gl.delete_program(program);
        Err(format!("link video program: {log}"))
    }
}

const VERTEX_SHADER: &str = r#"
#if NEW_SHADER_INTERFACE
    #define I in
    #define O out
#else
    #define I attribute
    #define O varying
#endif

I vec2 a_pos;
O vec2 v_tc;

void main() {
    gl_Position = vec4(a_pos, 0.0, 1.0);
    // Vertex (0,0) of a texture is its top-left picture row.
    v_tc = vec2((a_pos.x + 1.0) * 0.5, 1.0 - (a_pos.y + 1.0) * 0.5);
}
"#;

const FRAGMENT_SHADER: &str = r#"
#ifdef GL_ES
    #if defined(GL_FRAGMENT_PRECISION_HIGH) && GL_FRAGMENT_PRECISION_HIGH == 1
        precision highp float;
    #else
        precision mediump float;
    #endif
#endif

uniform sampler2D u_tex_y;
uniform sampler2D u_tex_u;
uniform sampler2D u_tex_v;
uniform int u_bt709;

#if NEW_SHADER_INTERFACE
    in vec2 v_tc;
    out vec4 f_color;
    #define gl_FragColor f_color
    #define texture2D texture
#else
    varying vec2 v_tc;
#endif

void main() {
    float y = texture2D(u_tex_y, v_tc).r;
    vec2 uv = vec2(texture2D(u_tex_u, v_tc).r, texture2D(u_tex_v, v_tc).r) - vec2(0.5);
    // Video uses limited range: Y in 16..235 and chroma in 16..240.
    y = (y - 16.0 / 255.0) * (255.0 / 219.0);
    uv *= 255.0 / 224.0;
    vec3 rgb;
    if (u_bt709 == 1) {
        // BT.709: HD video (more than 576 lines).
        rgb = vec3(
            y + 1.5748 * uv.y,
            y - 0.1873 * uv.x - 0.4681 * uv.y,
            y + 1.8556 * uv.x
        );
    } else {
        // BT.601: SD video.
        rgb = vec3(
            y + 1.402 * uv.y,
            y - 0.344136 * uv.x - 0.714136 * uv.y,
            y + 1.772 * uv.x
        );
    }
    gl_FragColor = vec4(clamp(rgb, 0.0, 1.0), 1.0);
}
"#;

// The callbacks use the `Arc<VideoSink>` pointer as their opaque value. The
// Player keeps that Arc alive for at least as long as the media player.

/// `libvlc_video_format_cb`: called before the first frame and on size changes.
/// It asks VLC for planar I420, the native decoder output for 8-bit 4:2:0
/// video, so VLC does not convert the colour of the picture.
pub unsafe extern "C" fn video_format(
    opaque: *mut *mut c_void,
    chroma: *mut c_char,
    width: *mut c_uint,
    height: *mut c_uint,
    pitches: *mut c_uint,
    lines: *mut c_uint,
) -> c_uint {
    if opaque.is_null() {
        return 0;
    }
    // SAFETY: `opaque` points to the sink pointer given to the callbacks.
    let sink_ptr = unsafe { *opaque };
    if sink_ptr.is_null() || chroma.is_null() || width.is_null() || height.is_null() || pitches.is_null() || lines.is_null() {
        return 0;
    }
    // SAFETY: the sink outlives the media player.
    let sink = unsafe { &*sink_ptr.cast::<VideoSink>() };
    // SAFETY: all pointers are non-null and owned by libvlc for this call.
    let (w, h) = unsafe {
        // I420 needs even sizes. Coded video frames already have even sizes.
        let w = ((*width).max(2) + 1) & !1;
        let h = ((*height).max(2) + 1) & !1;
        (w, h)
    };
    if w > 8192 || h > 8192 {
        return 0;
    }
    let (cw, ch) = (w / 2, h / 2);
    // SAFETY: `chroma` has room for four bytes as documented by libvlc, and the
    // pitch and line arrays have room for all planes.
    unsafe {
        std::ptr::copy_nonoverlapping(b"I420".as_ptr(), chroma.cast::<u8>(), 4);
        *pitches.add(0) = w;
        *pitches.add(1) = cw;
        *pitches.add(2) = cw;
        *lines.add(0) = h;
        *lines.add(1) = ch;
        *lines.add(2) = ch;
        *width = w;
        *height = h;
    }
    let mut buffers = lock(&sink.buffers);
    buffers.width = w;
    buffers.height = h;
    buffers.sizes = [
        PlaneSize { width: w, height: h },
        PlaneSize { width: cw, height: ch },
        PlaneSize { width: cw, height: ch },
    ];
    let y_bytes = w as usize * h as usize;
    let c_bytes = cw as usize * ch as usize;
    buffers.front = [vec![0_u8; y_bytes], vec![0_u8; c_bytes], vec![0_u8; c_bytes]];
    buffers.back = [vec![0_u8; y_bytes], vec![0_u8; c_bytes], vec![0_u8; c_bytes]];
    1
}

/// `libvlc_video_cleanup_cb`: nothing to free; the buffers live in the sink.
pub unsafe extern "C" fn video_cleanup(_opaque: *mut c_void) {}

/// `libvlc_video_lock_cb`: hands VLC the write buffers of the current picture.
pub unsafe extern "C" fn video_lock(opaque: *mut c_void, planes: *mut *mut c_void) -> *mut c_void {
    if opaque.is_null() || planes.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: the sink outlives the media player.
    let sink = unsafe { &*opaque.cast::<VideoSink>() };
    let mut buffers = lock(&sink.buffers);
    if buffers.width == 0 || buffers.height == 0 {
        return std::ptr::null_mut();
    }
    // SAFETY: `planes` has room for all planes of the packed I420 picture.
    unsafe {
        for (index, plane) in buffers.back.iter_mut().enumerate() {
            *planes.add(index) = plane.as_mut_ptr().cast::<c_void>();
        }
        *planes.add(PLANES) = std::ptr::null_mut();
    }
    buffers.back[0].as_mut_ptr().cast::<c_void>()
}

/// `libvlc_video_unlock_cb`: the decoder finished writing the picture.
pub unsafe extern "C" fn video_unlock(_opaque: *mut c_void, _picture: *mut c_void, _planes: *mut *const c_void) {}

/// `libvlc_video_display_cb`: publishes the finished picture to the interface.
pub unsafe extern "C" fn video_display(opaque: *mut c_void, _picture: *mut c_void) {
    if opaque.is_null() {
        return;
    }
    // SAFETY: the sink outlives the media player.
    let sink = unsafe { &*opaque.cast::<VideoSink>() };
    {
        let mut buffers = lock(&sink.buffers);
        if buffers.width == 0 || buffers.height == 0 {
            return;
        }
        for index in 0..PLANES {
            if buffers.front[index].len() != buffers.back[index].len() {
                return;
            }
        }
        let Buffers { front, back, .. } = &mut *buffers;
        std::mem::swap(front, back);
        buffers.generation = buffers.generation.wrapping_add(1);
    }
    sink.ctx.request_repaint();
}

/// Raw pointer for the libvlc callbacks. Keep the `Arc` alive while VLC uses it.
pub fn opaque_pointer(sink: &Arc<VideoSink>) -> *mut c_void {
    Arc::as_ptr(sink).cast_mut().cast::<c_void>()
}
