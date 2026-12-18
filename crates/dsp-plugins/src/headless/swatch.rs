//! Every state of one widget, side by side, belonging to no plugin.

use super::lab::frame_with;
use crate::raster;

/// Which page of widgets to draw.
///
/// A page rather than one growing picture: the sketches are each asking a question of
/// their own, and a 4x6 grid drawn twice does not share a window with a run of pills.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SwatchPage {
    /// The shared widgets, in each state they have.
    Widgets,
    /// Four dials in one knob cell. `widgets/knob.rs`.
    Quad,
    /// A grid that names each axis on its own edge. `editor/layout.rs`.
    Grid,
    /// The delay line as a picture, at the worst case the suite holds. `editor/diagram.rs`.
    Diagram,
}

impl SwatchPage {
    /// The page a name on the command line asks for.
    pub fn parse(arg: &str) -> Option<Self> {
        match arg {
            "swatch" => Some(SwatchPage::Widgets),
            "swatch:quad" => Some(SwatchPage::Quad),
            "swatch:grid" => Some(SwatchPage::Grid),
            "swatch:diagram" => Some(SwatchPage::Diagram),
            _ => None,
        }
    }

    /// What the file is called, under `target/render/swatches`.
    ///
    /// A folder rather than a prefix on each name, so a page added later is a file in a
    /// place that already exists.
    pub fn label(self) -> &'static str {
        match self {
            SwatchPage::Widgets => "widgets",
            SwatchPage::Quad => "quad",
            SwatchPage::Grid => "grid",
            SwatchPage::Diagram => "diagram",
        }
    }

    /// The size the page was drawn for, which is still only a default.
    pub fn default_size(self) -> (u32, u32) {
        match self {
            SwatchPage::Widgets => (520, 1150),
            SwatchPage::Quad => (520, 760),
            SwatchPage::Grid => (880, 940),
            SwatchPage::Diagram => (1060, 1450),
        }
    }
}

/// One page of widgets, as a PNG.
///
/// `cargo xtask render swatch`, and `swatch:quad`, `swatch:grid` or `swatch:diagram` for the
/// sketches. A
/// control whose appearance depends on another control's value cannot be judged from a
/// panel render, which shows one state per picture, and a panel costs a rebuild of the
/// front end that holds it. This draws the states together and belongs to no plugin, so
/// placing a switch inside a knob is a loop of seconds rather than minutes, which is the
/// argument `cargo xtask render` already makes for panels.
///
/// Add a row here when a shared widget grows a state worth looking at. Nothing reads this
/// but the eye, so it has no test beyond compiling.
pub fn render_swatch_png(
    page: SwatchPage,
    size: (u32, u32),
) -> Result<(u32, u32, Vec<u8>), String> {
    let (width, height) = size;
    let (ctx, output, _) = frame_with((width as f32, height as f32), |ui, setter| {
        // The same palette the panels are drawn under, which `chrome` installs and this
        // does not go through. Without it the swatch shows egui's stock accent beside the
        // editor's and the two are not the same blue.
        *ui.visuals_mut() = crate::editor::visuals();
        ui.vertical(|ui| match page {
            SwatchPage::Widgets => widgets(ui, setter),
            SwatchPage::Quad => quads(ui, setter),
            SwatchPage::Grid => grids(ui, setter),
            SwatchPage::Diagram => diagrams(ui),
        });
    });

    let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
    let rgba = raster::rasterise(width, height, &primitives, &output.textures_delta);
    let mut textures = output.textures_delta;
    textures.clear();
    raster::encode_png(width, height, &rgba)
        .map(|png| (width, height, png))
        .map_err(|e| e.to_string())
}

