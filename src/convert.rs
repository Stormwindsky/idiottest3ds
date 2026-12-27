// SPDX-License-Identifier: MIT-0 OR 0BSD
//! Draws every screen of the user's own SWF and records what each button does.
use std::collections::HashMap;
use swf::avm1::types::Action;
use swf::*;
use tiny_skia as sk;

pub const W: u32 = 300; // 500x400 stage at 0.6
pub const H: u32 = 240;
pub const ZW: u32 = 320; // top-left corner at 1:1, to read the small text
const NONE: u16 = 0xFFFF;

type M = [f32; 6]; // a b c d tx ty
fn mul(p: M, c: M) -> M {
    [p[0] * c[0] + p[2] * c[1], p[1] * c[0] + p[3] * c[1], p[0] * c[2] + p[2] * c[3], p[1] * c[2] + p[3] * c[3],
     p[0] * c[4] + p[2] * c[5] + p[4], p[1] * c[4] + p[3] * c[5] + p[5]]
}
fn mat(m: &Matrix) -> M { // result in twips
    [m.a.to_f32(), m.b.to_f32(), m.c.to_f32(), m.d.to_f32(), m.tx.get() as f32, m.ty.get() as f32]
}
fn tr(m: M) -> sk::Transform { sk::Transform::from_row(m[0], m[1], m[2], m[3], m[4], m[5]) }
fn ap(m: M, x: f32, y: f32) -> (f32, f32) { (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]) }

struct Glyphs<'a> { list: Vec<&'a [ShapeRecord]>, em: f32 }

struct Lib<'a> {
    shapes: HashMap<u16, &'a Shape>,
    texts: HashMap<u16, &'a Text>,
    edits: HashMap<u16, &'a EditText<'a>>,
    fonts: HashMap<u16, Glyphs<'a>>,
    codes: HashMap<u16, Vec<u16>>,
    buttons: HashMap<u16, &'a Button<'a>>,
    bitmaps: HashMap<u16, sk::Pixmap>,
}

// ---------------------------------------------------------------- vector drawing

type P = (i32, i32);
#[derive(Clone, Copy)]
struct Seg { a: P, c: Option<P>, b: P }

fn build_path(segs: &[Seg], m: M) -> Option<sk::Path> {
    let map = |p: P| ap(m, p.0 as f32, p.1 as f32);
    let mut from: HashMap<P, Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() { from.entry(s.a).or_default().push(i); }
    let mut used = vec![false; segs.len()];
    let mut pb = sk::PathBuilder::new();
    for i in 0..segs.len() {
        if used[i] { continue; }
        let p = map(segs[i].a);
        pb.move_to(p.0, p.1);
        let mut cur = Some(i);
        while let Some(j) = cur {
            used[j] = true;
            let s = segs[j];
            let b = map(s.b);
            match s.c { Some(c) => { let c = map(c); pb.quad_to(c.0, c.1, b.0, b.1) } None => pb.line_to(b.0, b.1) }
            cur = from.get(&s.b).and_then(|v| v.iter().copied().find(|&k| !used[k]));
        }
    }
    pb.finish()
}

impl<'a> Lib<'a> {
    fn fill(&self, pm: &mut sk::Pixmap, path: &sk::Path, f: &FillStyle, m: M) {
        let color = |c: &Color| sk::Color::from_rgba8(c.r, c.g, c.b, c.a);
        let stops = |g: &Gradient| g.records.iter().map(|r| sk::GradientStop::new(r.ratio as f32 / 255.0, color(&r.color))).collect::<Vec<_>>();
        let mut paint = sk::Paint { anti_alias: true, ..Default::default() };
        let pt = sk::Point::from_xy;
        match f {
            FillStyle::Color(c) => paint.set_color(color(c)),
            FillStyle::LinearGradient(g) => {
                let Some(s) = sk::LinearGradient::new(pt(-16384.0, 0.0), pt(16384.0, 0.0), stops(g), sk::SpreadMode::Pad, tr(mul(m, mat(&g.matrix)))) else { return };
                paint.shader = s;
            }
            FillStyle::RadialGradient(g) | FillStyle::FocalGradient { gradient: g, .. } => {
                let Some(s) = sk::RadialGradient::new(pt(0.0, 0.0), 0.0, pt(0.0, 0.0), 16384.0, stops(g), sk::SpreadMode::Pad, tr(mul(m, mat(&g.matrix)))) else { return };
                paint.shader = s;
            }
            FillStyle::Bitmap { id, matrix, .. } => {
                let Some(b) = self.bitmaps.get(id) else { return };
                paint.shader = sk::Pattern::new(b.as_ref(), sk::SpreadMode::Pad, sk::FilterQuality::Bilinear, 1.0, tr(mul(m, mat(matrix))));
            }
        }
        pm.fill_path(path, &paint, sk::FillRule::EvenOdd, sk::Transform::identity(), None);
    }

