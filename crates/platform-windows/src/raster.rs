//! Рисование плашки без GDI: сглаженный скруглённый прямоугольник и наложение текста.
//! Окну со слоем нужны пиксели с прозрачностью; GDI не умеет сглаженные края и прозрачность
//! одновременно, поэтому форма считается здесь, а GDI рисует только маску букв.
//! Модуль без вызовов ОС: проверяется на любой машине.

/// Цвет в виде (R, G, B).
pub type Rgb = (u8, u8, u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub fill: Rgb,
    pub border: Rgb,
    pub text: Rgb,
}

/// Обычный вид: спокойный тёмный фон, светлые буквы.
pub const NORMAL: Palette = Palette {
    fill: (38, 42, 49),
    border: (84, 91, 103),
    text: (242, 244, 248),
};

/// Автоматика на паузе или раскладка неизвестна: тусклее.
pub const DIMMED: Palette = Palette {
    fill: (88, 94, 104),
    border: (122, 128, 138),
    text: (214, 218, 225),
};

/// Покрытие пикселя скруглённым прямоугольником `w`×`h` с радиусом `r`, сдвинутым внутрь на
/// `inset`: от 0.0 (снаружи) до 1.0 (внутри), по краю — доля пикселя.
pub fn coverage(x: u32, y: u32, w: u32, h: u32, r: f32, inset: f32) -> f32 {
    let (w, h) = (w as f32, h as f32);
    let half = (w / 2.0 - inset, h / 2.0 - inset);
    let radius = (r - inset).clamp(0.0, half.0.min(half.1));
    let p = (x as f32 + 0.5 - w / 2.0, y as f32 + 0.5 - h / 2.0);
    let q = (p.0.abs() - (half.0 - radius), p.1.abs() - (half.1 - radius));
    let outside = (q.0.max(0.0).powi(2) + q.1.max(0.0).powi(2)).sqrt();
    let inside = q.0.max(q.1).min(0.0);
    let distance = outside + inside - radius;
    (0.5 - distance).clamp(0.0, 1.0)
}

fn lerp(a: u8, b: u8, t: f32) -> f32 {
    a as f32 + (b as f32 - a as f32) * t
}

/// Собрать картинку BGRA с предумноженной прозрачностью (так хочет UpdateLayeredWindow).
/// `text_mask` — по байту на пиксель, 0…255 (долю букв); длина `w*h`.
pub fn render(w: u32, h: u32, radius: f32, palette: Palette, text_mask: &[u8]) -> Vec<u8> {
    assert_eq!(
        text_mask.len(),
        (w * h) as usize,
        "маска не по размеру плашки"
    );
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let outer = coverage(x, y, w, h, radius, 0.0);
            if outer <= 0.0 {
                continue;
            }
            let inner = coverage(x, y, w, h, radius, 1.0);
            let t = text_mask[i] as f32 / 255.0;
            // Заливка поверх рамки, буквы поверх заливки.
            let channel = |f: u8, b: u8, tx: u8| {
                let fill = lerp(f, tx, t);
                let colour = lerp_f(b as f32, fill, inner);
                colour * outer
            };
            let o = i * 4;
            out[o] = channel(palette.fill.2, palette.border.2, palette.text.2).round() as u8;
            out[o + 1] = channel(palette.fill.1, palette.border.1, palette.text.1).round() as u8;
            out[o + 2] = channel(palette.fill.0, palette.border.0, palette.text.0).round() as u8;
            out[o + 3] = (outer * 255.0).round() as u8;
        }
    }
    out
}

fn lerp_f(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn center_is_inside_and_far_corner_is_outside() {
        assert_eq!(coverage(17, 11, 34, 22, 6.0, 0.0), 1.0);
        assert_eq!(coverage(0, 0, 34, 22, 6.0, 0.0), 0.0);
        assert_eq!(coverage(33, 21, 34, 22, 6.0, 0.0), 0.0);
    }

    #[test]
    fn straight_edges_are_fully_covered_up_to_the_border() {
        assert_eq!(coverage(17, 0, 34, 22, 6.0, 0.0), 1.0);
        assert_eq!(coverage(0, 11, 34, 22, 6.0, 0.0), 1.0);
        // С отступом в 1 пиксель крайняя строка уже не внутри.
        assert!(coverage(17, 0, 34, 22, 6.0, 1.0) < 0.01);
    }

    #[test]
    fn shape_is_symmetric() {
        for (x, y) in [(1, 1), (2, 0), (0, 3), (5, 4)] {
            let a = coverage(x, y, 34, 22, 6.0, 0.0);
            assert_eq!(a, coverage(33 - x, y, 34, 22, 6.0, 0.0));
            assert_eq!(a, coverage(x, 21 - y, 34, 22, 6.0, 0.0));
        }
    }

    #[test]
    fn corner_pixels_are_partially_covered_for_smooth_edges() {
        let partial = (0..22)
            .flat_map(|y| (0..34).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let c = coverage(x, y, 34, 22, 8.0, 0.0);
                c > 0.05 && c < 0.95
            })
            .count();
        assert!(
            partial >= 8,
            "ожидалось сглаживание по краю, нашлось {partial} пикселей"
        );
    }

    #[test]
    fn render_is_premultiplied_and_text_shows_through() {
        let (w, h) = (34u32, 22u32);
        let mut mask = vec![0u8; (w * h) as usize];
        mask[(11 * w + 17) as usize] = 255;
        let img = render(w, h, 6.0, NORMAL, &mask);
        let px = |x: u32, y: u32| {
            let o = ((y * w + x) * 4) as usize;
            (img[o + 2], img[o + 1], img[o], img[o + 3])
        };
        assert_eq!(px(0, 0).3, 0, "угол прозрачен");
        assert_eq!(px(8, 11), (38, 42, 49, 255), "заливка");
        assert_eq!(px(17, 11), (242, 244, 248, 255), "буква");
        let border = px(17, 0);
        assert_eq!(border.3, 255);
        assert!(border.0 > 60, "край — рамка светлее заливки: {border:?}");
        for chunk in img.as_chunks::<4>().0 {
            assert!(chunk[0] <= chunk[3] && chunk[1] <= chunk[3] && chunk[2] <= chunk[3]);
        }
    }

    #[test]
    #[should_panic(expected = "маска не по размеру")]
    fn wrong_mask_size_is_a_bug() {
        render(10, 10, 3.0, NORMAL, &[0; 5]);
    }
}
