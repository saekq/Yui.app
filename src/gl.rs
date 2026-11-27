//! Minimal OpenGL 3.3 function loader. Functions are resolved at startup through the
//! platform's loader (wglGetProcAddress / glXGetProcAddress).

#![allow(non_snake_case, dead_code, clippy::too_many_arguments, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_void, CStr, CString};

pub type GLenum = u32;
pub type GLuint = u32;
pub type GLint = i32;
pub type GLsizei = i32;
pub type GLfloat = f32;
pub type GLboolean = u8;
pub type GLbitfield = u32;
pub type GLsizeiptr = isize;
pub type GLintptr = isize;

pub const FALSE: GLboolean = 0;
pub const TRUE: GLboolean = 1;
pub const COLOR_BUFFER_BIT: GLbitfield = 0x4000;
pub const BLEND: GLenum = 0x0BE2;
pub const SCISSOR_TEST: GLenum = 0x0C11;
pub const DEPTH_TEST: GLenum = 0x0B71;
pub const CULL_FACE: GLenum = 0x0B44;
pub const SRC_ALPHA: GLenum = 0x0302;
pub const ONE_MINUS_SRC_ALPHA: GLenum = 0x0303;
pub const ONE: GLenum = 1;
pub const TRIANGLES: GLenum = 0x0004;
pub const TRIANGLE_STRIP: GLenum = 0x0005;
pub const FLOAT: GLenum = 0x1406;
pub const UNSIGNED_BYTE: GLenum = 0x1401;
pub const ARRAY_BUFFER: GLenum = 0x8892;
pub const STATIC_DRAW: GLenum = 0x88E4;
pub const DYNAMIC_DRAW: GLenum = 0x88E8;
pub const STREAM_DRAW: GLenum = 0x88E0;
pub const VERTEX_SHADER: GLenum = 0x8B31;
pub const FRAGMENT_SHADER: GLenum = 0x8B30;
pub const COMPILE_STATUS: GLenum = 0x8B81;
pub const LINK_STATUS: GLenum = 0x8B82;
pub const INFO_LOG_LENGTH: GLenum = 0x8B84;
pub const TEXTURE_2D: GLenum = 0x0DE1;
pub const TEXTURE0: GLenum = 0x84C0;
pub const TEXTURE_MIN_FILTER: GLenum = 0x2801;
pub const TEXTURE_MAG_FILTER: GLenum = 0x2800;
pub const TEXTURE_WRAP_S: GLenum = 0x2802;
pub const TEXTURE_WRAP_T: GLenum = 0x2803;
pub const LINEAR: GLint = 0x2601;
pub const NEAREST: GLint = 0x2600;
pub const CLAMP_TO_EDGE: GLint = 0x812F;
pub const R8: GLint = 0x8229;
pub const RED: GLenum = 0x1903;
pub const RGBA: GLenum = 0x1908;
pub const RGBA8: GLint = 0x8058;
pub const BGRA: GLenum = 0x80E1;
pub const TEXTURE_SWIZZLE_A: GLenum = 0x8E45;
pub const UNPACK_ALIGNMENT: GLenum = 0x0CF5;
pub const PACK_ALIGNMENT: GLenum = 0x0D05;
pub const VENDOR: GLenum = 0x1F00;
pub const RENDERER: GLenum = 0x1F01;
pub const VERSION: GLenum = 0x1F02;
pub const SHADING_LANGUAGE_VERSION: GLenum = 0x8B8C;
pub const MAX_TEXTURE_SIZE: GLenum = 0x0D33;
pub const NO_ERROR: GLenum = 0;
pub const FRAMEBUFFER_SRGB: GLenum = 0x8DB9;
pub const MULTISAMPLE: GLenum = 0x809D;
pub const FRAMEBUFFER: GLenum = 0x8D40;
pub const READ_FRAMEBUFFER: GLenum = 0x8CA8;
pub const DRAW_FRAMEBUFFER: GLenum = 0x8CA9;
pub const COLOR_ATTACHMENT0: GLenum = 0x8CE0;
pub const FRAMEBUFFER_COMPLETE: GLenum = 0x8CD5;

