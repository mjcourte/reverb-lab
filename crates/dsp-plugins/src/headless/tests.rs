use super::*;
use crate::{editor, LabParams};

/// The editor can actually draw its text.
///
/// This is the test ADR-0021 did not have. `default_fonts` is not a default feature of
/// egui, nothing else in the graph turns it on, and without it the whole panel renders
/// as tofu boxes, a correct layout with no text in it, which dogfooding found and no
/// test could see.
///
/// Vertex counts cannot see it either, and that is worth recording: without the fonts
/// the frame has *more* vertices, not fewer, because a tofu box is a rectangle. Only
/// glyph coverage distinguishes the two, so that is what this asks.
#[test]
fn every_character_the_editor_draws_has_a_glyph() {
    let params = LabParams::default();
    let size = crate::DEFAULT_EDITOR_SIZE;
    let (ctx, out, _) = frame(&params, (size.0 as f32, size.1 as f32));
    let mut textures = out.textures_delta;
    textures.clear();

    let text = drawable_text(&params);
    assert!(
        text.iter().any(|s| s.contains(crate::TITLE)),
        "the harvester found nothing, so this test proves nothing"
    );

    let font = egui::TextStyle::Body.resolve(&ctx.global_style());
    let mut missing: Vec<char> = Vec::new();
    ctx.fonts_mut(|fonts| {
        for s in &text {
            for c in s.chars() {
                if c.is_control() || missing.contains(&c) {
                    continue;
                }
                if !fonts.has_glyph(&font, c) {
                    missing.push(c);
                }
            }
        }
    });

    assert!(
        missing.is_empty(),
        "{} characters have no glyph: {:?}. If that is most of them, `default_fonts` \
         has come off the egui dependency again — see ADR-0021.",
        missing.len(),
        missing
    );
}
/// Nothing in the editor tessellates to a non-finite vertex.
///
/// Written after a real one. `egui::Shape::line` takes a normal from each segment,
/// and a polyline whose points are all identical has zero-length segments: the
/// normals come out NaN and the shape rasterises as a filled square over the whole
/// widget. Every knob sitting at its minimum drew as a black box, and nothing in the
/// project could see it, because the layout was correct and the arithmetic was
/// correct and the only symptom was in the pixels.
#[test]
fn no_shape_tessellates_to_a_non_finite_vertex() {
    let params = LabParams::default();
    let size = crate::DEFAULT_EDITOR_SIZE;
    let (ctx, out, _) = frame(&params, (size.0 as f32, size.1 as f32));
    let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
    let mut textures = out.textures_delta;
    textures.clear();

    let mut checked = 0usize;
    for clipped in &primitives {
        let egui::epaint::Primitive::Mesh(mesh) = &clipped.primitive else {
            continue;
        };
        for v in &mesh.vertices {
            checked += 1;
            assert!(
                v.pos.x.is_finite() && v.pos.y.is_finite(),
                "vertex at {:?} is not finite",
                v.pos
            );
            assert!(v.uv.x.is_finite() && v.uv.y.is_finite());
        }
    }
    assert!(
        checked > 1000,
        "only {checked} vertices: the frame is near-empty"
    );
}

/// The render is a picture of something.
///
/// Cheap to fool and still worth having: every way the rasteriser has broken so far
/// produced a flat field, because that is what a dropped texture, an inverted edge
/// test or an empty primitive list all look like. A smaller window than the editor
/// opens at, because the cost is per pixel and the question is not about the size.
#[test]
fn the_render_is_not_a_blank_field() {
    let params = LabParams::default();
    let (width, height, png) = render_png(&params, (640, 480)).expect("the render failed");
    assert_eq!((width, height), (640, 480));

    let mut reader = png::Decoder::new(png.as_slice())
        .read_info()
        .expect("the output is not a PNG");
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .expect("the PNG will not decode");
    assert_eq!((info.width, info.height), (640, 480));

    // The bar was 1000 while the background was a photograph. It is generated now,
    // and two bits deep by design, so it contributes four colours instead of
    // thousands and the whole render came to 774. The claim has not changed, a
    // dropped texture or an empty primitive list gives one colour, or a handful,
    // so the bar is set well above that and well below what the UI alone draws.
    let distinct: std::collections::HashSet<&[u8]> =
        buf[..info.buffer_size()].chunks_exact(4).collect();
    assert!(
        distinct.len() > 400,
        "only {} distinct colours: the render is a flat field, not a picture",
        distinct.len()
    );
}

