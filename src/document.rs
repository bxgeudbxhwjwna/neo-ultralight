//! HTML document ownership and software rasterization via litehtml.
//!
//! The litehtml document borrows its container. The container is therefore
//! pinned on the heap and the document is explicitly destroyed before it.
#![cfg(feature = "html")]

#[cfg(not(any(feature = "http", feature = "https")))]
use litehtml::pixbuf::PixbufContainer as Container;
#[cfg(any(feature = "http", feature = "https"))]
use crate::network::resource::Container;
use litehtml::{Document as LiteDocument, DocumentContainer, DrawContext, Position};
use std::ptr::NonNull;

pub struct Document {
    // This declaration order is intentional; Drop also enforces it explicitly.
    inner: Option<LiteDocument<'static>>,
    container: NonNull<Container>,
    pub title: String,
}

impl Document {
    pub fn load(html: &str, base_url: &str) -> Option<Self> {
        #[cfg(any(feature = "http", feature = "https"))]
        let container = Container::new(base_url, None, 1, 1);
        #[cfg(not(any(feature = "http", feature = "https")))]
        let container = { let _ = base_url; Container::new(1, 1) };
        Self::parse(html, container)
    }

    #[cfg(any(feature = "http", feature = "https"))]
    pub(crate) fn load_web(
        html: &str,
        url: &str,
        network: crate::network::PageNetwork,
        width: u32,
        height: u32,
        javascript: bool,
    ) -> Option<(Self, Vec<String>)> {
        let input = html.replace('\0', "\u{fffd}");
        let mut document = Self::parse(&input, Container::new(url, Some(network), width, height))?;
        // Discover viewport-dependent images during the initial layout, before
        // any host callback or rendering. No later render can start network I/O.
        let inner = document.inner.as_mut()?;
        inner.render(width.max(1) as f32);
        // SAFETY: These container operations do not re-enter litehtml.
        let scripts = unsafe {
            inner.with_container_mut(|container| {
                // The trait object was created from exactly this concrete type in parse().
                let container = &mut *(std::ptr::from_mut(container) as *mut Container);
                container.load_pending_images();
                #[cfg(feature = "javascript")]
                let scripts = if javascript { container.page_scripts(&input) } else { Vec::new() };
                #[cfg(not(feature = "javascript"))]
                let scripts = { let _ = javascript; Vec::new() };
                container.finish_network();
                scripts
            })
        };
        Some((document, scripts))
    }

    fn parse(html: &str, container: Container) -> Option<Self> {
        let container = NonNull::new(Box::into_raw(Box::new(container)))?;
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

    /// Access the short-lived native handle while this document is alive.
    /// The browser bridge retains individual elements separately.
    #[cfg(feature = "javascript")]
    pub(crate) fn with_raw<R>(&mut self, f: impl FnOnce(*mut litehtml_sys::lh_document_t) -> R) -> R {
        f(self.inner.as_ref().expect("document missing").as_raw())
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
            inner.with_container_mut(|container| {
                let container = &mut *(std::ptr::from_mut(container) as *mut Container);
                #[cfg(any(feature = "http", feature = "https"))]
                let container = &mut container.pixbuf;
                container.resize(width, height);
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
        let rgba = unsafe {
            inner.with_container_mut(|container| {
                let container = &*(std::ptr::from_mut(container) as *mut Container);
                #[cfg(any(feature = "http", feature = "https"))]
                let container = &container.pixbuf;
                container.pixels().to_vec()
            })
        };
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
