//! The few dozen OpenGL ES 2.0 functions Tvio uses, and nothing else. A general binding
//! would look up over a thousand entry points before the first frame.

use std::ffi::{c_char, c_int, c_uint, c_void};

pub const ARRAY_BUFFER: c_uint = 0x8892;
pub const BLEND: c_uint = 0x0BE2;
pub const CLAMP_TO_EDGE: c_int = 0x812F;
pub const COLOR_ATTACHMENT0: c_uint = 0x8CE0;
pub const COLOR_BUFFER_BIT: c_uint = 0x4000;
pub const COMPILE_STATUS: c_uint = 0x8B81;
pub const DITHER: c_uint = 0x0BD0;
pub const ELEMENT_ARRAY_BUFFER: c_uint = 0x8893;
pub const FLOAT: c_uint = 0x1406;
pub const FRAGMENT_SHADER: c_uint = 0x8B30;
pub const FRAMEBUFFER: c_uint = 0x8D40;
pub const FRAMEBUFFER_COMPLETE: c_uint = 0x8CD5;
pub const LINEAR: c_int = 0x2601;
pub const LINK_STATUS: c_uint = 0x8B82;
pub const LUMINANCE: c_uint = 0x1909;
pub const LUMINANCE_ALPHA: c_uint = 0x190A;
pub const MAX_TEXTURE_SIZE: c_uint = 0x0D33;
pub const NEAREST: c_int = 0x2600;
pub const ONE: c_uint = 1;
pub const ONE_MINUS_SRC_ALPHA: c_uint = 0x0303;
pub const RENDERER: c_uint = 0x1F01;
pub const REPEAT: c_int = 0x2901;
pub const RGBA: c_uint = 0x1908;
pub const STATIC_DRAW: c_uint = 0x88E4;
pub const STREAM_DRAW: c_uint = 0x88E0;
pub const TEXTURE0: c_uint = 0x84C0;
pub const TEXTURE_2D: c_uint = 0x0DE1;
pub const TEXTURE_MAG_FILTER: c_uint = 0x2800;
pub const TEXTURE_MIN_FILTER: c_uint = 0x2801;
pub const TEXTURE_WRAP_S: c_uint = 0x2802;
pub const TEXTURE_WRAP_T: c_uint = 0x2803;
pub const TRIANGLES: c_uint = 4;
pub const UNPACK_ALIGNMENT: c_uint = 0x0CF5;
pub const UNSIGNED_BYTE: c_uint = 0x1401;
pub const UNSIGNED_SHORT: c_uint = 0x1403;
pub const VERSION: c_uint = 0x1F02;
pub const VERTEX_SHADER: c_uint = 0x8B31;

macro_rules! functions {
    ($($name:ident = $symbol:literal ($($arg:ty),*) $(-> $ret:ty)?;)+) => {
        pub struct Gl { $(pub $name: unsafe extern "system" fn($($arg),*) $(-> $ret)?),+ }

        impl Gl {
            /// Looks every function up by name. Fails with the first one that is missing.
            ///
            /// # Safety
            /// `find` must return either null or a pointer to the named OpenGL function, and
            /// the functions may only be called while their context is current.
            pub unsafe fn load(find: &dyn Fn(&str) -> *const c_void) -> Result<Gl, String> {
                Ok(Gl { $($name: {
                    let p = find($symbol);
                    if p.is_null() {
                        return Err(format!("OpenGL has no {}", $symbol));
                    }
                    unsafe {
                        std::mem::transmute::<
                            *const c_void,
                            unsafe extern "system" fn($($arg),*) $(-> $ret)?,
                        >(p)
                    }
                }),+ })
            }
        }
    };
}

functions! {
    active_texture = "glActiveTexture" (c_uint);
    attach_shader = "glAttachShader" (c_uint, c_uint);
    bind_attrib_location = "glBindAttribLocation" (c_uint, c_uint, *const c_char);
    bind_buffer = "glBindBuffer" (c_uint, c_uint);
    bind_framebuffer = "glBindFramebuffer" (c_uint, c_uint);
    bind_texture = "glBindTexture" (c_uint, c_uint);
    blend_func = "glBlendFunc" (c_uint, c_uint);
    buffer_data = "glBufferData" (c_uint, isize, *const c_void, c_uint);
    check_framebuffer_status = "glCheckFramebufferStatus" (c_uint) -> c_uint;
    clear = "glClear" (c_uint);
    clear_color = "glClearColor" (f32, f32, f32, f32);
    compile_shader = "glCompileShader" (c_uint);
    create_program = "glCreateProgram" () -> c_uint;
    create_shader = "glCreateShader" (c_uint) -> c_uint;
    delete_buffers = "glDeleteBuffers" (c_int, *const c_uint);
    delete_framebuffers = "glDeleteFramebuffers" (c_int, *const c_uint);
    delete_program = "glDeleteProgram" (c_uint);
    delete_shader = "glDeleteShader" (c_uint);
    delete_textures = "glDeleteTextures" (c_int, *const c_uint);
    disable = "glDisable" (c_uint);
    draw_elements = "glDrawElements" (c_uint, c_int, c_uint, *const c_void);
    enable = "glEnable" (c_uint);
    enable_vertex_attrib_array = "glEnableVertexAttribArray" (c_uint);
    finish = "glFinish" ();
    framebuffer_texture_2d = "glFramebufferTexture2D" (c_uint, c_uint, c_uint, c_uint, c_int);
    gen_buffers = "glGenBuffers" (c_int, *mut c_uint);
    gen_framebuffers = "glGenFramebuffers" (c_int, *mut c_uint);
    gen_textures = "glGenTextures" (c_int, *mut c_uint);
    get_error = "glGetError" () -> c_uint;
    get_integerv = "glGetIntegerv" (c_uint, *mut c_int);
    get_program_info_log = "glGetProgramInfoLog" (c_uint, c_int, *mut c_int, *mut c_char);
    get_programiv = "glGetProgramiv" (c_uint, c_uint, *mut c_int);
    get_shader_info_log = "glGetShaderInfoLog" (c_uint, c_int, *mut c_int, *mut c_char);
    get_shaderiv = "glGetShaderiv" (c_uint, c_uint, *mut c_int);
    get_string = "glGetString" (c_uint) -> *const c_char;
    get_uniform_location = "glGetUniformLocation" (c_uint, *const c_char) -> c_int;
    link_program = "glLinkProgram" (c_uint);
    pixel_storei = "glPixelStorei" (c_uint, c_int);
    read_pixels = "glReadPixels" (c_int, c_int, c_int, c_int, c_uint, c_uint, *mut c_void);
    shader_source = "glShaderSource" (c_uint, c_int, *const *const c_char, *const c_int);
    tex_image_2d = "glTexImage2D"
        (c_uint, c_int, c_int, c_int, c_int, c_int, c_uint, c_uint, *const c_void);
    tex_parameteri = "glTexParameteri" (c_uint, c_uint, c_int);
    tex_sub_image_2d = "glTexSubImage2D"
        (c_uint, c_int, c_int, c_int, c_int, c_int, c_uint, c_uint, *const c_void);
    uniform_1i = "glUniform1i" (c_int, c_int);
    uniform_1f = "glUniform1f" (c_int, f32);
    uniform_4f = "glUniform4f" (c_int, f32, f32, f32, f32);
    use_program = "glUseProgram" (c_uint);
    vertex_attrib_pointer = "glVertexAttribPointer"
        (c_uint, c_int, c_uint, u8, c_int, *const c_void);
    viewport = "glViewport" (c_int, c_int, c_int, c_int);
}
