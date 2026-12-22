//! Draws Tvio frames with OpenGL ES 2.0.
//!
//! There is deliberately one path for every device. ES 2.0 is what the oldest supported
//! boxes offer, and since each pixel needs a single texture fetch, newer features would
//! not make it faster: they would only add a second path to test.

#[cfg(target_os = "android")]
pub mod egl;
mod gl;

pub use gl::Gl;

use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::mem::{offset_of, size_of, size_of_val};
use tvio_core::frame::{
    ATLAS, ATLAS_SIZE, Backdrop, Frame, MESH_COLS, MESH_POINTS, MESH_ROWS, Quad, TexId, Upload, Uv,
};
use tvio_core::geom::Rect;

/// Every shader uses the same three vertex slots.
const SLOTS: [&CStr; 3] = [c"a_pos", c"a_uv", c"a_color"];

/// `a_pos.z` is how far away a corner is. Handing it to the GPU as `w` makes it draw the
/// picture between corners in perspective; for everything flat it is 1.
const SPRITE_VS: &str = "
attribute vec3 a_pos;
attribute vec2 a_uv;
attribute vec4 a_color;
uniform vec4 u_view;
varying vec2 v_uv;
varying vec4 v_color;
void main() {
    v_uv = a_uv;
    v_color = a_color;
    gl_Position = vec4((a_pos.xy * u_view.xy + u_view.zw) * a_pos.z, 0.0, a_pos.z);
}";

const SPRITE_FS: &str = "
varying UV vec2 v_uv;
varying vec4 v_color;
uniform sampler2D u_tex;
void main() {
    gl_FragColor = texture2D(u_tex, v_uv) * v_color;
}";

/// The same with some of the colour taken out. A shader of its own, so that everything else
/// does not pay for it.
const TONED_FS: &str = "
varying UV vec2 v_uv;
varying vec4 v_color;
uniform sampler2D u_tex;
uniform float u_gray;
void main() {
    vec4 c = texture2D(u_tex, v_uv);
    float luma = dot(c.rgb, vec3(0.213, 0.715, 0.072));
    gl_FragColor = vec4(mix(c.rgb, vec3(luma), u_gray), c.a) * v_color;
}";

/// The lit wall. A dark gradient has too few 8-bit steps to look smooth, so each pixel is
/// nudged by less than one step to hide the contours. `a_uv` repeats the noise tile.
const WALL_VS: &str = "
attribute vec2 a_pos;
attribute vec2 a_uv;
attribute vec4 a_color;
uniform vec4 u_view;
varying vec2 v_uv;
varying vec4 v_color;
void main() {
    v_uv = a_uv * u_view.xy;
    v_color = a_color;
    gl_Position = vec4(a_pos.x * 2.0 - 1.0, 1.0 - a_pos.y * 2.0, 0.0, 1.0);
}";

const WALL_FS: &str = "
varying UV vec2 v_uv;
varying vec4 v_color;
uniform sampler2D u_tex;
void main() {
    float n = (texture2D(u_tex, v_uv).r - 0.5) / 255.0;
    gl_FragColor = vec4(v_color.rgb + n, 1.0);
}";

/// ES needs to be told how precise fragment maths should be; desktop OpenGL does not.
/// Medium is plenty for colours but can miss texels in a 1024-wide atlas, so coordinates ask
/// for high. The oldest chips have no high, but give untouched coordinates extra bits anyway.
const PRECISION: &str = "
#ifdef GL_ES
precision mediump float;
#ifdef GL_FRAGMENT_PRECISION_HIGH
#define UV highp
#else
#define UV mediump
#endif
#else
#define UV
#endif
";

#[repr(C)]
#[derive(Clone, Copy)]
struct Vertex {
    x: f32,
    y: f32,
    away: f32,
    u: u16,
    v: u16,
    color: [u8; 4],
}

const NOISE: u32 = 64;
/// Quads per draw call, bounded by 16-bit indices.
const MAX_QUADS: usize = 8192;
/// Vertex buffers in rotation, so the one being filled is never one the GPU is reading.
const BUFFERS: usize = 3;