/// Every front end's panel can actually draw its text.
///
/// ADR-0053 gave the front ends panels of their own and `cargo xtask render` only
/// walked
/// `Application::ALL`, so nothing in the project had ever drawn them, the same shape
/// of gap as ADR-0021, reopened by the split rather than by a dependency.
#[test]
fn every_character_every_front_end_draws_has_a_glyph() {
    for front_end in FrontEnd::ALL {
        let name = front_end.label();
        let size = front_end.default_size();
        let (ctx, out, _) = front_end.frame((size.0 as f32, size.1 as f32));
        let mut textures = out.textures_delta;
        textures.clear();

        let text = front_end.drawable_text();
        assert!(
            text.len() > 20,
            "{name}: the harvester found {} strings, so this proves nothing",
            text.len()
        );

        let font = egui::TextStyle::Body.resolve(&ctx.global_style());
        let mut missing: Vec<char> = Vec::new();
        ctx.fonts_mut(|fonts| {
            for s in &text {
                for c in s.chars() {
                    if c.is_control() || missing.contains(&c) {
                        continue;
                    }
                    if !fonts.has_glyph(&font, c) {
                        missing.push(c);
                    }
                }
            }
        });

        assert!(
            missing.is_empty(),
            "{name}: {} characters have no glyph: {:?}. If that is most of them, \
             `default_fonts` has come off the egui dependency again — see ADR-0021.",
            missing.len(),
            missing
        );
    }
}

/// Every front end opens at the size its own layout asks for.
///
/// The Mega did not. It imported `crate::editor::default_state`, which is the *Lab's*
/// window, 1672 by 1080 against the 1192 by 1404 its own panel wants, so it opened
/// wider than it needed and shorter, with the bottom of the tap grids cut off. Nothing
/// caught it, because every other front end happened to write its own and the shared
/// one is a perfectly good function with the wrong number in it.
///
/// The editor state is read rather than the function named, so a front end that writes
/// its own and then fills it from the wrong source fails this too.
#[test]
fn every_front_end_opens_at_the_size_its_layout_asks_for() {
    for front_end in FrontEnd::ALL {
        let state = front_end.editor_state();
        let want = front_end.measured_size();
        let got = state.logical_size();
        assert_eq!(
            (got.width.round() as u32, got.height.round() as u32),
            want,
            "{} opens at a window its panel did not ask for",
            front_end.label()
        );
    }
}

/// Nothing in any front end's panel tessellates to a non-finite vertex.
///
/// The bug this guards is in a shared widget: `paint_knob` is what produced the NaN
/// normals, and every one of these panels is built from it. A panel that was never
/// tessellated could carry the next one of those without anything noticing.
#[test]
fn no_front_end_tessellates_to_a_non_finite_vertex() {
    for front_end in FrontEnd::ALL {
        let name = front_end.label();
        let size = front_end.default_size();
        let (ctx, out, _) = front_end.frame((size.0 as f32, size.1 as f32));
        let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
        let mut textures = out.textures_delta;
        textures.clear();

        let mut checked = 0usize;
        for clipped in &primitives {
            let egui::epaint::Primitive::Mesh(mesh) = &clipped.primitive else {
                continue;
            };
            for v in &mesh.vertices {
                checked += 1;
                assert!(
                    v.pos.x.is_finite() && v.pos.y.is_finite(),
                    "{name}: vertex at {:?} is not finite",
                    v.pos
                );
                assert!(v.uv.x.is_finite() && v.uv.y.is_finite());
            }
        }
        // Lower than the Lab's bar of 1000, because Micropitch is three knobs and a
        // heading. Still far above what a panel that drew nothing would reach.
        assert!(
            checked > 200,
            "{name}: only {checked} vertices, so the panel is near-empty"
        );
    }
}

/// Every front end renders a picture of something.
#[test]
fn no_front_end_renders_a_blank_field() {
    for front_end in FrontEnd::ALL {
        let name = front_end.label();
        let (width, height, png) = front_end
            .render_png((640, 480))
            .unwrap_or_else(|e| panic!("{name}: the render failed: {e}"));
        assert_eq!((width, height), (640, 480));

        let mut reader = png::Decoder::new(png.as_slice())
            .read_info()
            .unwrap_or_else(|_| panic!("{name}: the output is not a PNG"));
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader
            .next_frame(&mut buf)
            .unwrap_or_else(|_| panic!("{name}: the PNG will not decode"));

        // A far lower bar than the Lab's 400: these panels have no background
        // artwork behind them, so their colour count is what the widgets alone
        // produce. A dropped texture or an empty primitive list still gives a
        // handful, which is what this is set above.
        let distinct: std::collections::HashSet<&[u8]> =
            buf[..info.buffer_size()].chunks_exact(4).collect();
        assert!(
            distinct.len() > 40,
            "{name}: only {} distinct colours, so the render is a flat field",
            distinct.len()
        );
    }
}

