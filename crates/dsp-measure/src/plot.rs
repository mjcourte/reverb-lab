//! Figures as pictures: enough SVG to look at a spectrum and a filter bank, and no more.
//!
//! SVG because it is text. A crate that writes a raster image is a dependency and a
//! decoder to trust, where this is a few hundred lines of markup that any browser opens
//! and any diff reads. Nothing here is a charting library and nothing here should grow
//! into one: two plots are wanted, a curve against log frequency and a heat map over time
//! and frequency, and both are drawn from the same axes.
//!
//! Colour is the one thing worth knowing. The ramp is sampled from viridis, which is
//! monotonic in lightness and reads the same to a colour-blind eye, so a cell's value
//! survives being printed or being seen by someone who cannot tell the hues apart. The
//! editor's own palette is Okabe-Ito and categorical, which is the wrong tool for a
//! quantity.

use std::fmt::Write as _;
use std::path::Path;

/// Where the plotting area sits inside the image, in pixels.
const MARGIN: (f32, f32, f32, f32) = (64.0, 20.0, 44.0, 56.0);

/// Lightness-monotonic anchors of viridis, dark to light.
const RAMP: [(u8, u8, u8); 5] = [
    (68, 1, 84),
    (59, 82, 139),
    (33, 145, 140),
    (94, 201, 98),
    (253, 231, 37),
];

/// One frequency axis, shared by every plot so two pictures of the same bank line up.
#[derive(Clone, Copy, Debug)]
pub struct Axes {
    pub width: f32,
    pub height: f32,
    pub span_hz: (f32, f32),
}

impl Axes {
    pub fn new(width: f32, height: f32, span_hz: (f32, f32)) -> Self {
        Self {
            width,
            height,
            span_hz,
        }
    }

    fn plot_w(&self) -> f32 {
        self.width - MARGIN.0 - MARGIN.1
    }

    fn plot_h(&self) -> f32 {
        self.height - MARGIN.2 - MARGIN.3
    }

    /// Where a frequency falls across the plot, logarithmically.
    pub fn x(&self, hz: f32) -> f32 {
        let (lo, hi) = self.span_hz;
        let t = (hz.max(1e-6) / lo).ln() / (hi / lo).ln();
        MARGIN.0 + t.clamp(0.0, 1.0) * self.plot_w()
    }

    /// Where a value falls up the plot, linearly between `range`.
    pub fn y(&self, v: f32, range: (f32, f32)) -> f32 {
        let t = (v - range.0) / (range.1 - range.0);
        MARGIN.2 + (1.0 - t.clamp(0.0, 1.0)) * self.plot_h()
    }
}

/// Linear interpolation along the viridis ramp, `t` in `0..1`, as `#rrggbb`.
pub fn heat(t: f32) -> String {
    let t = t.clamp(0.0, 1.0) * (RAMP.len() - 1) as f32;
    let i = (t as usize).min(RAMP.len() - 2);
    let f = t - i as f32;
    let (a, b) = (RAMP[i], RAMP[i + 1]);
    let mix = |p: u8, q: u8| (p as f32 + (q as f32 - p as f32) * f) as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        mix(a.0, b.0),
        mix(a.1, b.1),
        mix(a.2, b.2)
    )
}

/// An SVG being built up, with the axes it is drawn against.
pub struct Plot {
    axes: Axes,
    body: String,
    title: String,
}

impl Plot {
    pub fn new(axes: Axes, title: &str) -> Self {
        Self {
            axes,
            body: String::new(),
            title: title.into(),
        }
    }

    pub fn axes(&self) -> Axes {
        self.axes
    }

