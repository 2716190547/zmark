//! Render large canvases and draw.io PNG fallbacks without passing the original
//! XML to an image loader with a filesystem resolver.
use super::{check_dimensions, MAX_INPUT_BYTES};
use resvg::tiny_skia::{Pixmap, Transform};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, LazyLock, Mutex,
};

#[derive(Default)]
struct PngBudget {
    count: usize,
    pixels: u64,
    bytes: u64,
    error: Option<&'static str>,
}

impl PngBudget {
    fn accept(&mut self, mime: &str, data: &[u8]) -> Result<(), &'static str> {
        if mime != "image/png"
            || !data.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
            || data.len() < 24
        {
            return Err("SVG 仅支持有效的内嵌 PNG 图片");
        }
        // Some draw.io labels are very wide strips. Bound their area, not just width.
        let w = u32::from_be_bytes(data[16..20].try_into().unwrap());
        let h = u32::from_be_bytes(data[20..24].try_into().unwrap());
        let area = u64::from(w) * u64::from(h);
        if w.max(h) > 32768 || area == 0 || area > 8_000_000 {
            return Err("SVG 内嵌 PNG 超限：单张最多 800 万像素，最长边 32768px");
        }
        self.count += 1;
        self.pixels += area;
        self.bytes += data.len() as u64;
        if self.count > 512 || self.pixels > 64_000_000 || self.bytes > MAX_INPUT_BYTES {
            return Err("SVG 内嵌 PNG 超限：最多 512 张、累计 6400 万像素或 20MiB");
        }
        // resvg silently skips corrupt PNGs. Validate one at a time, retaining
        // only the compressed data in the parsed tree.
        Pixmap::decode_png(data).map_err(|_| "SVG 内嵌 PNG 损坏")?;
        Ok(())
    }
}

pub(super) fn parse(xml: &str, cancel: &AtomicBool) -> Result<(usvg::Tree, u64), String> {
    static FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    });
    let budget = Mutex::new(PngBudget::default());
    let mut options = usvg::Options::default();
    if xml.contains("<text") || xml.contains(":text") {
        options.fontdb = FONTS.clone();
    }
    options.image_href_resolver = usvg::ImageHrefResolver {
        resolve_data: Box::new(|mime, data, _| {
            let mut budget = budget.lock().unwrap();
            if budget.error.is_some() || cancel.load(Ordering::Relaxed) {
                return None;
            }
            if let Err(error) = budget.accept(mime, &data) {
                budget.error = Some(error);
                return None;
            }
            Some(usvg::ImageKind::PNG(data))
        }),
        resolve_string: Box::new(|_, _| {
            budget.lock().unwrap().error = Some("不支持 SVG 外部图像");
            None
        }),
    };
    let tree =
        usvg::Tree::from_str(xml, &options).map_err(|e| format!("图片损坏或格式不支持：{e}"))?;
    drop(options);
    let budget = budget.into_inner().unwrap();
    if cancel.load(Ordering::Relaxed) {
        return Err("图片加载已取消".into());
    }
    if let Some(error) = budget.error {
        return Err(error.into());
    }
    Ok((tree, budget.bytes))
}

#[derive(Debug)]
pub(crate) struct Diagram {
    tree: usvg::Tree,
    pub(crate) filter_size: Option<(f32, f32)>,
}

impl Diagram {
    pub(super) fn new(tree: usvg::Tree) -> Self {
        // Unfiltered layers are clipped to their destination in our resvg patch.
        // Only filters need a potentially larger, offscreen input buffer.
        fn visit(group: &usvg::Group, size: &mut (f32, f32)) {
            if !group.filters().is_empty() {
                let bbox = group.abs_layer_bounding_box();
                size.0 = size.0.max(bbox.width());
                size.1 = size.1.max(bbox.height());
            }
            for child in group.children() {
                if let usvg::Node::Group(group) = child {
                    visit(group, size);
                }
            }
        }
        let mut size = (0., 0.);
        visit(tree.root(), &mut size);
        Self {
            tree,
            filter_size: (size.0 > 0.).then_some(size),
        }
    }

    pub(crate) fn render(
        &self,
        px: (u32, u32),
        region: Option<(f32, f32, f32, f32)>,
    ) -> Option<Arc<gpui::RenderImage>> {
        let (w, h) = px;
        check_dimensions(w, h).ok()?;
        let size = self.tree.size();
        let (x, y, rw, rh) = region.unwrap_or((0., 0., size.width(), size.height()));
        let transform = Transform::from_scale(w as f32 / rw, h as f32 / rh).pre_translate(-x, -y);
        if !transform.is_valid() {
            return None;
        }
        let mut pixels = Pixmap::new(w, h)?;
        resvg::render(&self.tree, transform, &mut pixels.as_mut());
        for pixel in pixels.data_mut().chunks_exact_mut(4) {
            gpui::swap_rgba_pa_to_bgra(pixel);
        }
        let image = image::RgbaImage::from_raw(w, h, pixels.take())?;
        Some(Arc::new(gpui::RenderImage::new(vec![image::Frame::new(
            image,
        )])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_clipped_layer_is_local_but_filters_keep_their_guard() {
        let xml = r#"<svg xmlns="http://www.w3.org/2000/svg" width="22400" height="11600">
          <clipPath id="left"><rect width="20010" height="11600"/></clipPath>
          <g clip-path="url(#left)" opacity=".5">
            <rect width="22400" height="11600" fill="red"/>
          </g></svg>"#;
        let diagram = Diagram::new(parse(xml, &AtomicBool::default()).unwrap().0);
        assert!(diagram.filter_size.is_none());
        let image = diagram
            .render((100, 100), Some((20000., 10000., 20., 20.)))
            .unwrap();
        let bytes = image.as_bytes(0).unwrap();
        assert!((126..=129).contains(&bytes[3]));
        assert_eq!(bytes[99 * 4 + 3], 0);

        let xml = r#"<svg xmlns="http://www.w3.org/2000/svg" width="22400" height="11600">
          <filter id="blur"><feGaussianBlur stdDeviation="3"/></filter>
          <g filter="url(#blur)"><rect width="22400" height="11600"/></g></svg>"#;
        let diagram = Diagram::new(parse(xml, &AtomicBool::default()).unwrap().0);
        assert!(diagram.filter_size.is_some());
    }

    #[test]
    fn metadata_does_not_shrink_a_sharp_crop_and_coordinates_are_local() {
        let xml = r#"<svg xmlns="http://www.w3.org/2000/svg" width="22400" height="11600" content="opacity=70">
            <rect x="20000" y="10000" width="10" height="10" fill="red"/>
        </svg>"#;
        let (tree, _) = parse(xml, &AtomicBool::default()).unwrap();
        let diagram = Diagram::new(tree);
        assert!(diagram.filter_size.is_none());
        let render = diagram
            .render((100, 100), Some((20000., 10000., 20., 20.)))
            .unwrap();
        let pixels = render.as_bytes(0).unwrap();
        assert_eq!(&pixels[..4], &[0, 0, 255, 255]);
        assert_eq!(&pixels[pixels.len() - 4..], &[0; 4]);
    }
}