struct Program {
    id: c_uint,
    view: c_int,
}

pub struct Renderer {
    gl: Gl,
    sprite: Program,
    toned: Program,
    gray: c_int,
    wall: Program,
    atlas: c_uint,
    noise: c_uint,
    textures: HashMap<TexId, c_uint>,
    quads: [c_uint; BUFFERS],
    quad_index: c_uint,
    mesh_pos: c_uint,
    mesh_index: c_uint,
    mesh_color: [c_uint; BUFFERS],
    turn: usize,
    vertices: Vec<Vertex>,
    colors: Vec<[u16; 4]>,
    scratch: Vec<u8>,
}

impl Renderer {
    /// # Safety
    /// The context `gl` was loaded from must be current now and whenever the renderer is
    /// used or dropped.
    pub unsafe fn new(gl: Gl) -> Result<Self, String> {
        unsafe {
            // Leftover errors from the host's own setup are not ours to report.
            for _ in 0..16 {
                if (gl.get_error)() == 0 {
                    break;
                }
            }
            let sprite = program(&gl, SPRITE_VS, SPRITE_FS)?;
            let toned = program(&gl, SPRITE_VS, TONED_FS)?;
            let gray = (gl.get_uniform_location)(toned.id, c"u_gray".as_ptr());
            let wall = program(&gl, WALL_VS, WALL_FS)?;
            (gl.pixel_storei)(gl::UNPACK_ALIGNMENT, 1);
            (gl.disable)(gl::DITHER);
            (gl.blend_func)(gl::ONE, gl::ONE_MINUS_SRC_ALPHA);
            (gl.active_texture)(gl::TEXTURE0);

            // Luminance-alpha gives (c, c, c, c) from two bytes per texel: premultiplied
            // white at coverage c, exactly what the sprite shader expects from any texture.
            let atlas = texture(&gl, gl::LINEAR, gl::CLAMP_TO_EDGE);
            let n = ATLAS_SIZE;
            image(&gl, gl::LUMINANCE_ALPHA, n, n, &vec![0; (n * n * 2) as usize]);

            // An R2 low-discrepancy pattern: spread evenly, with no visible texture.
            let pattern: Vec<u8> = (0..NOISE * NOISE)
                .map(|i| {
                    let (x, y) = ((i % NOISE) as f64, (i / NOISE) as f64);
                    ((x * 0.754_877_666_2 + y * 0.569_840_291_0).fract() * 256.0) as u8
                })
                .collect();
            let noise = texture(&gl, gl::NEAREST, gl::REPEAT);
            image(&gl, gl::LUMINANCE, NOISE, NOISE, &pattern);

            let mut b = [0; 2 * BUFFERS + 3];
            (gl.gen_buffers)(b.len() as c_int, b.as_mut_ptr());
            let index: Vec<u16> =
                (0..MAX_QUADS as u16).flat_map(|q| [0, 1, 2, 2, 1, 3].map(|i| q * 4 + i)).collect();
            let points: Vec<[f32; 2]> = (0..=MESH_ROWS)
                .flat_map(|j| (0..=MESH_COLS).map(move |i| (i, j)))
                .map(|(i, j)| [i as f32 / MESH_COLS as f32, j as f32 / MESH_ROWS as f32])
                .collect();
            let stride = (MESH_COLS + 1) as u16;
            let cells: Vec<u16> = (0..MESH_ROWS as u16)
                .flat_map(|j| (0..MESH_COLS as u16).map(move |i| j * stride + i))
                .flat_map(|a| [a, a + 1, a + stride, a + stride, a + 1, a + stride + 1])
                .collect();
            let r = Self {
                sprite,
                toned,
                gray,
                wall,
                atlas,
                noise,
                textures: HashMap::new(),
                quads: [b[0], b[1], b[2]],
                mesh_color: [b[3], b[4], b[5]],
                quad_index: b[6],
                mesh_pos: b[7],
                mesh_index: b[8],
                turn: 0,
                vertices: Vec::with_capacity(4 * 1024),
                colors: Vec::with_capacity(MESH_POINTS),
                scratch: Vec::new(),
                gl,
            };
            r.fill(gl::ELEMENT_ARRAY_BUFFER, r.quad_index, &index, gl::STATIC_DRAW);
            r.fill(gl::ELEMENT_ARRAY_BUFFER, r.mesh_index, &cells, gl::STATIC_DRAW);
            r.fill(gl::ARRAY_BUFFER, r.mesh_pos, &points, gl::STATIC_DRAW);
            for i in 0..SLOTS.len() {
                (r.gl.enable_vertex_attrib_array)(i as c_uint);
            }
            match r.error() {
                None => Ok(r),
                Some(e) => Err(format!("OpenGL error {e:#x} during setup")),
            }
        }
    }