/// The shared widgets, in each state they have.
fn widgets(ui: &mut egui::Ui, setter: &nice_plug::prelude::ParamSetter) {
    use crate::editor::{
        choice_row, knob, knob_switched, knobs, meter, meter_pair, section, steps, tinted, toggle,
        Detector, MeterOrigin, Tint,
    };
    use crate::meters::{BALANCE_RANGE_DB, GR_FLOOR_DB, METER_CEILING_DB, METER_FLOOR_DB};
    use nice_plug::params::InternalParamMut;

    let free = crate::front::phaser::PhaserParams::default();
    let synced = crate::front::phaser::PhaserParams::default();
    // SAFETY: there is no host here and nothing is listening, which is the whole of what
    // the unsafety is about, a parameter moved without telling one.
    unsafe {
        synced.sync._internal_set_plain_value(true);
    }

    section(ui, "knob_switched — off, on", None, |ui| {
        knobs(ui, |ui| {
            knob_switched(ui, "Rate", &free.rate, &free.rate_div, &free.sync, setter);
            knob_switched(
                ui,
                "Rate",
                &synced.rate,
                &synced.rate_div,
                &synced.sync,
                setter,
            );
        });
    });
    section(ui, "knob — the same cell without one", None, |ui| {
        knobs(ui, |ui| {
            knob(ui, "Rate", &free.rate, setter);
            knob(ui, "Centre", &free.centre, setter);
        });
    });
    // Either side of zero and on it, where the arc has no length and the tick is what says
    // the dial is signed.
    let skews = [-1.0, -0.4, 0.0, 0.6].map(|at| {
        let p = crate::front::phaser::PhaserParams::default();
        // SAFETY: as above.
        unsafe {
            p.skew._internal_set_plain_value(at);
        }
        p
    });
    section(
        ui,
        "knob — a signed range, either side of zero",
        None,
        |ui| {
            knobs(ui, |ui| {
                for p in &skews {
                    knob(ui, "Skew", &p.skew, setter);
                }
            });
        },
    );
    // Every pill set side by side, because one routine paints all of them and
    // the gap between two pills is the thing that has to look the same here,
    // in a wrapped set of names and in a run of counts.
    section(
        ui,
        "pills — a count, a switch, a set of names",
        None,
        |ui| {
            steps(ui, "Notches", &free.notches, setter);
            choice_row(ui, "Div", &free.rate_div, setter);
            toggle(ui, "Sync", &free.sync, setter);
        },
    );
    // The three bars together, because they differ only in where the fill grows
    // from and that is the whole of what a reader has to tell apart. The balance
    // appears four times: with nothing measured, over, under, and past the end of
    // its own scale, which are the four states it has.
    section(
        ui,
        "meter — a level, a reduction, a difference",
        None,
        |ui| {
            knobs(ui, |ui| {
                meter(
                    ui,
                    "Out",
                    -8.0,
                    (METER_FLOOR_DB, METER_CEILING_DB),
                    MeterOrigin::Bottom,
                );
                meter(ui, "Reduction", -6.0, (-24.0, 0.0), MeterOrigin::Top);
                let window = (-BALANCE_RANGE_DB, BALANCE_RANGE_DB);
                meter(ui, "Balance", f32::NAN, window, MeterOrigin::Centre);
                meter(ui, "Balance", 3.5, window, MeterOrigin::Centre);
                meter(ui, "Balance", -7.2, window, MeterOrigin::Centre);
                meter(ui, "Balance", 40.0, window, MeterOrigin::Centre);
            });
        },
    );
    // A detector's two readings in one cell, in the three states that differ: nothing
    // heard, a key under the threshold with nothing taken off, and a key over it being
    // reduced. The threshold is the same in all three, so what moves between them is the
    // key against a fixed tick, which is how the pair is actually read.
    section(
        ui,
        "meter_pair — a key, a threshold, a reduction",
        None,
        |ui| {
            let key = (METER_FLOOR_DB, METER_CEILING_DB);
            knobs(ui, |ui| {
                meter_pair(
                    ui,
                    &Detector {
                        label: "Silent",
                        key_db: METER_FLOOR_DB,
                        key_window: key,
                        threshold_db: -30.0,
                        reduction_db: 0.0,
                        gr_window: (GR_FLOOR_DB, 0.0),
                    },
                );
                meter_pair(
                    ui,
                    &Detector {
                        label: "Under",
                        key_db: -42.0,
                        key_window: key,
                        threshold_db: -30.0,
                        reduction_db: 0.0,
                        gr_window: (GR_FLOOR_DB, 0.0),
                    },
                );
                meter_pair(
                    ui,
                    &Detector {
                        label: "Over",
                        key_db: -8.0,
                        key_window: key,
                        threshold_db: -30.0,
                        reduction_db: -14.0,
                        gr_window: (GR_FLOOR_DB, 0.0),
                    },
                );
                // A threshold under the bar's own floor, which is reachable: the gate's
                // goes to -80. No tick rather than one pinned to the bottom.
                meter_pair(
                    ui,
                    &Detector {
                        label: "Off scale",
                        key_db: -8.0,
                        key_window: key,
                        threshold_db: -72.0,
                        reduction_db: -3.0,
                        gr_window: (METER_FLOOR_DB, 0.0),
                    },
                );
            });
        },
    );
    // A band is one track divided by how many there are, so the state worth
    // looking at is four of them beside the one band they are read against. The
    // same parameter throughout, because the value is not what is being compared.
    section(ui, "tint — one voice, two, four", None, |ui| {
        knobs(ui, |ui| {
            tinted(ui, Tint::voice(0), |ui| {
                knob(ui, "V1", &free.depth, setter);
            });
            tinted(ui, Tint::voice(1), |ui| {
                knob(ui, "V2", &free.depth, setter);
            });
            tinted(ui, Tint::shared(&[0, 1]), |ui| {
                knob(ui, "Both", &free.depth, setter);
            });
            tinted(ui, Tint::shared(&[0, 1, 2, 3]), |ui| {
                knob(ui, "All", &free.depth, setter);
            });
        });
    });
}

