use gpui::{canvas, point, prelude::*, px, Bounds, PathBuilder, Pixels, Rgba};

/// Builds a continuous-corner (Apple / Figma squircle) path for the given bounds.
/// Uses cubic bezier shoulder transitions so curvature blends smoothly into straight edges.
/// Note: GPUI's `cubic_bezier_to` takes `(to, control_a, control_b)`.
fn build_squircle_path(
    mut builder: PathBuilder,
    bounds: Bounds<Pixels>,
    radius: f32,
    inset: f32,
) -> PathBuilder {
    let x0: f32 = bounds.origin.x.into();
    let y0: f32 = bounds.origin.y.into();
    let w0: f32 = bounds.size.width.into();
    let h0: f32 = bounds.size.height.into();

    let x = x0 + inset;
    let y = y0 + inset;
    let w = (w0 - inset * 2.0).max(0.0);
    let h = (h0 - inset * 2.0).max(0.0);
    if w <= 1.0 || h <= 1.0 {
        return builder;
    }

    let r = radius.max(0.0).min(w.min(h) * 0.5);
    if r <= 0.5 {
        builder.move_to(point(px(x), px(y)));
        builder.line_to(point(px(x + w), px(y)));
        builder.line_to(point(px(x + w), px(y + h)));
        builder.line_to(point(px(x), px(y + h)));
        builder.close();
        return builder;
    }

    // Superellipse-like continuous corner reach (smoothness ≈ 0.6)
    let p = (r * 1.45).min(w * 0.5).min(h * 0.5);
    let k = r * 0.55;

    // Start on top edge after top-left corner
    builder.move_to(point(px(x + p), px(y)));

    // Top edge -> top-right continuous corner
    builder.line_to(point(px(x + w - p), px(y)));
    builder.cubic_bezier_to(
        point(px(x + w), px(y + p)),
        point(px(x + w - k), px(y)),
        point(px(x + w), px(y + k)),
    );

    // Right edge -> bottom-right continuous corner
    builder.line_to(point(px(x + w), px(y + h - p)));
    builder.cubic_bezier_to(
        point(px(x + w - p), px(y + h)),
        point(px(x + w), px(y + h - k)),
        point(px(x + w - k), px(y + h)),
    );

    // Bottom edge -> bottom-left continuous corner
    builder.line_to(point(px(x + p), px(y + h)));
    builder.cubic_bezier_to(
        point(px(x), px(y + h - p)),
        point(px(x + k), px(y + h)),
        point(px(x), px(y + h - k)),
    );

    // Left edge -> top-left continuous corner
    builder.line_to(point(px(x), px(y + p)));
    builder.cubic_bezier_to(
        point(px(x + p), px(y)),
        point(px(x), px(y + k)),
        point(px(x + k), px(y)),
    );

    builder.close();
    builder
}

/// Absolute background overlay rendering a continuous rounded fill and optional 1px border.
/// Place inside a `.relative()` container with no native `.bg()` / `.border_1()`.
pub fn squircle_layer(
    radius_px: f32,
    fill_color: Rgba,
    border_color: Option<Rgba>,
    border_width: f32,
) -> impl IntoElement {
    canvas(
        move |_bounds, _window, _cx| (),
        move |bounds, _, window, _cx| {
            let fill_builder = build_squircle_path(PathBuilder::fill(), bounds, radius_px, 0.0);
            if let Ok(path) = fill_builder.build() {
                window.paint_path(path, fill_color);
            }
            if let Some(bc) = border_color {
                let inset = border_width * 0.5;
                let stroke_builder = build_squircle_path(
                    PathBuilder::stroke(px(border_width)),
                    bounds,
                    radius_px,
                    inset,
                );
                if let Ok(path) = stroke_builder.build() {
                    window.paint_path(path, bc);
                }
            }
        },
    )
    .absolute()
    .inset_0()
}
