use std::path::Path;

/// Pixels per SVG unit, so the review images are sharp enough to read glyph details.
const SCALE: f32 = 2.0;

pub fn render_svg_to_png(svg: &str, path: &Path) -> Result<(), String> {
    let options = resvg::usvg::Options::default();
    let resolvers = resvg::usvg::Resolvers::default();
    let tree =
        resvg::usvg::Tree::from_str(svg, &options, &resolvers).map_err(|e| format!("usvg: {e}"))?;
    let size = tree.size();
    let width = (size.width() * SCALE).ceil() as u32;
    let height = (size.height() * SCALE).ceil() as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)
        .ok_or_else(|| format!("pixmap {width}x{height}"))?;
    pixmap.fill(resvg::tiny_skia::Color::WHITE);
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(SCALE, SCALE),
        &mut pixmap.as_mut(),
    );
    let png = pixmap.encode_png().map_err(|e| format!("png: {e}"))?;
    std::fs::write(path, png).map_err(|e| format!("write {}: {e}", path.display()))
}
