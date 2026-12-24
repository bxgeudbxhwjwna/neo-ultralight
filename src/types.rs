//! ABI-stable public types. Keep these layouts synchronized with `include/`.
use core::ffi::c_void;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ULIntRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl ULIntRect {
    pub const fn empty() -> Self {
        Self {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        }
    }
    pub const fn is_empty(self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ULRect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

pub const UL_COLOR_SPACE_SRGB: u8 = 0;
pub const UL_COLOR_FLAGS_SET: u8 = 1 << 0;
pub const UL_COLOR_FLAGS_INVALID: u8 = 1 << 1;

/// Ultralight 2.0 color. Zero initialization means "unset", not transparent.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ULColor {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
    pub space: u8,
    pub flags: u8,
}

impl ULColor {
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self {
            r,
            g,
            b,
            a,
            space: UL_COLOR_SPACE_SRGB,
            flags: UL_COLOR_FLAGS_SET,
        }
    }

    pub fn to_rgba8(self) -> Option<[u8; 4]> {
        if self.flags & UL_COLOR_FLAGS_SET == 0
            || self.flags & UL_COLOR_FLAGS_INVALID != 0
            || self.space != UL_COLOR_SPACE_SRGB
        {
            return None;
        }
        let channels = [self.r, self.g, self.b, self.a];
        if channels
            .iter()
            .any(|channel| !channel.is_finite() || !(0.0..=1.0).contains(channel))
        {
            return None;
        }
        Some(channels.map(|channel| (channel * 255.0).round() as u8))
    }
}

const _: () = assert!(size_of::<ULColor>() == 20);

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ULRenderTarget {
    pub is_empty: bool,
    pub width: u32,
    pub height: u32,
    pub texture_id: u32,
    pub texture_width: u32,
    pub texture_height: u32,
    pub texture_format: u32,
    pub uv_coords: ULRect,
    pub render_buffer_id: u32,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ULBitmapFormat {
    A8Unorm = 0,
    #[default]
    Bgra8UnormSrgb = 1,
    Rg8Unorm = 2,
    Bc1Unorm = 3,
    Bc2Unorm = 4,
    Bc3Unorm = 5,
    Bc7Unorm = 6,
    Rgba16f = 7,
    Rgba16ui = 8,
    Rgba32f = 9,
}

impl ULBitmapFormat {
    pub fn from_raw(value: i32) -> Option<Self> {
        Some(match value {
            0 => Self::A8Unorm,
            1 => Self::Bgra8UnormSrgb,
            2 => Self::Rg8Unorm,
            3 => Self::Bc1Unorm,
            4 => Self::Bc2Unorm,
            5 => Self::Bc3Unorm,
            6 => Self::Bc7Unorm,
            7 => Self::Rgba16f,
            8 => Self::Rgba16ui,
            9 => Self::Rgba32f,
            _ => return None,
        })
    }
}

pub type ULLogLevel = i32;
pub type ULString = *mut crate::string::NeoString;
pub type ULConfig = *mut crate::config::Config;
pub type ULViewConfig = *mut crate::config::ViewConfig;
pub type ULRenderer = *mut crate::renderer::Renderer;
pub type ULSession = *mut crate::renderer::Session;
pub type ULView = *mut crate::renderer::View;
pub type ULBitmap = *mut crate::bitmap::Bitmap;
pub type ULSurface = *mut crate::bitmap::BitmapSurface;
pub type ULBitmapSurface = *mut crate::bitmap::BitmapSurface;
pub type ULBuffer = *mut crate::buffer::Buffer;
pub type ULKeyEvent = *mut crate::events::KeyEvent;
pub type ULMouseEvent = *mut crate::events::MouseEvent;
pub type ULScrollEvent = *mut crate::events::ScrollEvent;
pub type ULClipboardData = *mut c_void;
pub type ULJSContext = *mut c_void;
pub type ULJSValue = *mut c_void;
pub type ULJSClass = *mut c_void;
pub type ULJSAPI = *mut c_void;
pub type ULJSPromiseResolver = *mut c_void;
pub type ULUserDataDestroyCallback = Option<unsafe extern "C" fn(*mut c_void)>;

pub const UL_BITMAP_MAX_DIMENSION: u32 = 16_384;