    /// Draws SWF shape records; `m` maps shape units to pixels.
    fn records(&self, pm: &mut sk::Pixmap, styles: &ShapeStyles, recs: &[ShapeRecord], m: M) {
        let mut fills = styles.fill_styles.clone();
        let mut lines = styles.line_styles.clone();
        let (mut f0, mut f1, mut ls) = (0usize, 0usize, 0usize);
        let mut pos: P = (0, 0);
        let mut fseg: Vec<Vec<Seg>> = vec![Vec::new(); fills.len()];
        let mut lseg: Vec<Vec<Seg>> = vec![Vec::new(); lines.len()];
        macro_rules! flush {
            () => {
                for (i, s) in fseg.iter().enumerate() {
                    if let Some(path) = build_path(s, m) { self.fill(pm, &path, &fills[i], m); }
                }
                for (i, s) in lseg.iter().enumerate() {
                    if let Some(path) = build_path(s, m) {
                        let scale = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
                        let stroke = sk::Stroke { width: (lines[i].width().get() as f32 * scale).max(0.8), line_cap: sk::LineCap::Round, line_join: sk::LineJoin::Round, ..Default::default() };
                        let mut paint = sk::Paint { anti_alias: true, ..Default::default() };
                        if let FillStyle::Color(c) = lines[i].fill_style() { paint.set_color_rgba8(c.r, c.g, c.b, c.a); }
                        pm.stroke_path(&path, &paint, &stroke, sk::Transform::identity(), None);
                    }
                }
            };
        }
        for r in recs {
            let seg = match r {
                ShapeRecord::StyleChange(sc) => {
                    if let Some(ns) = &sc.new_styles {
                        flush!();
                        fills = ns.fill_styles.clone();
                        lines = ns.line_styles.clone();
                        fseg = vec![Vec::new(); fills.len()];
                        lseg = vec![Vec::new(); lines.len()];
                        (f0, f1, ls) = (0, 0, 0);
                    }
                    if let Some(p) = &sc.move_to { pos = (p.x.get(), p.y.get()); }
                    if let Some(v) = sc.fill_style_0 { f0 = v as usize; }
                    if let Some(v) = sc.fill_style_1 { f1 = v as usize; }
                    if let Some(v) = sc.line_style { ls = v as usize; }
                    continue;
                }
                ShapeRecord::StraightEdge { delta } => Seg { a: pos, c: None, b: (pos.0 + delta.dx.get(), pos.1 + delta.dy.get()) },
                ShapeRecord::CurvedEdge { control_delta, anchor_delta } => {
                    let c = (pos.0 + control_delta.dx.get(), pos.1 + control_delta.dy.get());
                    Seg { a: pos, c: Some(c), b: (c.0 + anchor_delta.dx.get(), c.1 + anchor_delta.dy.get()) }
                }
            };
            pos = seg.b;
            if f1 > 0 && f1 <= fseg.len() { fseg[f1 - 1].push(seg); }
            if f0 > 0 && f0 <= fseg.len() { fseg[f0 - 1].push(Seg { a: seg.b, c: seg.c, b: seg.a }); }
            if ls > 0 && ls <= lseg.len() { lseg[ls - 1].push(seg); }
        }
        flush!();
    }

    fn glyph(&self, pm: &mut sk::Pixmap, font: u16, index: usize, color: &Color, height: f32, x: f32, y: f32, m: M) {
        let Some(f) = self.fonts.get(&font) else { return };
        let Some(&g) = f.list.get(index) else { return };
        let k = height / f.em;
        let styles = ShapeStyles { fill_styles: vec![FillStyle::Color(color.clone())], line_styles: vec![] };
        self.records(pm, &styles, g, mul(m, [k, 0.0, 0.0, k, x, y]));
    }

