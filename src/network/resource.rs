//! Bridges litehtml resource callbacks to a single navigation's network budget.
use super::{PageNetwork, text, validate};
use litehtml::pixbuf::PixbufContainer;
use litehtml::{
    BackgroundLayer, BorderRadiuses, Borders, Color, ConicGradient, DocumentContainer,
    DrawContext, FontDescription, FontHandle, FontMetrics, LinearGradient, ListMarker,
    MediaFeatures, Position, RadialGradient, Size, TextTransform,
};
use std::cell::RefCell;
use url::Url;

const MAX_CSS_DEPTH: u8 = 8;

pub(crate) struct Container {
    pub pixbuf: PixbufContainer,
    base: Option<Url>,
    has_base_element: bool,
    network: RefCell<Option<PageNetwork>>,
    // litehtml passes the returned base unchanged for nested imports and images.
    // An opaque token lets the same stylesheet occur at multiple cascade positions
    // with different depths, without mistaking a redirect for an extra import.
    styles: RefCell<Vec<(Url, u8)>>,
}

impl Container {
    pub fn new(base: &str, network: Option<PageNetwork>, width: u32, height: u32) -> Self {
        Self {
            pixbuf: PixbufContainer::new(width.max(1), height.max(1)),
            base: Url::parse(base).ok().filter(|url| matches!(url.scheme(), "http" | "https")),
            has_base_element: false,
            network: RefCell::new(network),
            styles: RefCell::new(Vec::new()),
        }
    }

    fn resolve(&self, source: &str, css_base: &str) -> Option<(Url, u8)> {
        if source.trim().is_empty() {
            return None;
        }
        let styles = self.styles.borrow();
        let style = css_base.strip_prefix("neo-css:")
            .and_then(|index| index.parse::<usize>().ok())
            .and_then(|index| styles.get(index));
        let (base, depth) = style.map_or((self.base.as_ref(), 0), |(url, depth)| (Some(url), *depth));
        let mut url = match base {
            Some(base) => base.join(source),
            None => Url::parse(source),
        }.ok()?;
        validate(&url).ok()?;
        url.set_fragment(None);
        Some((url, depth))
    }

    pub fn load_pending_images(&mut self) {
        let pending = self.pixbuf.take_pending_images();
        if let Some(network) = self.network.get_mut() {
            for (key, _) in pending {
                if let Ok(url) = Url::parse(&key)
                    && let Ok(response) = network.resource(url)
                {
                    self.pixbuf.load_image_data(&key, &response.body);
                }
            }
        }
    }

    pub fn finish_network(&mut self) {
        drop(self.network.get_mut().take());
    }

