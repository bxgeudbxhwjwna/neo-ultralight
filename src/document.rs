//! HTML document ownership and software rasterization via litehtml.
//!
//! The litehtml document borrows its container. The container is therefore
//! pinned on the heap and the document is explicitly destroyed before it.
#![cfg(feature = "html")]

use litehtml::pixbuf::PixbufContainer;
use litehtml::{Document as LiteDocument, DocumentContainer, DrawContext, Position};
use std::ptr::NonNull;

pub struct Document {
    // This declaration order is intentional; Drop also enforces it explicitly.
    inner: Option<LiteDocument<'static>>,
    container: NonNull<PixbufContainer>,
    pub title: String,
}

impl Document {
    pub fn load(html: &str, _base_url: &str) -> Option<Self> {
        let container = NonNull::new(Box::into_raw(Box::new(PixbufContainer::new(1, 1))))?;
        // SAFETY: the allocation stays pinned until after `inner` is destroyed.
        let container_ref: &mut dyn DocumentContainer = unsafe { &mut *container.as_ptr() };
        // SAFETY: Drop releases `inner` before its uniquely-owned container.
        let erased: &'static mut dyn DocumentContainer =
            unsafe { std::mem::transmute(container_ref) };
        let inner = match LiteDocument::from_html(html, erased, None, None) {
            Ok(document) => document,
            Err(_) => {
                // SAFETY: no document was created, so the container is unborrowed.
                unsafe { drop(Box::from_raw(container.as_ptr())) };
                return None;
            }
        };
        let title = inner
            .root()
            .and_then(|root| root.select_one("title"))
            .map(|title| title.get_text())
            .unwrap_or_default();
        Some(Self {
            inner: Some(inner),
            container,
            title,
        })
    }

    /// Render at CSS-pixel resolution into premultiplied BGRA8 pixels.
    pub fn render(
        &mut self,
        width: u32,
        height: u32,
        scroll_x: i32,
        scroll_y: i32,
    ) -> Option<Vec<u8>> {
        let inner = self.inner.as_mut()?;
        // SAFETY: resizing does not call back into the document. No other
        // container operation is performed until this borrow has ended.
        unsafe {
            inner.with_container_mut(|_| {
                // This unique pointer is only accessed while the document is
                // mutably borrowed, excluding simultaneous litehtml callbacks.
                self.container.as_mut().resize(width, height);
            })
        };
        let _ = inner.render(width as f32);
        inner.draw(
            DrawContext::default(),
            -scroll_x as f32,
            -scroll_y as f32,
            Some(Position {
                // draw() adds the negative scroll offset to element positions.
                // The clip therefore belongs to viewport, not document, space.
                x: 0.0,
                y: 0.0,
                width: width as f32,
                height: height as f32,
            }),
        );
        // SAFETY: pixels() only reads the container and cannot re-enter litehtml.
        let rgba =
            unsafe { inner.with_container_mut(|_| self.container.as_ref().pixels().to_vec()) };
        let mut bgra = rgba;
        for pixel in bgra.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        Some(bgra)
    }
}

impl Drop for Document {
    fn drop(&mut self) {
        // litehtml may call delete_font while destroying the document.
        drop(self.inner.take());
        // SAFETY: the document no longer borrows this uniquely-owned container.
        unsafe { drop(Box::from_raw(self.container.as_ptr())) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_uses_viewport_clipping_coordinates() {
        let mut document =
            Document::load("<style>html,body{margin:0;background:red}</style>", "").unwrap();
        let normal = document.render(32, 32, 0, 0).unwrap();
        let scrolled = document.render(32, 32, 0, 8).unwrap();
        assert_eq!(scrolled, normal);
    }

    #[test]
    fn real_html_layout_produces_premultiplied_bgra() {
        let mut document = Document::load("<title>Example</title><style>body{background:#336699;color:white}</style><h1>Hello</h1>", "").unwrap();
        assert_eq!(document.title, "Example");
        let pixels = document.render(160, 100, 0, 0).unwrap();
        assert_eq!(pixels.len(), 160 * 100 * 4);
        assert!(
            pixels
                .chunks_exact(4)
                .any(|pixel| pixel == [153, 102, 51, 255])
        );
        assert!(
            pixels
                .chunks_exact(4)
                .all(|pixel| pixel.iter().take(3).all(|channel| *channel <= pixel[3]))
        );
    }
}
