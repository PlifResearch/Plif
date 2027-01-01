use crossterm::style::Color;

use crate::text::Style;

const fn gray(value: u8) -> Color {
    Color::Rgb {
        r: value,
        g: value,
        b: value,
    }
}

pub(crate) fn canvas() -> Style {
    Style::bg(gray(16)).patch(Style::fg(gray(226)))
}

pub(crate) fn panel() -> Style {
    Style::bg(gray(27)).patch(Style::fg(gray(239)))
}

pub(crate) fn active() -> Style {
    Style::bg(gray(48))
}

pub(crate) fn accent() -> Style {
    Style::fg(gray(245))
}

pub(crate) fn muted() -> Style {
    Style::fg(gray(158))
}

pub(crate) fn success() -> Style {
    Style::fg(gray(179))
}

pub(crate) fn failure() -> Style {
    Style::fg(Color::Rgb {
        r: 248,
        g: 148,
        b: 145,
    })
}

pub(crate) fn warning() -> Style {
    Style::fg(Color::Rgb {
        r: 227,
        g: 193,
        b: 135,
    })
}

pub(crate) fn code() -> Style {
    Style::fg(gray(240)).patch(Style::bg(gray(42)))
}

pub(crate) fn code_block() -> Style {
    Style::fg(gray(199))
}

pub(crate) fn border() -> Style {
    Style::fg(gray(83))
}

pub(crate) fn selection() -> Style {
    Style::bg(gray(81)).patch(Style::fg(gray(255)))
}

pub(crate) fn pulse(step: usize) -> Style {
    const LEVELS: [u8; 6] = [110, 136, 165, 194, 221, 245];
    let peak = LEVELS.len() - 1;
    let position = step % (2 * peak);
    Style::fg(gray(LEVELS[position.min(2 * peak - position)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyday_surfaces_are_neutral_and_alerts_remain_distinct() {
        for style in [
            canvas(),
            panel(),
            active(),
            accent(),
            muted(),
            success(),
            code(),
            code_block(),
            border(),
            selection(),
            pulse(2),
        ] {
            for color in [style.fg, style.bg].into_iter().flatten() {
                assert!(matches!(color, Color::Rgb { r, g, b } if r == g && g == b));
            }
        }
        assert_ne!(failure(), warning());
        assert_ne!(panel().bg, active().bg);
        assert_ne!(selection().bg, active().bg);
    }
}