/// Four dials in one knob cell, against the four knobs they stand in for.
///
/// Four real taps rather than one parameter drawn four times: the question is whether four
/// arcs of different lengths in different colours can be told apart at this size, and one
/// value repeated would answer an easier question than the one being asked.
fn quads(ui: &mut egui::Ui, setter: &nice_plug::prelude::ParamSetter) {
    use crate::editor::{knob, knobs, quad, section, tinted, QuadDial, QuadFit, Tint};

    const LEVEL: usize = 0;
    const PAN: usize = 1;
    const SEND: usize = 2;
    const DEPTH: usize = 3;

    let p = sketch_taps();
    let taps = p.engine.taps();
    // By index rather than by a function per control: the tuple a tap comes as has no
    // name outside its own module, and four cases here spell the same thing.
    let of = |control: usize, tap: usize| {
        let t = &taps[tap];
        match control {
            LEVEL => t.1,
            PAN => t.2,
            SEND => t.3,
            _ => t.4,
        }
    };
    // `live` is how far the engine is reading, as `live_taps` reports it: a dial past it
    // is drawn dead, which is most of what a panel draws.
    let dials = |control: usize, live: usize| {
        let names = ["T1", "T2", "T3", "T4"];
        std::array::from_fn::<_, 4, _>(|i| QuadDial {
            name: names[i],
            tint: Tint::voice(i),
            param: of(control, i),
            enabled: i < live,
        })
    };

    // The two fits beside the row they replace, which is the comparison the sketch is
    // actually about: one cell against four.
    section(
        ui,
        "quad — tight, roomy, and the four it stands in for",
        None,
        |ui| {
            knobs(ui, |ui| {
                quad(ui, "Level", &dials(LEVEL, 4), setter, QuadFit::Tight);
                quad(ui, "Level", &dials(LEVEL, 4), setter, QuadFit::Roomy);
                for (i, tap) in taps.iter().enumerate() {
                    tinted(ui, Tint::voice(i), |ui| {
                        knob(ui, &format!("T{}", i + 1), tap.1, setter);
                    });
                }
            });
        },
    );

    // A row of them is the density the experiment is for: sixteen dials across four cells,
    // where the panel today spends four rows of four.
    section(
        ui,
        "quad — one control each, four cells where the panel spends four rows",
        None,
        |ui| {
            knobs(ui, |ui| {
                quad(ui, "Level", &dials(LEVEL, 4), setter, QuadFit::Roomy);
                quad(ui, "Pan", &dials(PAN, 4), setter, QuadFit::Roomy);
                quad(ui, "Send", &dials(SEND, 4), setter, QuadFit::Roomy);
                quad(ui, "Depth", &dials(DEPTH, 4), setter, QuadFit::Roomy);
            });
        },
    );

    // Two taps live and two silent, which is the state a tap grid is in whenever the
    // engine is reading fewer than four: the dead pair is faded and will not turn, and the
    // readout still reports whichever the pointer last crossed.
    section(ui, "quad — two taps live, two silent", None, |ui| {
        knobs(ui, |ui| {
            quad(ui, "Level", &dials(LEVEL, 2), setter, QuadFit::Roomy);
            quad(ui, "Pan", &dials(PAN, 2), setter, QuadFit::Roomy);
            quad(ui, "Depth", &dials(DEPTH, 2), setter, QuadFit::Roomy);
        });
    });

    // The other way of reading the same cell, and the state where no scale can be drawn:
    // four controls of one tap do not share a range, so the ends say nothing and the space
    // is left empty.
    section(
        ui,
        "quad — one tap's four controls, whose ends disagree",
        None,
        |ui| {
            knobs(ui, |ui| {
                let one = [
                    QuadDial {
                        name: "Lvl",
                        tint: Tint::voice(0),
                        param: taps[0].1,
                        enabled: true,
                    },
                    QuadDial {
                        name: "Pan",
                        tint: Tint::voice(0),
                        param: taps[0].2,
                        enabled: true,
                    },
                    QuadDial {
                        name: "Snd",
                        tint: Tint::voice(0),
                        param: taps[0].3,
                        enabled: true,
                    },
                    QuadDial {
                        name: "Dep",
                        tint: Tint::voice(0),
                        param: taps[0].4,
                        enabled: true,
                    },
                ];
                quad(ui, "T1", &one, setter, QuadFit::Roomy);
                quad(ui, "T1", &one, setter, QuadFit::Tight);
            });
        },
    );
}