    /// The frame, the decade gridlines and the labels on both axes.
    pub fn frame(&mut self, y_range: (f32, f32), y_label: &str, y_ticks: &[f32]) -> &mut Self {
        let (a, w, h) = (self.axes, self.axes.plot_w(), self.axes.plot_h());
        let _ = write!(
            self.body,
            r##"<rect x="{:.1}" y="{:.1}" width="{w:.1}" height="{h:.1}" fill="#101014" stroke="#3a3a44"/>"##,
            MARGIN.0, MARGIN.2
        );
        for &hz in &[
            20.0f32, 50.0, 100.0, 200.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0, 20_000.0,
        ] {
            if hz < a.span_hz.0 || hz > a.span_hz.1 {
                continue;
            }
            let x = a.x(hz);
            let name = if hz >= 1_000.0 {
                format!("{:.0}k", hz / 1_000.0)
            } else {
                format!("{hz:.0}")
            };
            let _ = write!(
                self.body,
                r##"<line x1="{x:.1}" y1="{:.1}" x2="{x:.1}" y2="{:.1}" stroke="#2a2a33"/>"##,
                MARGIN.2,
                MARGIN.2 + h
            );
            let _ = write!(
                self.body,
                r##"<text x="{x:.1}" y="{:.1}" fill="#9a9aa6" font-size="11" text-anchor="middle">{name}</text>"##,
                MARGIN.2 + h + 16.0
            );
        }
        for &v in y_ticks {
            let y = a.y(v, y_range);
            let _ = write!(
                self.body,
                r##"<line x1="{:.1}" y1="{y:.1}" x2="{:.1}" y2="{y:.1}" stroke="#2a2a33"/>"##,
                MARGIN.0,
                MARGIN.0 + w
            );
            let _ = write!(
                self.body,
                r##"<text x="{:.1}" y="{:.1}" fill="#9a9aa6" font-size="11" text-anchor="end">{v:.0}</text>"##,
                MARGIN.0 - 8.0,
                y + 4.0
            );
        }
        let _ = write!(
            self.body,
            r##"<text x="{:.1}" y="14" fill="#e6e6ee" font-size="13">{}</text>"##,
            MARGIN.0, self.title
        );
        let _ = write!(
            self.body,
            r##"<text x="14" y="{:.1}" fill="#9a9aa6" font-size="11" transform="rotate(-90 14 {:.1})" text-anchor="middle">{y_label}</text>"##,
            MARGIN.2 + h * 0.5,
            MARGIN.2 + h * 0.5
        );
        let _ = write!(
            self.body,
            r##"<text x="{:.1}" y="{:.1}" fill="#9a9aa6" font-size="11" text-anchor="middle">frequency, Hz</text>"##,
            MARGIN.0 + w * 0.5,
            self.axes.height - 8.0
        );
        self
    }

    /// A curve through points given as (hertz, value).
    pub fn curve(&mut self, points: &[(f32, f32)], y_range: (f32, f32), colour: &str) -> &mut Self {
        if points.is_empty() {
            return self;
        }
        let mut d = String::new();
        for (i, &(hz, v)) in points.iter().enumerate() {
            let _ = write!(
                d,
                "{}{:.1} {:.1}",
                if i == 0 { "M" } else { " L" },
                self.axes.x(hz),
                self.axes.y(v, y_range)
            );
        }
        let _ = write!(
            self.body,
            r##"<path d="{d}" fill="none" stroke="{colour}" stroke-width="1.6"/>"##
        );
        self
    }

    /// A vertical mark at one frequency, for a bin centre or a band edge.
    pub fn tick(&mut self, hz: f32, from: f32, to: f32, colour: &str, width: f32) -> &mut Self {
        let x = self.axes.x(hz);
        let _ = write!(
            self.body,
            r##"<line x1="{x:.1}" y1="{from:.1}" x2="{x:.1}" y2="{to:.1}" stroke="{colour}" stroke-width="{width}"/>"##
        );
        self
    }

    /// One cell of a heat map, spanning `hz` to `to_hz` and `y` to `y + h` pixels.
    pub fn cell(&mut self, hz: (f32, f32), y: f32, h: f32, t: f32) -> &mut Self {
        let (x0, x1) = (self.axes.x(hz.0), self.axes.x(hz.1));
        let _ = write!(
            self.body,
            r##"<rect x="{x0:.1}" y="{y:.1}" width="{:.1}" height="{h:.2}" fill="{}"/>"##,
            (x1 - x0).max(0.6),
            heat(t)
        );
        self
    }

    /// A labelled mark on the left edge, for an axis whose unit is not frequency.
    pub fn left_tick(&mut self, y: f32, text: &str) -> &mut Self {
        let _ = write!(
            self.body,
            r##"<line x1="{:.1}" y1="{y:.1}" x2="{:.1}" y2="{y:.1}" stroke="#4a4a56"/>"##,
            MARGIN.0 - 5.0,
            MARGIN.0
        );
        let _ = write!(
            self.body,
            r##"<text x="{:.1}" y="{:.1}" fill="#9a9aa6" font-size="11" text-anchor="end">{text}</text>"##,
            MARGIN.0 - 8.0,
            y + 4.0
        );
        self
    }

    /// A free line of text at a pixel position, for a legend or a figure.
    pub fn label(&mut self, at: (f32, f32), text: &str, colour: &str) -> &mut Self {
        let _ = write!(
            self.body,
            r##"<text x="{:.1}" y="{:.1}" fill="{colour}" font-size="11">{text}</text>"##,
            at.0, at.1
        );
        self
    }

    pub fn write(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{:.0}" height="{:.0}" viewBox="0 0 {:.0} {:.0}" font-family="ui-sans-serif, system-ui, sans-serif"><rect x="0" y="0" width="{:.0}" height="{:.0}" fill="#17171c"/>{}</svg>"##,
            self.axes.width,
            self.axes.height,
            self.axes.width,
            self.axes.height,
            self.axes.width,
            self.axes.height,
            self.body
        );
        std::fs::write(path, svg)
    }
}

/// The top of the plotting area, in pixels. A heat map lays its rows out from here.
pub fn plot_top() -> f32 {
    MARGIN.2
}

/// The height of the plotting area for these axes, in pixels.
pub fn plot_height(axes: &Axes) -> f32 {
    axes.plot_h()
}