macro_rules! gl_api {
    ($( $name:ident ( $($arg:ident : $ty:ty),* ) $(-> $ret:ty)? ; )*) => {
        pub struct Gl { $( $name: unsafe extern "system" fn($($ty),*) $(-> $ret)?, )* }
        impl Gl {
            /// Resolve every function; fails with the first missing name.
            pub unsafe fn load(loader: &dyn Fn(&str) -> *const c_void) -> Result<Gl, String> {
                Ok(Gl { $( $name: {
                    let p = loader(concat!("gl", stringify!($name)));
                    if p.is_null() { return Err(format!("OpenGL function gl{} is missing (OpenGL 3.3 is required)", stringify!($name))); }
                    std::mem::transmute::<*const c_void, unsafe extern "system" fn($($ty),*) $(-> $ret)?>(p)
                }, )* })
            }
            $( #[inline] pub unsafe fn $name(&self, $($arg: $ty),*) $(-> $ret)? { (self.$name)($($arg),*) } )*
        }
    };
}

gl_api! {
    Viewport(x: GLint, y: GLint, w: GLsizei, h: GLsizei);
    Scissor(x: GLint, y: GLint, w: GLsizei, h: GLsizei);
    Clear(mask: GLbitfield);
    ClearColor(r: GLfloat, g: GLfloat, b: GLfloat, a: GLfloat);
    Enable(cap: GLenum);
    Disable(cap: GLenum);
    BlendFunc(s: GLenum, d: GLenum);
    BlendFuncSeparate(sc: GLenum, dc: GLenum, sa: GLenum, da: GLenum);
    GetError() -> GLenum;
    GetString(name: GLenum) -> *const u8;
    GetIntegerv(name: GLenum, data: *mut GLint);
    PixelStorei(name: GLenum, param: GLint);
    ReadPixels(x: GLint, y: GLint, w: GLsizei, h: GLsizei, format: GLenum, ty: GLenum, data: *mut c_void);
    Finish();
    GenTextures(n: GLsizei, out: *mut GLuint);
    DeleteTextures(n: GLsizei, ids: *const GLuint);
    BindTexture(target: GLenum, id: GLuint);
    ActiveTexture(unit: GLenum);
    TexImage2D(target: GLenum, level: GLint, internal: GLint, w: GLsizei, h: GLsizei, border: GLint, format: GLenum, ty: GLenum, data: *const c_void);
    TexSubImage2D(target: GLenum, level: GLint, x: GLint, y: GLint, w: GLsizei, h: GLsizei, format: GLenum, ty: GLenum, data: *const c_void);
    TexParameteri(target: GLenum, name: GLenum, param: GLint);
    GenBuffers(n: GLsizei, out: *mut GLuint);
    DeleteBuffers(n: GLsizei, ids: *const GLuint);
    BindBuffer(target: GLenum, id: GLuint);
    BufferData(target: GLenum, size: GLsizeiptr, data: *const c_void, usage: GLenum);
    BufferSubData(target: GLenum, offset: GLintptr, size: GLsizeiptr, data: *const c_void);
    GenVertexArrays(n: GLsizei, out: *mut GLuint);
    DeleteVertexArrays(n: GLsizei, ids: *const GLuint);
    BindVertexArray(id: GLuint);
    EnableVertexAttribArray(index: GLuint);
    VertexAttribPointer(index: GLuint, size: GLint, ty: GLenum, normalized: GLboolean, stride: GLsizei, offset: *const c_void);
    VertexAttribDivisor(index: GLuint, divisor: GLuint);
    CreateShader(ty: GLenum) -> GLuint;
    DeleteShader(id: GLuint);
    ShaderSource(id: GLuint, count: GLsizei, strings: *const *const c_char, lengths: *const GLint);
    CompileShader(id: GLuint);
    GetShaderiv(id: GLuint, name: GLenum, out: *mut GLint);
    GetShaderInfoLog(id: GLuint, max: GLsizei, len: *mut GLsizei, log: *mut c_char);
    CreateProgram() -> GLuint;
    DeleteProgram(id: GLuint);
    AttachShader(prog: GLuint, shader: GLuint);
    LinkProgram(prog: GLuint);
    GetProgramiv(id: GLuint, name: GLenum, out: *mut GLint);
    GetProgramInfoLog(id: GLuint, max: GLsizei, len: *mut GLsizei, log: *mut c_char);
    UseProgram(prog: GLuint);
    GetUniformLocation(prog: GLuint, name: *const c_char) -> GLint;
    Uniform1i(loc: GLint, v: GLint);
    Uniform1f(loc: GLint, v: GLfloat);
    Uniform2f(loc: GLint, a: GLfloat, b: GLfloat);
    Uniform3f(loc: GLint, a: GLfloat, b: GLfloat, c: GLfloat);
    Uniform4f(loc: GLint, a: GLfloat, b: GLfloat, c: GLfloat, d: GLfloat);
    Uniform1fv(loc: GLint, count: GLsizei, v: *const GLfloat);
    Uniform4fv(loc: GLint, count: GLsizei, v: *const GLfloat);
    DrawArrays(mode: GLenum, first: GLint, count: GLsizei);
    DrawArraysInstanced(mode: GLenum, first: GLint, count: GLsizei, instances: GLsizei);
    GenFramebuffers(n: GLsizei, out: *mut GLuint);
    DeleteFramebuffers(n: GLsizei, ids: *const GLuint);
    BindFramebuffer(target: GLenum, id: GLuint);
    FramebufferTexture2D(target: GLenum, attachment: GLenum, textarget: GLenum, tex: GLuint, level: GLint);
    CheckFramebufferStatus(target: GLenum) -> GLenum;
    BlitFramebuffer(sx0: GLint, sy0: GLint, sx1: GLint, sy1: GLint, dx0: GLint, dy0: GLint, dx1: GLint, dy1: GLint, mask: GLbitfield, filter: GLenum);
}

impl Gl {
    pub unsafe fn string(&self, name: GLenum) -> String {
        let p = self.GetString(name);
        if p.is_null() {
            return String::new();
        }
        CStr::from_ptr(p as *const c_char).to_string_lossy().into_owned()
    }

    pub unsafe fn compile(&self, ty: GLenum, src: &str) -> Result<GLuint, String> {
        let id = self.CreateShader(ty);
        let c = CString::new(src).unwrap();
        let ptr = c.as_ptr();
        self.ShaderSource(id, 1, &ptr, std::ptr::null());
        self.CompileShader(id);
        let mut ok = 0;
        self.GetShaderiv(id, COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let mut len = 0;
            self.GetShaderiv(id, INFO_LOG_LENGTH, &mut len);
            let mut buf = vec![0u8; len.max(1) as usize];
            self.GetShaderInfoLog(id, len, std::ptr::null_mut(), buf.as_mut_ptr() as *mut c_char);
            self.DeleteShader(id);
            return Err(String::from_utf8_lossy(&buf).trim_end_matches('\0').to_string());
        }
        Ok(id)
    }

    pub unsafe fn program(&self, vs: &str, fs: &str) -> Result<GLuint, String> {
        let v = self.compile(VERTEX_SHADER, vs).map_err(|e| format!("vertex shader: {e}"))?;
        let f = self.compile(FRAGMENT_SHADER, fs).map_err(|e| format!("fragment shader: {e}"))?;
        let p = self.CreateProgram();
        self.AttachShader(p, v);
        self.AttachShader(p, f);
        self.LinkProgram(p);
        self.DeleteShader(v);
        self.DeleteShader(f);
        let mut ok = 0;
        self.GetProgramiv(p, LINK_STATUS, &mut ok);
        if ok == 0 {
            let mut len = 0;
            self.GetProgramiv(p, INFO_LOG_LENGTH, &mut len);
            let mut buf = vec![0u8; len.max(1) as usize];
            self.GetProgramInfoLog(p, len, std::ptr::null_mut(), buf.as_mut_ptr() as *mut c_char);
            return Err(format!("link: {}", String::from_utf8_lossy(&buf).trim_end_matches('\0')));
        }
        Ok(p)
    }

    pub unsafe fn uniform(&self, prog: GLuint, name: &str) -> GLint {
        let c = CString::new(name).unwrap();
        self.GetUniformLocation(prog, c.as_ptr())
    }
}