/// The tap grid with its names on the edges, and the same grid turned over.
fn grids(ui: &mut egui::Ui, setter: &nice_plug::prelude::ParamSetter) {
    use crate::editor::{knob_cell, knob_grid, section, Edge, Grid, KnobCell, Tint};

    let p = sketch_taps();
    let taps = p.engine.taps();
    // What a row of the grid turns, in the order the panel draws them.
    let pick = |down: usize, across: usize| {
        let t = &taps[across];
        match down {
            0 => t.1,
            1 => t.0,
            2 => t.2,
            3 => t.3,
            4 => t.4,
            _ => t.5,
        }
    };
    let names = ["Level", "Time", "Pan", "Send", "Depth", "Phase"];
    // Every row's scale, taken from the first tap: the four columns are one control each,
    // so a row's ends are the row's rather than a cell's.
    let scales: Vec<(String, String)> = (0..names.len())
        .map(|d| {
            let param = pick(d, 0);
            (
                nice_plug::prelude::Param::normalized_value_to_string(param, 0.0, false),
                nice_plug::prelude::Param::normalized_value_to_string(param, 1.0, false),
            )
        })
        .collect();

    let across: Vec<Edge<'_>> = (0..4)
        .map(|i| Edge::new(["T1", "T2", "T3", "T4"][i]).voice(Tint::voice(i)))
        .collect();
    let plain: Vec<Edge<'_>> = names.iter().map(|n| Edge::new(n)).collect();
    let scaled: Vec<Edge<'_>> = names
        .iter()
        .zip(&scales)
        .map(|(n, (lo, hi))| Edge::new(n).ends(lo, hi))
        .collect();

    ui.horizontal_top(|ui| {
        section(ui, "grid — names on the edges", None, |ui| {
            let grid = Grid {
                down: &plain,
                across: &across,
                transposed: false,
            };
            knob_grid(ui, &grid, |ui, d, a| {
                knob_cell(ui, pick(d, a), setter, KnobCell::bare());
            });
        });
        section(ui, "grid — the scale on the edge too", None, |ui| {
            let grid = Grid {
                down: &scaled,
                across: &across,
                transposed: false,
            };
            knob_grid(ui, &grid, |ui, d, a| {
                knob_cell(ui, pick(d, a), setter, KnobCell::bare().ends(false));
            });
        });
    });

    // The same grid, one word different at the call site. The voices move to the left
    // edge with it, because the tint belongs to the axis rather than to a cell.
    section(ui, "grid — turned over", None, |ui| {
        let grid = Grid {
            down: &scaled,
            across: &across,
            transposed: true,
        };
        knob_grid(ui, &grid, |ui, d, a| {
            knob_cell(ui, pick(d, a), setter, KnobCell::bare().ends(false));
        });
    });
}