    #[cfg(feature = "javascript")]
    pub fn page_scripts(&self, html: &str) -> Vec<String> {
        use std::ffi::{CStr, c_char, c_void};

        struct Scripts<'a> {
            container: &'a Container,
            sources: Vec<String>,
        }
        extern "C" fn collect(user: *mut c_void, src: *const c_char, typ: *const c_char, code: *const c_char) {
            crate::ffi(|| {
                // SAFETY: The synchronous Gumbo bridge passes the original user pointer
                // and nul-terminated strings; only src may be null (an inline script).
                let (state, typ, code) = unsafe {
                    (&mut *user.cast::<Scripts<'_>>(), CStr::from_ptr(typ), CStr::from_ptr(code))
                };
                let typ = typ.to_str().unwrap_or_default().trim();
                if !typ.is_empty() && !typ.eq_ignore_ascii_case("text/javascript")
                    && !typ.eq_ignore_ascii_case("application/javascript")
                    && !typ.eq_ignore_ascii_case("text/ecmascript")
                    && !typ.eq_ignore_ascii_case("application/ecmascript")
                {
                    return;
                }
                if src.is_null() {
                    if let Ok(code) = code.to_str() && !code.trim().is_empty() {
                        state.sources.push(code.to_owned());
                    }
                } else {
                    // SAFETY: A non-null src points into the live Gumbo parse tree.
                    let Ok(src) = (unsafe { CStr::from_ptr(src) }).to_str() else { return; };
                    let container = state.container;
                    if let Some((url, _)) = container.resolve(src, "")
                        && let Some(network) = container.network.borrow_mut().as_mut()
                        && let Ok(response) = network.resource(url)
                    {
                        state.sources.push(text(&response.body));
                    }
                }
            });
        }
        let mut scripts = Scripts { container: self, sources: Vec::new() };
        // SAFETY: Both borrows outlive the synchronous parser and none escape it.
        unsafe {
            litehtml_sys::neo_collect_page_scripts(html.as_ptr().cast(), html.len(), collect, (&mut scripts as *mut Scripts<'_>).cast());
        }
        scripts.sources
    }
}

impl DocumentContainer for Container {
    fn create_font(&mut self, descr: &FontDescription) -> (FontHandle, FontMetrics) {
        self.pixbuf.create_font(descr)
    }
    fn delete_font(&mut self, font: FontHandle) {
        self.pixbuf.delete_font(font);
    }
    fn text_width(&self, text: &str, font: FontHandle) -> f32 {
        self.pixbuf.text_width(text, font)
    }
    fn draw_text(&mut self, hdc: DrawContext, text: &str, font: FontHandle, color: Color, pos: Position) {
        self.pixbuf.draw_text(hdc, text, font, color, pos);
    }
    fn pt_to_px(&self, pt: f32) -> f32 { self.pixbuf.pt_to_px(pt) }
    fn default_font_size(&self) -> f32 { self.pixbuf.default_font_size() }
    fn default_font_name(&self) -> &str { self.pixbuf.default_font_name() }
    fn draw_list_marker(&mut self, hdc: DrawContext, marker: &ListMarker) {
        self.pixbuf.draw_list_marker(hdc, marker);
    }
    fn set_base_url(&mut self, base: &str) {
        if !self.has_base_element {
            self.has_base_element = true;
            if let Some(url) = self.base.as_ref().and_then(|document| document.join(base).ok()) {
                self.base = Some(url);
            }
        }
    }
    fn import_css(&self, source: &str, base: &str) -> (String, Option<String>) {
        let stylesheet = (|| {
            let (url, depth) = self.resolve(source, base)?;
            if depth >= MAX_CSS_DEPTH { return None; }
            let response = self.network.borrow_mut().as_mut()?.resource(url).ok()?;
            let mut styles = self.styles.borrow_mut();
            let key = format!("neo-css:{}", styles.len());
            styles.push((response.final_url, depth + 1));
            Some((text(&response.body).replace('\0', "\u{fffd}"), Some(key)))
        })();
        stylesheet.unwrap_or_default()
    }
    fn load_image(&mut self, src: &str, base: &str, redraw: bool) {
        if self.network.get_mut().is_some() && let Some((url, _)) = self.resolve(src, base) {
            self.pixbuf.load_image(url.as_str(), "", redraw);
        }
    }
    fn get_image_size(&self, src: &str, base: &str) -> Size {
        self.resolve(src, base).map_or_else(Size::default, |(url, _)| self.pixbuf.get_image_size(url.as_str(), ""))
    }
    fn draw_image(&mut self, hdc: DrawContext, layer: &BackgroundLayer, src: &str, base: &str) {
        if let Some((url, _)) = self.resolve(src, base) {
            self.pixbuf.draw_image(hdc, layer, url.as_str(), "");
        }
    }
    fn draw_solid_fill(&mut self, hdc: DrawContext, layer: &BackgroundLayer, color: Color) {
        self.pixbuf.draw_solid_fill(hdc, layer, color);
    }
    fn draw_linear_gradient(&mut self, hdc: DrawContext, layer: &BackgroundLayer, gradient: &LinearGradient) {
        self.pixbuf.draw_linear_gradient(hdc, layer, gradient);
    }
    fn draw_radial_gradient(&mut self, hdc: DrawContext, layer: &BackgroundLayer, gradient: &RadialGradient) {
        self.pixbuf.draw_radial_gradient(hdc, layer, gradient);
    }
    fn draw_conic_gradient(&mut self, hdc: DrawContext, layer: &BackgroundLayer, gradient: &ConicGradient) {
        self.pixbuf.draw_conic_gradient(hdc, layer, gradient);
    }
    fn draw_borders(&mut self, hdc: DrawContext, borders: &Borders, pos: Position, root: bool) {
        self.pixbuf.draw_borders(hdc, borders, pos, root);
    }
    fn set_caption(&mut self, caption: &str) { self.pixbuf.set_caption(caption); }
    fn transform_text(&self, text: &str, transform: TextTransform) -> String {
        self.pixbuf.transform_text(text, transform)
    }
    fn set_clip(&mut self, pos: Position, radius: BorderRadiuses) { self.pixbuf.set_clip(pos, radius); }
    fn del_clip(&mut self) { self.pixbuf.del_clip(); }
    fn get_viewport(&self) -> Position { self.pixbuf.get_viewport() }
    fn get_media_features(&self) -> MediaFeatures { self.pixbuf.get_media_features() }
    fn get_language(&self) -> (String, String) { self.pixbuf.get_language() }
}