    /// Draws a character; `m` maps its twips to pixels.
    fn character(&self, pm: &mut sk::Pixmap, id: u16, m: M) {
        if let Some(s) = self.shapes.get(&id) {
            self.records(pm, &s.styles, &s.shape, m);
        } else if let Some(t) = self.texts.get(&id) {
            let (mut font, mut color, mut x, mut y, mut h) = (0, Color { r: 0, g: 0, b: 0, a: 255 }, 0i32, 0i32, 0f32);
            let m = mul(m, mat(&t.matrix));
            for r in &t.records {
                if let Some(v) = r.font_id { font = v; }
                if let Some(v) = &r.color { color = v.clone(); }
                if let Some(v) = r.x_offset { x = v.get(); }
                if let Some(v) = r.y_offset { y = v.get(); }
                if let Some(v) = r.height { h = v.get() as f32; }
                for g in &r.glyphs {
                    self.glyph(pm, font, g.index as usize, &color, h, x as f32, y as f32, m);
                    x += g.advance;
                }
            }
        } else if let Some(t) = self.edits.get(&id) {
            // One plain line of text (the SWF only has "Check Out The").
            let raw = t.initial_text().map(|s| s.to_string_lossy(SwfStr::encoding_for_version(6))).unwrap_or_default();
            let mut tag = false;
            let text: String = raw.chars().filter(|&c| { if c == '<' { tag = true; } let keep = !tag; if c == '>' { tag = false; } keep }).collect();
            let color = t.color().unwrap_or(Color { r: 0, g: 0, b: 0, a: 255 });
            let h = t.height().map_or(240.0, |v| v.get() as f32);
            let b = t.bounds();
            let (mut x, y) = (b.x_min.get() as f32 + 40.0, b.y_min.get() as f32 + 40.0 + h * 0.9);
            for ch in text.chars() {
                // Use any embedded font that contains this letter.
                let own = t.font_id().filter(|f| self.fonts.contains_key(f) && self.codes.contains_key(f));
                let mut ids: Vec<u16> = self.codes.keys().copied().collect();
                ids.sort();
                let found = own.into_iter().chain(ids)
                    .find_map(|f| self.codes.get(&f).and_then(|c| c.iter().position(|&u| u as u32 == ch as u32)).map(|i| (f, i)));
                match found {
                    Some((f, i)) if ch != ' ' => { self.glyph(pm, f, i, &color, h, x, y, m); x += h * 0.56; }
                    _ => x += h * 0.3,
                }
            }
        }
    }
}

// ---------------------------------------------------------------- scripts

#[derive(Default, Clone, Copy)]
struct Script { goto: Option<u16>, play: Option<bool> }

fn script(code: &[u8]) -> Script {
    let mut rd = swf::avm1::read::Reader::new(code, 6);
    let mut s = Script::default();
    while let Ok(a) = rd.read_action() {
        match a {
            Action::End => break,
            Action::Stop => s.play = Some(false),
            Action::Play => s.play = Some(true),
            Action::GotoFrame(g) => { s.goto = Some(g.frame); s.play = Some(false); }
            _ => {}
        }
    }
    s
}

// ---------------------------------------------------------------- output

/// RGB565 pixels as (count, colour) pairs.
fn rle(pm: &sk::Pixmap) -> Vec<u8> {
    let px: Vec<u16> = pm.pixels().iter()
        .map(|p| ((p.red() as u16 >> 3) << 11) | ((p.green() as u16 >> 2) << 5) | (p.blue() as u16 >> 3)).collect();
    let mut o = Vec::new();
    let mut i = 0;
    while i < px.len() {
        let mut n = 1;
        while i + n < px.len() && px[i + n] == px[i] && n < 0xFFFF { n += 1; }
        o.extend_from_slice(&(n as u16).to_le_bytes());
        o.extend_from_slice(&px[i].to_le_bytes());
        i += n;
    }
    o
}

fn jpeg(tables: &[u8], data: &[u8]) -> Option<sk::Pixmap> {
    // SWF splits the JPEG tables from the image: join them again.
    let mut full = tables.strip_suffix(&[0xFF, 0xD9]).unwrap_or(tables).to_vec();
    full.extend_from_slice(if full.is_empty() { data } else { data.strip_prefix(&[0xFF, 0xD8]).unwrap_or(data) });
    let opts = zune_jpeg::zune_core::options::DecoderOptions::default()
        .jpeg_set_out_colorspace(zune_jpeg::zune_core::colorspace::ColorSpace::RGBA);
    let mut d = zune_jpeg::JpegDecoder::new_with_options(&full[..], opts);
    let pixels = d.decode().ok()?;
    let info = d.info()?;
    let mut pm = sk::Pixmap::new(info.width as u32, info.height as u32)?;
    pm.data_mut().copy_from_slice(&pixels);
    Some(pm)
}

#[derive(Clone, Copy)]
struct Placed { id: u16, uid: u32, m: M }