/// The delay line as a picture, at the worst case the suite holds.
///
/// Two lines of four taps is the Mega Delay, and every question the arrangement raises is a
/// question about that panel: eight arrivals, the repeats behind them, and four colours
/// shared between two grids. A box per question, because what has to be settled is which
/// reading survives at the width a panel has, not whether either can be drawn at all.
fn diagrams(ui: &mut egui::Ui) {
    use crate::editor::{cells, delay_line, section, Axis, Diagram};

    /// Long enough for three laps of the short line and one of the long one.
    const SPAN_MS: f32 = 1800.0;
    const LAPS: usize = 3;

    let wide = cells(8, 2);
    let narrow = cells(4, 2);
    let spec = |size, axis, laps, labels| Diagram {
        size,
        span_ms: SPAN_MS,
        axis,
        laps,
        labels,
    };

    let p = sketch_engines();
    let bpm = crate::units::host_tempo(&p.tempo);
    let line = ["D1T1", "D1T2", "D1T3", "D1T4"];
    let other = ["D2T1", "D2T2", "D2T3", "D2T4"];
    let taps = ["T1", "T2", "T3", "T4"];

    let (a, b) = (tap_marks(&p.a, bpm, &line), tap_marks(&p.b, bpm, &other));
    let (a_short, b_short) = (tap_marks(&p.a, bpm, &taps), tap_marks(&p.b, bpm, &taps));
    let both = [tap_line("D1", &p.a, bpm, &a), tap_line("D2", &p.b, bpm, &b)];
    let short = [
        tap_line("D1", &p.a, bpm, &a_short),
        tap_line("D2", &p.b, bpm, &b_short),
    ];

    // The image gets the axis: an arrival sits where it is heard and its level is its size
    // and its weight. Both widths, because what is in doubt is not whether it draws but
    // whether it still reads at the width a panel has beside a grid.
    section(
        ui,
        "delay line — the image on the y axis, wide then at a panel's width",
        None,
        |ui| {
            ui.horizontal_top(|ui| {
                delay_line(ui, &both, &spec(wide, Axis::Pan, LAPS, false));
                delay_line(ui, &both, &spec(narrow, Axis::Pan, LAPS, false));
            });
        },
    );

    // The level gets it instead, and the image becomes a lean off each mark. The same eight
    // arrivals, so the two sections are one layout under two readings.
    section(
        ui,
        "delay line — the level on the y axis, the image as a lean",
        None,
        |ui| {
            ui.horizontal_top(|ui| {
                delay_line(ui, &both, &spec(wide, Axis::Level, LAPS, false));
                delay_line(ui, &both, &spec(narrow, Axis::Level, LAPS, false));
            });
        },
    );

    // A box per line, which is the other way out of two lines sharing four colours: it costs
    // the panel a second box and gives back the register, every mark in its own box being
    // the first line there and so a disc.
    section(
        ui,
        "delay line — a box a line, under both readings",
        None,
        |ui| {
            ui.horizontal_top(|ui| {
                delay_line(ui, &both[..1], &spec(narrow, Axis::Pan, LAPS, false));
                delay_line(ui, &both[1..], &spec(narrow, Axis::Pan, LAPS, false));
            });
            ui.horizontal_top(|ui| {
                delay_line(ui, &both[..1], &spec(narrow, Axis::Level, LAPS, false));
                delay_line(ui, &both[1..], &spec(narrow, Axis::Level, LAPS, false));
            });
        },
    );

    // What the loop does with the pattern, which is the one thing in the picture that is not
    // already a knob in the grid. Whether three laps of eight arrivals is a tail or a mess
    // is the whole question.
    section(
        ui,
        "feedback — the pattern alone, two laps, four",
        None,
        |ui| {
            ui.horizontal_top(|ui| {
                delay_line(ui, &both, &spec(narrow, Axis::Pan, 0, false));
                delay_line(ui, &both, &spec(narrow, Axis::Pan, 2, false));
                delay_line(ui, &both, &spec(narrow, Axis::Pan, 4, false));
            });
        },
    );

    // What naming the marks costs in text. Only the first lap is ever named, a ghost being
    // the same tap a lap later, so this is eight words at the worst case and not twenty-four.
    section(
        ui,
        "labels — none, the tap, the line and the tap",
        None,
        |ui| {
            ui.horizontal_top(|ui| {
                delay_line(ui, &both, &spec(narrow, Axis::Pan, LAPS, false));
                delay_line(ui, &short, &spec(narrow, Axis::Pan, LAPS, true));
                delay_line(ui, &both, &spec(narrow, Axis::Pan, LAPS, true));
            });
        },
    );
}

