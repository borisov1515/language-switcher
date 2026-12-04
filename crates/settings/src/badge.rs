//! Плашка раскладки у указателя мыши (FR-20, ADR-015): что показывать и где.
//!
//! Здесь только вычисления без вызовов ОС: какая подпись, в каком месте экрана и размера окна,
//! как часто опрашивать мышь. Окно рисует платформенный слой.

use crate::layouts::label_for;

/// Прямоугольник в физических пикселях виртуального экрана (лево и верх включены, право и низ — нет).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    /// Квадрат расстояния от точки до прямоугольника (0 внутри).
    fn distance_sq(&self, x: i32, y: i32) -> i64 {
        let dx = (self.left - x).max(0).max(x - (self.right - 1)) as i64;
        let dy = (self.top - y).max(0).max(y - (self.bottom - 1)) as i64;
        dx * dx + dy * dy
    }
}

/// Монитор: его область на виртуальном экране и масштаб (96 — 100 %).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Monitor {
    pub rect: Rect,
    pub dpi: u32,
}

/// Размеры плашки в независимых от масштаба пикселях (DIP, 96 на дюйм).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BadgeStyle {
    pub width: f32,
    pub height: f32,
    /// Смещение от точки указателя вправо и вниз.
    pub offset_x: f32,
    pub offset_y: f32,
}

impl Default for BadgeStyle {
    fn default() -> Self {
        BadgeStyle {
            width: 34.0,
            height: 22.0,
            offset_x: 16.0,
            offset_y: 22.0,
        }
    }
}

/// Где и какого размера окно плашки.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// Номер монитора, на котором указатель.
    pub monitor: usize,
    pub dpi: u32,
}

fn scale(dip: f32, dpi: u32) -> i32 {
    ((dip * dpi as f32 / 96.0).round() as i32).max(1)
}

/// Монитор, на котором указатель; если указатель в щели между мониторами — ближайший.
pub fn monitor_at(monitors: &[Monitor], x: i32, y: i32) -> Option<usize> {
    monitors
        .iter()
        .position(|m| m.rect.contains(x, y))
        .or_else(|| {
            monitors
                .iter()
                .enumerate()
                .min_by_key(|(_, m)| m.rect.distance_sq(x, y))
                .map(|(i, _)| i)
        })
}

/// Рассчитать окно плашки. Плашка стоит справа-снизу от указателя и целиком остаётся на том
/// мониторе, где указатель: у правого края уходит влево от указателя, у нижнего — вверх.
/// Размер берётся по масштабу этого монитора, поэтому на мониторах с разным масштабом плашка
/// выглядит одинаково.
pub fn place(cursor: (i32, i32), monitors: &[Monitor], style: BadgeStyle) -> Option<Placement> {
    let index = monitor_at(monitors, cursor.0, cursor.1)?;
    let m = monitors[index];
    let (w, h) = (scale(style.width, m.dpi), scale(style.height, m.dpi));
    let (ox, oy) = (scale(style.offset_x, m.dpi), scale(style.offset_y, m.dpi));
    let mut x = cursor.0 + ox;
    let mut y = cursor.1 + oy;
    if x + w > m.rect.right {
        x = cursor.0 - ox - w + scale(8.0, m.dpi);
    }
    if y + h > m.rect.bottom {
        y = cursor.1 - h - scale(6.0, m.dpi);
    }
    // Монитор меньше плашки или указатель у самого угла: не выходить за край ни при каких условиях.
    x = x.clamp(m.rect.left, (m.rect.right - w).max(m.rect.left));
    y = y.clamp(m.rect.top, (m.rect.bottom - h).max(m.rect.top));
    Some(Placement {
        x,
        y,
        width: w,
        height: h,
        monitor: index,
        dpi: m.dpi,
    })
}

/// Что нарисовать на плашке.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BadgeContent {
    /// Плашка скрыта настройкой.
    Hidden,
    /// Подпись раскладки; `dimmed` — автоматика на паузе.
    Layout { label: String, dimmed: bool },
    /// Раскладка неизвестна или окно повышенное (ADR-018): «—».
    Unavailable,
}

/// Раскладка окна в фокусе.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveLayout {
    pub lang: String,
    /// Окно запущено с правами администратора: программа не может в него вводить.
    pub elevated: bool,
}

pub fn content(hide: bool, paused: bool, active: Option<&ActiveLayout>) -> BadgeContent {
    if hide {
        return BadgeContent::Hidden;
    }
    match active {
        Some(a) if !a.elevated => BadgeContent::Layout {
            label: label_for(&a.lang),
            dimmed: paused,
        },
        _ => BadgeContent::Unavailable,
    }
}

/// Запоминает показанное, чтобы окно перерисовывалось только при настоящем изменении
/// (плашка не мигает).
#[derive(Debug, Default)]
pub struct BadgeState {
    shown: Option<BadgeContent>,
}

impl BadgeState {
    /// `true`, если содержимое изменилось и окно надо перерисовать.
    pub fn set(&mut self, next: BadgeContent) -> bool {
        if self.shown.as_ref() == Some(&next) {
            return false;
        }
        self.shown = Some(next);
        true
    }

    pub fn shown(&self) -> Option<&BadgeContent> {
        self.shown.as_ref()
    }
}