    /// The driver's name for the GPU and its OpenGL version.
    pub fn describe(&self) -> String {
        let get = |what| unsafe {
            let p = (self.gl.get_string)(what);
            if p.is_null() { "unknown".to_string() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
        };
        format!("{}, {}", get(gl::RENDERER), get(gl::VERSION))
    }

    pub fn max_texture_size(&self) -> u32 {
        let mut v = 0;
        unsafe { (self.gl.get_integerv)(gl::MAX_TEXTURE_SIZE, &mut v) };
        v.max(0) as u32
    }

    pub fn apply(&mut self, uploads: Vec<Upload>) {
        for u in uploads {
            unsafe {
                match u {
                    Upload::Atlas { x, y, w, h, coverage } => {
                        self.scratch.clear();
                        self.scratch.extend(coverage.iter().flat_map(|&c| [c, c]));
                        (self.gl.bind_texture)(gl::TEXTURE_2D, self.atlas);
                        (self.gl.tex_sub_image_2d)(
                            gl::TEXTURE_2D,
                            0,
                            x as c_int,
                            y as c_int,
                            w as c_int,
                            h as c_int,
                            gl::LUMINANCE_ALPHA,
                            gl::UNSIGNED_BYTE,
                            self.scratch.as_ptr().cast(),
                        );
                    }
                    Upload::Create { id, w, h, rgba } => {
                        let t = texture(&self.gl, gl::LINEAR, gl::CLAMP_TO_EDGE);
                        image(&self.gl, gl::RGBA, w, h, &rgba);
                        self.textures.insert(id, t);
                    }
                    Upload::Delete { id } => {
                        if let Some(t) = self.textures.remove(&id) {
                            (self.gl.delete_textures)(1, &t);
                        }
                    }
                }
            }
        }
    }

    /// Draws into whatever framebuffer is bound.
    pub fn draw(&mut self, frame: &Frame) {
        let (w, h) = (frame.width as f32, frame.height as f32);
        self.turn = (self.turn + 1) % BUFFERS;
        unsafe {
            (self.gl.viewport)(0, 0, frame.width as c_int, frame.height as c_int);
            let ground = match &frame.backdrop {
                Backdrop::Solid(c) => c.map(|v| v as f32 / 255.0),
                _ => [0.0; 3],
            };
            // Always clear, even when about to cover everything: it tells tile-based GPUs
            // that they need not load the previous contents back from memory.
            (self.gl.clear_color)(ground[0], ground[1], ground[2], 1.0);
            (self.gl.clear)(gl::COLOR_BUFFER_BIT);
            (self.gl.disable)(gl::BLEND);
            if let Backdrop::Light(mesh) = &frame.backdrop {
                self.draw_wall(mesh, w, h);
            }
            (self.gl.use_program)(self.sprite.id);
            (self.gl.uniform_4f)(self.sprite.view, 2.0 / w, -2.0 / h, -1.0, 1.0);
            self.vertices.clear();
            let picture = match frame.backdrop {
                Backdrop::Picture(tex) => {
                    let rect = Rect::new(0.0, 0.0, w, h);
                    self.vertices.extend(corners(&Quad {
                        rect,
                        uv: Uv::FULL,
                        color: [255; 4],
                        tex,
                        warp: None,
                        gray: 0,
                    }));
                    Some(tex)
                }
                _ => None,
            };
            for q in &frame.quads {
                self.vertices.extend(corners(q));
            }
            self.fill(gl::ARRAY_BUFFER, self.quads[self.turn], &self.vertices, gl::STREAM_DRAW);
            (self.gl.bind_buffer)(gl::ELEMENT_ARRAY_BUFFER, self.quad_index);
            if let Some(tex) = picture {
                self.run(tex, 0, 1);
            }
            (self.gl.enable)(gl::BLEND);
            let first = picture.is_some() as usize;
            let mut start = 0;
            while start < frame.quads.len() {
                let (tex, gray) = (frame.quads[start].tex, frame.quads[start].gray);
                let len = frame.quads[start..].iter().take_while(|q| (q.tex, q.gray) == (tex, gray)).count();
                if gray > 0 {
                    (self.gl.use_program)(self.toned.id);
                    (self.gl.uniform_4f)(self.toned.view, 2.0 / w, -2.0 / h, -1.0, 1.0);
                    (self.gl.uniform_1f)(self.gray, gray as f32 / 255.0);
                }
                self.run(tex, first + start, len);
                if gray > 0 {
                    (self.gl.use_program)(self.sprite.id);
                }
                start += len;
            }
        }
    }

    /// Draws `len` quads, starting at `first`, that all use one texture.
    unsafe fn run(&self, tex: TexId, mut first: usize, mut len: usize) {
        let name = if tex == ATLAS { Some(&self.atlas) } else { self.textures.get(&tex) };
        let Some(&name) = name else {
            debug_assert!(false, "quad uses unknown texture {tex}");
            return;
        };
        unsafe {
            (self.gl.bind_texture)(gl::TEXTURE_2D, name);
            while len > 0 {
                // Indices are 16-bit and ES 2.0 has no base vertex, so each run moves the
                // start of the vertex data along instead.
                let base = first * 4 * size_of::<Vertex>();
                let n = len.min(MAX_QUADS);
                let at = |field: usize| (base + field) as *const c_void;
                let size = size_of::<Vertex>() as c_int;
                let gl = &self.gl;
                (gl.vertex_attrib_pointer)(0, 3, gl::FLOAT, 0, size, at(offset_of!(Vertex, x)));
                (gl.vertex_attrib_pointer)(1, 2, gl::UNSIGNED_SHORT, 1, size, at(offset_of!(Vertex, u)));
                (gl.vertex_attrib_pointer)(2, 4, gl::UNSIGNED_BYTE, 1, size, at(offset_of!(Vertex, color)));
                (gl.draw_elements)(gl::TRIANGLES, n as c_int * 6, gl::UNSIGNED_SHORT, std::ptr::null());
                first += n;
                len -= n;
            }
        }
    }

    unsafe fn draw_wall(&mut self, mesh: &[[u16; 3]; MESH_POINTS], w: f32, h: f32) {
        // Four components keep each vertex on a 4-byte boundary, which some drivers need to
        // avoid a slow copy.
        self.colors.clear();
        self.colors.extend(mesh.iter().map(|c| [c[0], c[1], c[2], u16::MAX]));
        unsafe {
            let gl = &self.gl;
            (gl.use_program)(self.wall.id);
            (gl.uniform_4f)(self.wall.view, w / NOISE as f32, h / NOISE as f32, 0.0, 0.0);
            (gl.bind_texture)(gl::TEXTURE_2D, self.noise);
            (gl.bind_buffer)(gl::ARRAY_BUFFER, self.mesh_pos);
            (gl.vertex_attrib_pointer)(0, 2, gl::FLOAT, 0, 0, std::ptr::null());
            (gl.vertex_attrib_pointer)(1, 2, gl::FLOAT, 0, 0, std::ptr::null());
            self.fill(gl::ARRAY_BUFFER, self.mesh_color[self.turn], &self.colors, gl::STREAM_DRAW);
            (gl.vertex_attrib_pointer)(2, 4, gl::UNSIGNED_SHORT, 1, 0, std::ptr::null());
            (gl.bind_buffer)(gl::ELEMENT_ARRAY_BUFFER, self.mesh_index);
            let n = (MESH_COLS * MESH_ROWS * 6) as c_int;
            (gl.draw_elements)(gl::TRIANGLES, n, gl::UNSIGNED_SHORT, std::ptr::null());
        }
    }

    unsafe fn fill<T: Copy>(&self, target: c_uint, buffer: c_uint, data: &[T], usage: c_uint) {
        unsafe {
            (self.gl.bind_buffer)(target, buffer);
            (self.gl.buffer_data)(target, size_of_val(data) as isize, data.as_ptr().cast(), usage);
        }
    }

    /// Waits until the GPU has finished everything asked of it.
    pub fn finish(&self) {
        unsafe { (self.gl.finish)() };
    }

    /// Reads back the bound framebuffer, top row first.
    pub fn read(&self, w: u32, h: u32) -> Vec<u8> {
        let line = w as usize * 4;
        let mut px = vec![0u8; line * h as usize];
        unsafe {
            (self.gl.read_pixels)(
                0,
                0,
                w as c_int,
                h as c_int,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                px.as_mut_ptr().cast(),
            );
        }
        // OpenGL starts at the bottom.
        let (mut top, mut bottom) = (0, h as usize - 1);
        while top < bottom {
            let (a, b) = px.split_at_mut(bottom * line);
            a[top * line..(top + 1) * line].swap_with_slice(&mut b[..line]);
            top += 1;
            bottom -= 1;
        }
        px
    }

    /// First OpenGL error since the last check, if any.
    pub fn error(&self) -> Option<u32> {
        match unsafe { (self.gl.get_error)() } {
            0 => None,
            e => Some(e),
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            let mut t: Vec<c_uint> = self.textures.values().copied().collect();
            t.extend([self.atlas, self.noise]);
            (self.gl.delete_textures)(t.len() as c_int, t.as_ptr());
            let mut b = vec![self.quad_index, self.mesh_pos, self.mesh_index];
            b.extend(self.quads);
            b.extend(self.mesh_color);
            (self.gl.delete_buffers)(b.len() as c_int, b.as_ptr());
            (self.gl.delete_program)(self.sprite.id);
            (self.gl.delete_program)(self.toned.id);
            (self.gl.delete_program)(self.wall.id);
        }
    }
}

/// A framebuffer that is not a window, for screenshots and measurements.
pub struct Offscreen {
    fbo: c_uint,
    tex: c_uint,
}

impl Offscreen {
    pub fn new(r: &Renderer, w: u32, h: u32) -> Result<Self, String> {
        let gl = &r.gl;
        unsafe {
            let tex = texture(gl, gl::LINEAR, gl::CLAMP_TO_EDGE);
            image(gl, gl::RGBA, w, h, &vec![0; (w * h * 4) as usize]);
            let mut fbo = 0;
            (gl.gen_framebuffers)(1, &mut fbo);
            let o = Self { fbo, tex };
            o.bind(r);
            (gl.framebuffer_texture_2d)(gl::FRAMEBUFFER, gl::COLOR_ATTACHMENT0, gl::TEXTURE_2D, tex, 0);
            match (gl.check_framebuffer_status)(gl::FRAMEBUFFER) {
                gl::FRAMEBUFFER_COMPLETE => Ok(o),
                s => Err(format!("cannot draw offscreen: framebuffer status {s:#x}")),
            }
        }
    }