pub fn convert(swf_bytes: &[u8], log: &dyn Fn(String)) -> Result<Vec<u8>, String> {
    let buf = swf::decompress_swf(swf_bytes).map_err(|e| format!("Not a readable SWF: {e}"))?;
    let movie = swf::parse_swf(&buf).map_err(|e| format!("SWF parse error: {e}"))?;
    let mut lib = Lib { shapes: HashMap::new(), texts: HashMap::new(), edits: HashMap::new(), fonts: HashMap::new(),
        codes: HashMap::new(), buttons: HashMap::new(), bitmaps: HashMap::new() };
    let mut tables: &[u8] = &[];
    let mut bg = sk::Color::WHITE;
    for tag in &movie.tags {
        match tag {
            Tag::DefineShape(s) => { lib.shapes.insert(s.id, s); }
            Tag::DefineText(t) | Tag::DefineText2(t) => { lib.texts.insert(t.id, t); }
            Tag::DefineEditText(t) => { lib.edits.insert(t.id(), t); }
            Tag::DefineFont(f) => { lib.fonts.insert(f.id, Glyphs { list: f.glyphs.iter().map(|g| &g[..]).collect(), em: 1024.0 }); }
            Tag::DefineFont2(f) => {
                lib.fonts.insert(f.id, Glyphs { list: f.glyphs.iter().map(|g| &g.shape_records[..]).collect(), em: if f.version >= 3 { 20480.0 } else { 1024.0 } });
                lib.codes.insert(f.id, f.glyphs.iter().map(|g| g.code).collect());
            }
            Tag::DefineFontInfo(i) => { lib.codes.insert(i.id, i.code_table.clone()); }
            Tag::DefineButton(b) | Tag::DefineButton2(b) => { lib.buttons.insert(b.id, b); }
            Tag::JpegTables(t) => tables = t,
            Tag::DefineBits { id, jpeg_data } => { if let Some(p) = jpeg(tables, jpeg_data) { lib.bitmaps.insert(*id, p); } }
            Tag::SetBackgroundColor(c) => bg = sk::Color::from_rgba8(c.r, c.g, c.b, 255),
            _ => {}
        }
    }

    // Walk the main timeline.
    let mut display: Vec<(u16, Placed)> = Vec::new(); // (depth, object)
    let mut frames: Vec<(Vec<Placed>, Script)> = Vec::new();
    let mut current = Script::default();
    let mut uid = 0;
    for tag in &movie.tags {
        match tag {
            Tag::DoAction(code) => {
                let s = script(code);
                current = Script { goto: s.goto.or(current.goto), play: s.play.or(current.play) };
            }
            Tag::RemoveObject(r) => display.retain(|d| d.0 != r.depth),
            Tag::PlaceObject(p) => {
                let old = display.iter().position(|d| d.0 == p.depth);
                let mut obj = match (&p.action, old) {
                    (PlaceObjectAction::Modify, Some(o)) => display[o].1,
                    (PlaceObjectAction::Place(id), _) | (PlaceObjectAction::Replace(id), _) => {
                        uid += 1;
                        let m = old.map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |o| display[o].1.m);
                        Placed { id: *id, uid, m }
                    }
                    _ => continue,
                };
                if let Some(m) = &p.matrix { obj.m = mat(m); }
                if let Some(o) = old { display.remove(o); }
                display.push((p.depth, obj));
            }
            Tag::ShowFrame => {
                display.sort_by_key(|d| d.0);
                frames.push((display.iter().map(|d| d.1).collect(), std::mem::take(&mut current)));
            }
            _ => {}
        }
    }
    if frames.len() != 201 {
        return Err(format!("This does not look like The Idiot Test (expected 201 frames, found {}).", frames.len()));
    }
    log(format!("{} screens, {} buttons, {} pictures in the SWF", frames.len(), lib.buttons.len(), lib.bitmaps.len()));

    // Draw one screen; `pressed` shows that button in its down state.
    let render = |objs: &[Placed], pressed: u32, view: M, w: u32| {
        let mut pm = sk::Pixmap::new(w, H).expect("pixmap");
        pm.fill(bg);
        for o in objs {
            let base = mul(view, o.m);
            if let Some(b) = lib.buttons.get(&o.id) {
                let state = if o.uid == pressed { ButtonState::DOWN } else { ButtonState::UP };
                let mut recs: Vec<_> = b.records.iter().filter(|r| r.states.contains(state)).collect();
                recs.sort_by_key(|r| r.depth);
                for r in recs { lib.character(&mut pm, r.id, mul(base, mat(&r.matrix))); }
            } else {
                lib.character(&mut pm, o.id, base);
            }
        }
        pm
    };
    let small: M = [0.03, 0.0, 0.0, 0.03, 0.0, 0.0]; // twips -> 0.6 pixel per stage pixel
    let zoomed: M = [0.05, 0.0, 0.0, 0.05, 0.0, 0.0]; // twips -> 1 pixel per stage pixel

    let mut pics: Vec<(u32, Vec<u8>)> = Vec::new(); // (width, data)
    let mut seen: HashMap<(u32, Vec<u8>), u16> = HashMap::new();
    let mut add = |w: u32, data: Vec<u8>| *seen.entry((w, data.clone())).or_insert_with(|| {
        pics.push((w, data));
        (pics.len() - 1) as u16
    });
    let mut out_frames = Vec::new();
    for (n, (objs, sc)) in frames.iter().enumerate() {
        let normal = add(W, rle(&render(objs, 0, small, W)));
        let zoom = add(ZW, rle(&render(objs, 0, zoomed, ZW)));
        let mut f = Vec::new();
        macro_rules! put { ($v:expr) => { f.extend_from_slice(&$v.to_le_bytes()) } }
        put!(normal);
        put!(zoom);
        put!(sc.goto.unwrap_or(NONE));
        // A frame without stop() keeps playing.
        put!(match sc.play { Some(false) => 0u16, Some(true) => 1, None => 2 });
        let mut buttons = Vec::new();
        for o in objs {
            let Some(b) = lib.buttons.get(&o.id) else { continue };
            let (mut press, mut release) = (NONE, NONE);
            for a in &b.actions {
                let s = script(a.action_data);
                let Some(t) = s.goto else { continue };
                if a.conditions.contains(ButtonActionCondition::OVER_UP_TO_OVER_DOWN) { press = t; }
                if a.conditions.contains(ButtonActionCondition::OVER_DOWN_TO_OVER_UP) { release = t; }
            }
            // The touch area is exactly the button's "hit" shape.
            let mut mask = sk::Pixmap::new(W, H).expect("pixmap");
            for r in b.records.iter().filter(|r| r.states.contains(ButtonState::HIT_TEST)) {
                lib.character(&mut mask, r.id, mul(mul(small, o.m), mat(&r.matrix)));
            }
            let lit: Vec<(u32, u32)> = mask.pixels().iter().enumerate().filter(|(_, p)| p.alpha() > 60)
                .map(|(i, _)| (i as u32 % W, i as u32 / W)).collect();
            if lit.is_empty() { continue; }
            let x0 = lit.iter().map(|p| p.0).min().unwrap();
            let y0 = lit.iter().map(|p| p.1).min().unwrap();
            let bw = lit.iter().map(|p| p.0).max().unwrap() - x0 + 1;
            let bh = lit.iter().map(|p| p.1).max().unwrap() - y0 + 1;
            let down = render(objs, o.uid, small, W);
            let mut record = Vec::new();
            record.extend_from_slice(&o.uid.to_le_bytes());
            for v in [press, release, x0 as u16, y0 as u16, bw as u16, bh as u16] { record.extend_from_slice(&v.to_le_bytes()); }
            for y in y0..y0 + bh {
                for x in x0..x0 + bw { record.push((mask.pixel(x, y).unwrap().alpha() > 60) as u8); }
            }
            for y in y0..y0 + bh {
                for x in x0..x0 + bw {
                    let p = down.pixel(x, y).unwrap();
                    let c = ((p.red() as u16 >> 3) << 11) | ((p.green() as u16 >> 2) << 5) | (p.blue() as u16 >> 3);
                    record.extend_from_slice(&c.to_le_bytes());
                }
            }
            buttons.push(record);
        }
        put!(buttons.len() as u16);
        for b in buttons { f.extend_from_slice(&b); }
        out_frames.push(f);
        if n % 50 == 49 { log(format!("{} screens drawn...", n + 1)); }
    }

    let mut o = b"IDT1".to_vec();
    o.extend_from_slice(&(out_frames.len() as u32).to_le_bytes());
    o.extend_from_slice(&(pics.len() as u32).to_le_bytes());
    for (w, data) in &pics {
        o.extend_from_slice(&w.to_le_bytes());
        o.extend_from_slice(&(data.len() as u32).to_le_bytes());
        o.extend_from_slice(data);
    }
    for f in &out_frames {
        o.extend_from_slice(&(f.len() as u32).to_le_bytes());
        o.extend_from_slice(f);
    }
    Ok(o)
}
