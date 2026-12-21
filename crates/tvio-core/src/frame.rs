//! What the core hands to a renderer: one backdrop and a flat list of textured quads.
//!
//! Everything on screen is a quad that samples one texture and multiplies it by a colour.
//! That is one texture fetch per pixel, which even an OpenGL ES 2.0 set-top box can do many
//! times over, and it lets the GPU and software renderers share a single definition of
//! "correct".

use crate::geom::Rect;

/// Texture 0 is always the shared atlas of glyphs, masks and icons.
pub const ATLAS: TexId = 0;
pub const ATLAS_SIZE: u32 = 1024;

pub type TexId = u32;

/// Texture coordinates, normalised to 0..=65535.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Uv {
    pub u0: u16,
    pub v0: u16,
    pub u1: u16,
    pub v1: u16,
}

impl Uv {
    pub const FULL: Uv = Uv { u0: 0, v0: 0, u1: 65535, v1: 65535 };

    pub fn from_px(x: u32, y: u32, w: u32, h: u32, size: u32) -> Uv {
        let n = |v: u32| ((v as u64 * 65535 + size as u64 / 2) / size as u64) as u16;
        Uv { u0: n(x), v0: n(y), u1: n(x + w), v1: n(y + h) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    pub rect: Rect,
    pub uv: Uv,
    /// Premultiplied RGBA multiplied into every sample.
    pub color: [u8; 4],
    pub tex: TexId,
}

pub const MESH_COLS: usize = 32;
pub const MESH_ROWS: usize = 18;
pub const MESH_POINTS: usize = (MESH_COLS + 1) * (MESH_ROWS + 1);

/// The full-screen layer underneath everything. Always opaque, so it doubles as the clear.
#[derive(Clone, Debug, PartialEq)]
pub enum Backdrop {
    /// A soft light on a dark wall, as a coarse grid of colours the GPU interpolates.
    /// 16 bits per channel, because 8 would put visible contour lines in a dark gradient.
    Light(Box<[[u16; 3]; MESH_POINTS]>),
    /// A picture already cropped, dimmed and scrimmed to exactly the screen size.
    Picture(TexId),
    Solid([u8; 3]),
}

/// Texture work to do before drawing a frame.
#[derive(Clone, Debug)]
pub enum Upload {
    /// Coverage values for part of the atlas.
    Atlas {
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        coverage: Vec<u8>,
    },
    /// A new, immutable, premultiplied RGBA8 texture. Never updated in place: rewriting a
    /// texture that an earlier frame is still reading makes tiled GPUs copy or stall.
    Create {
        id: TexId,
        w: u32,
        h: u32,
        rgba: Vec<u8>,
    },
    Delete {
        id: TexId,
    },
}

pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub backdrop: Backdrop,
    pub quads: Vec<Quad>,
}

impl Frame {
    /// Draw calls a renderer needs: runs of consecutive quads sharing a texture.
    pub fn batches(&self) -> usize {
        let mut last = None;
        self.quads.iter().filter(|q| last.replace(q.tex) != Some(q.tex)).count()
    }
}