    pub fn bind(&self, r: &Renderer) {
        unsafe { (r.gl.bind_framebuffer)(gl::FRAMEBUFFER, self.fbo) };
    }

    /// Goes back to drawing in the window and frees the framebuffer.
    pub fn delete(self, r: &Renderer) {
        unsafe {
            (r.gl.bind_framebuffer)(gl::FRAMEBUFFER, 0);
            (r.gl.delete_framebuffers)(1, &self.fbo);
            (r.gl.delete_textures)(1, &self.tex);
        }
    }
}

fn corners(q: &Quad) -> [Vertex; 4] {
    if let Some(w) = &q.warp {
        return std::array::from_fn(|i| {
            let ([x, y, away], [u, v]) = (w.at[i], w.uv[i]);
            Vertex { x, y, away, u, v, color: q.color }
        });
    }
    let r = q.rect;
    let v = |x, y, u, v| Vertex { x, y, away: 1.0, u, v, color: q.color };
    [
        v(r.x, r.y, q.uv.u0, q.uv.v0),
        v(r.right(), r.y, q.uv.u1, q.uv.v0),
        v(r.x, r.bottom(), q.uv.u0, q.uv.v1),
        v(r.right(), r.bottom(), q.uv.u1, q.uv.v1),
    ]
}

/// Creates and binds an empty texture.
unsafe fn texture(gl: &Gl, filter: c_int, wrap: c_int) -> c_uint {
    let mut t = 0;
    unsafe {
        (gl.gen_textures)(1, &mut t);
        (gl.bind_texture)(gl::TEXTURE_2D, t);
        // No mipmaps: art is already the right size, and without these settings ES 2.0
        // treats a texture whose sides are not powers of two as black.
        (gl.tex_parameteri)(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, filter);
        (gl.tex_parameteri)(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, filter);
        (gl.tex_parameteri)(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, wrap);
        (gl.tex_parameteri)(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, wrap);
    }
    t
}

unsafe fn image(gl: &Gl, format: c_uint, w: u32, h: u32, data: &[u8]) {
    let bytes = match format {
        gl::RGBA => 4,
        gl::LUMINANCE_ALPHA => 2,
        _ => 1,
    };
    assert_eq!(data.len(), (w * h * bytes) as usize, "image data does not match its size");
    unsafe {
        (gl.tex_image_2d)(
            gl::TEXTURE_2D,
            0,
            format as c_int,
            w as c_int,
            h as c_int,
            0,
            format,
            gl::UNSIGNED_BYTE,
            data.as_ptr().cast(),
        );
    }
}

unsafe fn program(gl: &Gl, vs: &str, fs: &str) -> Result<Program, String> {
    let fs = format!("{PRECISION}{fs}");
    unsafe {
        let id = (gl.create_program)();
        for (kind, src) in [(gl::VERTEX_SHADER, vs), (gl::FRAGMENT_SHADER, fs.as_str())] {
            let s = (gl.create_shader)(kind);
            let (p, n) = (src.as_ptr().cast::<c_char>(), src.len() as c_int);
            (gl.shader_source)(s, 1, &p, &n);
            (gl.compile_shader)(s);
            let mut ok = 0;
            (gl.get_shaderiv)(s, gl::COMPILE_STATUS, &mut ok);
            if ok == 0 {
                let why = log(|n, len, p| (gl.get_shader_info_log)(s, n, len, p));
                return Err(format!("shader did not compile: {why}"));
            }
            (gl.attach_shader)(id, s);
            // Only flagged for now; freed together with the program.
            (gl.delete_shader)(s);
        }
        for (i, name) in SLOTS.into_iter().enumerate() {
            (gl.bind_attrib_location)(id, i as c_uint, name.as_ptr());
        }
        (gl.link_program)(id);
        let mut ok = 0;
        (gl.get_programiv)(id, gl::LINK_STATUS, &mut ok);
        if ok == 0 {
            let why = log(|n, len, p| (gl.get_program_info_log)(id, n, len, p));
            return Err(format!("shader did not link: {why}"));
        }
        (gl.use_program)(id);
        (gl.uniform_1i)((gl.get_uniform_location)(id, c"u_tex".as_ptr()), 0);
        Ok(Program { id, view: (gl.get_uniform_location)(id, c"u_view".as_ptr()) })
    }
}

fn log(get: impl Fn(c_int, *mut c_int, *mut c_char)) -> String {
    let mut buf = vec![0u8; 2048];
    let mut len = 0;
    get(buf.len() as c_int, &mut len, buf.as_mut_ptr().cast());
    String::from_utf8_lossy(&buf[..len.clamp(0, 2048) as usize]).into_owned()
}