/// Each computed window is a fixed point: the panel laid out *at* that size still
/// comes to that size.
///
/// Not the tautology it looks like. `measure` lays the panel out in four thousand
/// points of room so that nothing wraps for want of space, and then the window is cut
/// down to what the panel came to. If any part of the panel wraps differently in the
/// smaller window, a selector that had room for four variants across taking five rows
/// at the tighter width, the number is a measurement of a layout that no longer
/// exists, and the shipped window would clip.
///
/// This is what replaced the test that caught Tremolo's 420x260: that one compared a
/// written-down number against the layout, and there is no written-down number left to
/// be wrong. This asks the question that survived the change.
#[test]
fn every_computed_window_is_a_fixed_point() {
    let mut wrong = Vec::new();

    for front_end in FrontEnd::ALL {
        let name = front_end.label();
        let (w, h) = front_end.measured_size();

        // Sane before exact: a panel that measures nothing, or measures the room it
        // was given, is a broken measurement rather than a tight window.
        assert!(
            (100..3000).contains(&w) && (100..3000).contains(&h),
            "{name}: computed a {w}x{h} window, which is not a panel"
        );

        let (_, out, content) = editor::while_measuring(|| front_end.frame((w as f32, h as f32)));
        let mut textures = out.textures_delta;
        textures.clear();

        if content.x.ceil() as u32 > w || content.y.ceil() as u32 > h {
            wrong.push(format!(
                "{name} computed {w}x{h} but lays out to {:.0}x{:.0} at that size",
                content.x, content.y
            ));
        }
    }

    assert!(
        wrong.is_empty(),
        "these panels wrap differently in their own windows:\n  {}",
        wrong.join("\n  ")
    );
}

/// No front end declares a minimum larger than the window it opens at.
///
/// The host is told both numbers: open at *this* size, and never go below *that* one.
/// When the second exceeds the first the two instructions contradict, and what a host
/// does with that is its own business rather than something this crate can rely on.
///
/// Three front ends had drifted into it, micropitch opening 584 wide against a
/// declared 620, modulation 886 against 900, spring 206 tall against 240, because the
/// layout minimum and the host minimum were two separate numbers written in two
/// places. They are one number now, and this is what keeps them one: a panel that
/// grows a row, or a minimum typed a little too generously, fails here.
#[test]
fn no_front_end_asks_for_a_minimum_bigger_than_it_opens_at() {
    for front in FrontEnd::ALL {
        let opens = front.measured_size();
        let min = front.min_size();
        assert!(
            opens.0 >= min.0 && opens.1 >= min.1,
            "{} opens at {}x{} but declares a minimum of {}x{}",
            front.label(),
            opens.0,
            opens.1,
            min.0,
            min.1
        );
    }
}

/// Every ducker a front end holds reports what it is doing.
///
/// A panel drawing a pair whose plugin never feeds it shows two bars that cannot move,
/// which reads as a device doing nothing rather than as a reading nobody published. The
/// gate is not scanned for: it lives in the engine alone, and the pair that renders
/// through `engine::EngineState::render` is covered by the branch below.
///
/// Read off the source for the reason the test below states, and the figures the call
/// produces are checked in `meters::tests`.
#[test]
fn every_ducker_a_front_end_holds_reports_itself() {
    let mut checked = 0usize;
    for (path, source) in crate::headless::text::sources_under("front") {
        if !path.ends_with("/plugin.rs") || !source.contains("duck: Dynamics,") {
            continue;
        }
        checked += 1;
        assert!(
            source.contains("p.meters.duck.feed("),
            "{path} holds a ducker whose bars nothing ever writes to"
        );
    }
    assert_eq!(
        checked, 4,
        "{checked} front ends hold a ducker of their own: the Delay, the Mono, the Mega \
         and the Multitap are the four, and the Reverb's is the engine's"
    );
}

/// Every front end measures both sides of its own block.
///
/// The balance bar is one call before the plugin processes and one after, in thirteen
/// `process` functions, and a front end that has the bar on its panel but only one of the
/// calls draws a reading that is wrong rather than missing: the window on the side that is
/// never fed stays empty, so the difference is the other side against silence.
///
/// Read off the source, which is unusual here and is the honest reach. What a run-time
/// check would need is a `ProcessContext`, which only a host has, and the plugin's own
/// parameters, which each front end keeps to itself. `meters::tests` is where the figure
/// the calls produce is checked against known gains; this is only whether the calls are
/// there. The pair that renders through `engine::EngineState::render` is exempt, because
/// the observing is inside that one shared routine rather than in either front end.
#[test]
fn every_front_end_measures_both_sides_of_its_own_block() {
    let mut checked = 0usize;
    for (path, source) in crate::headless::text::sources_under("front") {
        if !path.ends_with("/plugin.rs") {
            continue;
        }
        checked += 1;
        if path.contains("/lab/") || path.contains("/reverb/") {
            assert!(
                source.contains("render(&p.engine_params()"),
                "{path} is a view of the engine and no longer renders through it"
            );
            continue;
        }
        assert!(
            source.contains("self.balance.observe_input(buffer);"),
            "{path} never measures what arrives, so its balance bar reads against silence"
        );
        assert!(
            source.contains("self.balance.observe_output(buffer, &p.meters);"),
            "{path} never measures what leaves, so its balance bar never moves"
        );
    }
    // The Lab has no entry in `FrontEnd`, which is the twelve panels that are not views of
    // it, so the suite is one plugin longer than that list.
    let expected = crate::headless::FrontEnd::ALL.len() + 1;
    assert_eq!(
        checked, expected,
        "{checked} plugin sources were scanned and the suite exports {expected}: \
         `build.rs` has stopped reaching one of them"
    );
}