/// What a panel would hand the picture: a mark per live tap, where its spacing puts it, in
/// the colour its own column carries.
///
/// Through `engine_time` and `live_taps` rather than off the knobs, so the sketch and the
/// panel resolve a time and a count the one way. The names are the caller's, which is what
/// the labels section compares.
fn tap_marks<'a>(
    e: &crate::params::TapEngine,
    bpm: f32,
    names: &'a [&'a str],
) -> Vec<crate::editor::Mark<'a>> {
    use crate::editor::{Mark, Tint};
    use crate::params::taps::{engine_time, live_taps};

    let time = engine_time(e, bpm);
    e.taps()
        .iter()
        .take(live_taps(e))
        .enumerate()
        .map(|(i, (spacing, level, pan, ..))| Mark {
            at_ms: time * (1.0 + spacing.value()),
            level: level.value(),
            pan: pan.value(),
            tint: Tint::voice(i),
            label: names[i],
        })
        .collect()
}

/// One engine as a line: its marks, and what its loop does with them.
///
/// A lap is the line's own time, which is where the feedback writes back, so the whole
/// cluster arrives again a time later rather than each tap repeating at its own spacing.
fn tap_line<'a>(
    name: &'a str,
    e: &crate::params::TapEngine,
    bpm: f32,
    marks: &'a [crate::editor::Mark<'a>],
) -> crate::editor::Line<'a> {
    crate::editor::Line {
        name,
        marks,
        feedback: e.feedback.value(),
        lap_ms: crate::params::taps::engine_time(e, bpm),
    }
}

/// Two engines set well apart, which is the worst case a delay picture has to hold.
///
/// Four taps each, at two times with two feedbacks and two images, a short bright figure
/// against a long one as `Near and Far` is. A default engine has one tap at unity and three
/// silent, which draws a single dot and answers none of the questions above.
fn sketch_engines() -> crate::front::mega::MegaParams {
    use nice_plug::params::InternalParamMut;

    let p = crate::front::mega::MegaParams::default();
    let engines = [
        (
            &p.a,
            150.0,
            0.55,
            [0.0, 0.6, 1.4, 2.2],
            [1.0, 0.7, 0.45, 0.3],
            [-0.9, -0.3, 0.4, 0.95],
        ),
        (
            &p.b,
            420.0,
            0.40,
            [0.0, 0.5, 1.1, 1.7],
            [0.85, 0.6, 0.4, 0.2],
            [0.8, 0.15, -0.5, -1.0],
        ),
    ];
    for (e, time, feedback, spacings, levels, pans) in engines {
        // SAFETY: there is no host here and nothing is listening, which is the whole of
        // what the unsafety is about, a parameter moved without telling one.
        unsafe {
            e.time._internal_set_plain_value(time);
            e.feedback._internal_set_plain_value(feedback);
        }
        for (i, tap) in e.taps().iter().enumerate() {
            unsafe {
                tap.0._internal_set_plain_value(spacings[i]);
                tap.1._internal_set_plain_value(levels[i]);
                tap.2._internal_set_plain_value(pans[i]);
            }
        }
    }
    p
}

/// Four taps set apart from each other, so every arc in a sketch is a different length.
///
/// A default engine has one tap at full level and three at nothing, which draws three
/// empty dials and says nothing about whether four of them can be told apart.
fn sketch_taps() -> crate::front::multitap::MultitapParams {
    use nice_plug::params::InternalParamMut;

    let p = crate::front::multitap::MultitapParams::default();
    let taps = p.engine.taps();
    let levels = [1.0, 0.75, 0.5, 0.25];
    let pans = [-1.0, -0.35, 0.35, 1.0];
    let sends = [0.0, 0.2, 0.45, 0.7];
    let depths = [1.0, 0.7, 0.4, 0.1];
    let phases = [0.0, 0.333, 0.667, 0.1];
    for (i, tap) in taps.iter().enumerate() {
        // SAFETY: there is no host here and nothing is listening, which is the whole of
        // what the unsafety is about, a parameter moved without telling one.
        unsafe {
            tap.1._internal_set_plain_value(levels[i]);
            tap.2._internal_set_plain_value(pans[i]);
            tap.3._internal_set_plain_value(sends[i]);
            tap.4._internal_set_plain_value(depths[i]);
            tap.5._internal_set_plain_value(phases[i]);
        }
    }
    p
}
