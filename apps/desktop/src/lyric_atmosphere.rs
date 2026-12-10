use gpui::{
    Bounds, BoxShadow, Corners, Hsla, IntoElement, Styled, canvas, fill, linear_color_stop,
    linear_gradient, point, px, rgb, size,
};

pub(super) fn background(tint: Hsla, dark: bool) -> impl IntoElement {
    let light = Hsla::from(rgb(if dark { 0x9aabcb } else { 0xfff3e4 }));
    let intensity = if dark { 0.23 } else { 0.58 };

    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            window.paint_quad(fill(
                bounds,
                linear_gradient(
                    120.,
                    linear_color_stop(tint.opacity(0.52), 0.),
                    linear_color_stop(tint.opacity(0.), 0.88),
                ),
            ));

            let width = bounds.size.width;
            let height = bounds.size.height;
            let glow = Bounds::new(
                bounds.origin + point(width * 0.45, height * 0.06),
                size(width * 0.57, height * 0.50),
            );
            window.paint_shadows(
                glow,
                Corners::all(glow.size.width.min(glow.size.height) * 0.50),
                &[BoxShadow {
                    color: light.opacity(intensity),
                    offset: point(px(0.), px(0.)),
                    blur_radius: height * 0.60,
                    spread_radius: px(0.),
                }],
            );
        },
    )
    .absolute()
    .inset_0()
}