/// Через сколько мс снова смотреть на указатель: часто, пока мышь движется, редко в покое.
pub fn poll_interval_ms(idle_ms: u64, hidden: bool) -> u32 {
    if hidden {
        250
    } else if idle_ms < 400 {
        16
    } else if idle_ms < 3000 {
        50
    } else {
        100
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(l: i32, t: i32, r: i32, b: i32, dpi: u32) -> Monitor {
        Monitor {
            rect: Rect {
                left: l,
                top: t,
                right: r,
                bottom: b,
            },
            dpi,
        }
    }

    /// Четыре монитора владельца: разный масштаб, один слева от главного (отрицательные координаты),
    /// один выше, один правее и ниже.
    fn four() -> Vec<Monitor> {
        vec![
            mon(0, 0, 2560, 1440, 120),      // главный, 125 %
            mon(-1920, 0, 0, 1080, 96),      // слева, 100 %
            mon(0, -1080, 1920, 0, 96),      // сверху, 100 %
            mon(2560, 200, 6400, 2360, 192), // справа, 200 %
        ]
    }

    #[test]
    fn size_follows_the_monitor_scale() {
        let ms = four();
        let a = place((500, 500), &ms, BadgeStyle::default()).unwrap();
        let b = place((-500, 500), &ms, BadgeStyle::default()).unwrap();
        let c = place((3000, 500), &ms, BadgeStyle::default()).unwrap();
        assert_eq!((a.monitor, a.width, a.height), (0, 43, 28));
        assert_eq!((b.monitor, b.width, b.height), (1, 34, 22));
        assert_eq!((c.monitor, c.width, c.height), (3, 68, 44));
    }

    #[test]
    fn default_position_is_right_and_below_the_pointer() {
        let p = place((500, 500), &four(), BadgeStyle::default()).unwrap();
        assert_eq!((p.x, p.y), (500 + 20, 500 + 28));
    }

    #[test]
    fn flips_left_and_up_at_monitor_edges() {
        let ms = four();
        let right = place((2555, 500), &ms, BadgeStyle::default()).unwrap();
        assert!(right.x + right.width <= 2560 && right.x < 2555, "{right:?}");
        let bottom = place((500, 1435), &ms, BadgeStyle::default()).unwrap();
        assert!(
            bottom.y + bottom.height <= 1440 && bottom.y < 1435,
            "{bottom:?}"
        );
        let corner = place((2559, 1439), &ms, BadgeStyle::default()).unwrap();
        assert!(corner.x + corner.width <= 2560 && corner.y + corner.height <= 1440);
    }

    #[test]
    fn stays_on_the_pointer_monitor_for_every_pixel_near_borders() {
        let ms = four();
        for &(cx, cy) in &[
            (-1, 500),
            (0, 500),
            (1919, 100),
            (2559, 800),
            (2560, 800),
            (2561, 800),
        ] {
            let p = place((cx, cy), &ms, BadgeStyle::default()).unwrap();
            let r = ms[p.monitor].rect;
            assert!(
                p.x >= r.left
                    && p.y >= r.top
                    && p.x + p.width <= r.right
                    && p.y + p.height <= r.bottom,
                "({cx},{cy}) -> {p:?}"
            );
        }
    }

    #[test]
    fn pointer_in_a_gap_picks_the_nearest_monitor() {
        // Главный 0..1000, второй 1100..2000: щель 1000..1100.
        let ms = vec![mon(0, 0, 1000, 800, 96), mon(1100, 0, 2000, 800, 96)];
        assert_eq!(monitor_at(&ms, 1030, 400), Some(0));
        assert_eq!(monitor_at(&ms, 1070, 400), Some(1));
        assert_eq!(monitor_at(&ms, 1000, 900), Some(0), "ниже всех мониторов");
        assert_eq!(monitor_at(&[], 0, 0), None);
        assert!(place((0, 0), &[], BadgeStyle::default()).is_none());
    }

    #[test]
    fn tiny_monitor_never_pushes_the_badge_outside() {
        let ms = vec![mon(0, 0, 20, 10, 96)];
        let p = place((5, 5), &ms, BadgeStyle::default()).unwrap();
        assert_eq!((p.x, p.y), (0, 0));
    }

    fn lay(lang: &str, elevated: bool) -> ActiveLayout {
        ActiveLayout {
            lang: lang.into(),
            elevated,
        }
    }

    #[test]
    fn content_rules() {
        let ru = lay("ru", false);
        assert_eq!(content(true, false, Some(&ru)), BadgeContent::Hidden);
        assert_eq!(
            content(false, false, Some(&ru)),
            BadgeContent::Layout {
                label: "RU".into(),
                dimmed: false
            }
        );
        assert_eq!(
            content(false, true, Some(&lay("uk", false))),
            BadgeContent::Layout {
                label: "UA".into(),
                dimmed: true
            }
        );
        assert_eq!(
            content(false, false, Some(&lay("ru", true))),
            BadgeContent::Unavailable
        );
        assert_eq!(content(false, false, None), BadgeContent::Unavailable);
    }

    #[test]
    fn redraws_only_on_real_change() {
        let mut s = BadgeState::default();
        let ru = BadgeContent::Layout {
            label: "RU".into(),
            dimmed: false,
        };
        assert!(s.set(ru.clone()));
        for _ in 0..100 {
            assert!(
                !s.set(ru.clone()),
                "одинаковое значение не должно перерисовываться"
            );
        }
        assert!(s.set(BadgeContent::Layout {
            label: "EN".into(),
            dimmed: false
        }));
    }

    #[test]
    fn polling_is_fast_only_while_the_mouse_moves() {
        assert_eq!(poll_interval_ms(0, false), 16);
        assert_eq!(poll_interval_ms(1000, false), 50);
        assert_eq!(poll_interval_ms(60_000, false), 100);
        assert_eq!(poll_interval_ms(0, true), 250);
    }
}
