//! Vector Windows enhanced metafile (EMF) of a figure — the picture Word and
//! PowerPoint show sharp for an embedded StokesForge object (#579, lot L2).
//!
//! Like the PDF and the PNG, this module draws nothing itself: it takes the SVG
//! document already produced (text as outlines, so no font is needed to play the
//! file back), re-parses it with the `usvg` of `resvg` and writes the tree as
//! GDI records. Pure Rust, no Windows call, so it runs and is tested on Linux.
//!
//! # Size and units
//!
//! The header's `rclFrame` is **exactly** the figure in 0.01 mm
//! (`points x 2540 / 72`, rounded once), never rounded to screen pixels: a
//! container sizes the object from that frame. Coordinates are written in whole
//! units of `k x 0.01 mm` (about 35 per point for `k = 1`, never fewer than 20
//! per point up to a figure of 850 pt); `k` grows only for a larger figure, so
//! that every coordinate stays within 16 bits where `GetWinMetaFileBits` (the
//! conversion Word asks for) can scale it down. The reference device of the
//! header (`szlDevice` over `szlMillimeters`) is exactly that unit, so a player
//! computes the same size from the frame as from the device fields. Y points
//! down, as in GDI's default mapping: nothing is flipped.
//!
//! # What is written
//!
//! * paths (lines, quadratics raised to cubics, cubics) as GDI paths, filled
//!   with the even-odd or winding rule (`EMR_FILLPATH`), stroked with a
//!   geometric pen (`EMR_EXTCREATEPEN`: width, caps, joins, miter limit,
//!   dashes) — all transforms are flattened into the points, the stroke width is
//!   scaled with them;
//! * clip paths as `EMR_SELECTCLIPPATH` inside `EMR_SAVEDC` / `EMR_RESTOREDC`;
//! * raster images and embedded SVG images as `EMR_STRETCHDIBITS` (rendered by
//!   `resvg` and blended with white: a DIB has no alpha);
//! * a group's opacity is multiplied into its children.
//!
//! GDI has **no alpha**: a translucent colour is blended with white, and a
//! fully transparent fill draws nothing, so a figure with a transparent
//! background stays transparent. One exception: the rectangle marked
//! [`crate::export::HIT_AREA_ID`] (#646), written behind a figure without a
//! background so that Office selects it anywhere, is filled over the whole
//! frame with the stock null brush and pen (`NULL_BRUSH`, `NULL_PEN`): it
//! covers the frame as a hit target and shows nothing, never a white blend. A gradient or a pattern is replaced by its
//! average colour (a pattern by a mid grey); masks and filters are ignored.
//! None of these ever fails the export.
//!
//! Brushes and pens: a new colour creates a new object, selects it and deletes
//! the previous one (its handle is then reused), so a heat map of thousands of
//! colours never grows the handle table; inside a saved state (a clip) the
//! deletion waits for the top level, since `RestoreDC` selects what was selected
//! when the state was saved. Every object created is deleted before the end of
//! file.

use resvg::usvg::tiny_skia_path::{PathSegment, Point, Transform};
use resvg::usvg::{self, Node, Paint};

use crate::pdf::ensure_embedded_fallback;

/// Largest EMF written (the caller then goes without a picture).
pub const MAX_EMF_BYTES: usize = 32 * 1024 * 1024;

/// Largest coordinate written (what `GetWinMetaFileBits` can still scale).
const MAX_COORDINATE: f64 = 30_000.0;
/// 0.01 mm per point: `2540 / 72`.
const HUNDREDTHS_MM_PER_POINT: f64 = 2540.0 / 72.0;
/// Largest side, in pixels, of a bitmap written for an image.
const MAX_IMAGE_SIDE: f64 = 2048.0;
/// Most dash entries a pen is given.
const MAX_DASH_ENTRIES: usize = 16;

/// What can go wrong making an EMF.
#[derive(Debug, thiserror::Error)]
pub enum EmfError {
    /// `usvg` could not re-parse the document.
    #[error("could not re-read the SVG with usvg: {0}")]
    Parse(String),
    /// The figure has no usable size (zero, negative or not finite).
    #[error("invalid figure size")]
    InvalidSize,
    /// The metafile would exceed [`MAX_EMF_BYTES`].
    #[error("the metafile is larger than {limit} bytes")]
    TooLarge {
        /// The bound that was reached.
        limit: usize,
    },
}

/// The EMF of an already composed SVG document (text as outlines), one SVG unit
/// being one point.
pub fn document_to_emf(document: &str) -> Result<Vec<u8>, EmfError> {
    let tree = parse(document)?;
    let size = tree.size();
    write_tree(&tree, (f64::from(size.width()), f64::from(size.height())))
}

/// [`document_to_emf`] for a figure whose size in points is given: the frame
/// is exactly `size_pt` whatever the SVG's own units are.
pub fn document_to_emf_sized(document: &str, size_pt: (f64, f64)) -> Result<Vec<u8>, EmfError> {
    let tree = parse(document)?;
    write_tree(&tree, size_pt)
}

fn parse(document: &str) -> Result<usvg::Tree, EmfError> {
    let mut options = usvg::Options::default();
    options.fontdb_mut().load_system_fonts();
    ensure_embedded_fallback(options.fontdb_mut());
    usvg::Tree::from_str(document, &options).map_err(|err| EmfError::Parse(err.to_string()))
}

// ---- Record numbers of [MS-EMF] -------------------------------------------

const EMR_HEADER: u32 = 1;
const EMR_POLYBEZIERTO: u32 = 5;
const EMR_POLYLINETO: u32 = 6;
const EMR_EOF: u32 = 14;
const EMR_SETBKMODE: u32 = 18;
const EMR_SETPOLYFILLMODE: u32 = 19;
const EMR_MOVETOEX: u32 = 27;
const EMR_SAVEDC: u32 = 33;
const EMR_RESTOREDC: u32 = 34;
const EMR_SELECTOBJECT: u32 = 37;
const EMR_CREATEBRUSHINDIRECT: u32 = 39;
const EMR_DELETEOBJECT: u32 = 40;
const EMR_SETMITERLIMIT: u32 = 58;
const EMR_BEGINPATH: u32 = 59;
const EMR_ENDPATH: u32 = 60;
const EMR_CLOSEFIGURE: u32 = 61;
const EMR_FILLPATH: u32 = 62;
const EMR_STROKEPATH: u32 = 64;
const EMR_SELECTCLIPPATH: u32 = 67;
const EMR_STRETCHDIBITS: u32 = 81;
const EMR_EXTCREATEPEN: u32 = 95;

const TRANSPARENT: u32 = 1;
const ALTERNATE: u32 = 1;
const WINDING: u32 = 2;
const RGN_AND: u32 = 1;
const STOCK_WHITE_BRUSH: u32 = 0x8000_0000;
const STOCK_NULL_BRUSH: u32 = 0x8000_0005;
const STOCK_BLACK_PEN: u32 = 0x8000_0007;
const STOCK_NULL_PEN: u32 = 0x8000_0008;
const PS_GEOMETRIC: u32 = 0x0001_0000;
const PS_USERSTYLE: u32 = 7;
const PS_ENDCAP_SQUARE: u32 = 0x0100;
const PS_ENDCAP_FLAT: u32 = 0x0200;
const PS_JOIN_BEVEL: u32 = 0x1000;
const PS_JOIN_MITER: u32 = 0x2000;
const SRCCOPY: u32 = 0x00CC_0020;

/// Size of the header record written (the version with the micrometre fields).
const HEADER_BYTES: usize = 108;

#[derive(Clone, PartialEq)]
struct PenKey {
    rgb: u32,
    width: i32,
    flags: u32,
    dashes: Vec<u32>,
}

/// An RGB colour as the `COLORREF` of GDI.
fn colorref(rgb: (u8, u8, u8)) -> u32 {
    u32::from(rgb.0) | (u32::from(rgb.1) << 8) | (u32::from(rgb.2) << 16)
}

/// The colour and the alpha of a paint: a gradient is replaced by the mean of its
/// stops, a pattern by a mid grey.
fn paint_color(paint: &Paint) -> ((u8, u8, u8), f32) {
    let mean = |stops: &[usvg::Stop]| {
        if stops.is_empty() {
            return ((128, 128, 128), 1.0);
        }
        let n = stops.len() as f32;
        let (mut r, mut g, mut b, mut a) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for stop in stops {
            r += f32::from(stop.color().red);
            g += f32::from(stop.color().green);
            b += f32::from(stop.color().blue);
            a += stop.opacity().get();
        }
        (
            ((r / n) as u8, (g / n) as u8, (b / n) as u8),
            (a / n).clamp(0.0, 1.0),
        )
    };
    match paint {
        Paint::Color(c) => ((c.red, c.green, c.blue), 1.0),
        Paint::LinearGradient(g) => mean(g.stops()),
        Paint::RadialGradient(g) => mean(g.stops()),
        Paint::Pattern(_) => ((128, 128, 128), 1.0),
    }
}

/// `rgb` seen through `alpha` over white. `None` when nothing is visible.
fn over_white(rgb: (u8, u8, u8), alpha: f32) -> Option<(u8, u8, u8)> {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return None;
    }
    let mix = |c: u8| (f32::from(c) * alpha + 255.0 * (1.0 - alpha)).round() as u8;
    Some((mix(rgb.0), mix(rgb.1), mix(rgb.2)))
}

struct Emitter {
    out: Vec<u8>,
    records: u32,
    /// Device (1 unit = `k` hundredths of a millimetre) per SVG unit.
    sx: f64,
    sy: f64,
    overflow: bool,
    limit: usize,
    // Created objects and what is selected.
    /// Next never used handle (0 is reserved), and the ones free again.
    next_handle: u32,
    free: Vec<u32>,
    /// Retired inside a saved state: deleted once back at the top level.
    pending: Vec<u32>,
    brush_live: Option<(u32, u32)>,
    pen_live: Option<(u32, PenKey)>,
    brush_selected: bool,
    pen_selected: bool,
    fill_mode: Option<u32>,
    miter: Option<u32>,
    saved: u32,
}

impl Emitter {
    fn record(&mut self, kind: u32, body: &[u8]) {
        let size = 8 + body.len().div_ceil(4) * 4;
        if self.out.len() + size > self.limit {
            self.overflow = true;
            return;
        }
        self.out.extend_from_slice(&kind.to_le_bytes());
        self.out.extend_from_slice(&(size as u32).to_le_bytes());
        self.out.extend_from_slice(body);
        self.out.resize(self.out.len() + (size - 8 - body.len()), 0);
        self.records += 1;
    }

    fn words(&mut self, kind: u32, words: &[u32]) {
        let mut body = Vec::with_capacity(words.len() * 4);
        for w in words {
            body.extend_from_slice(&w.to_le_bytes());
        }
        self.record(kind, &body);
    }

    fn alloc(&mut self) -> u32 {
        self.free.pop().unwrap_or_else(|| {
            self.next_handle += 1;
            self.next_handle - 1
        })
    }

    /// The object is no longer selected. A `RestoreDC` could select it again
    /// while a state saved before is popped, so it is deleted only at the top level.
    fn retire(&mut self, handle: u32) {
        self.pending.push(handle);
        self.flush();
    }

    fn flush(&mut self) {
        if self.saved == 0 {
            for handle in std::mem::take(&mut self.pending) {
                self.words(EMR_DELETEOBJECT, &[handle]);
                self.free.push(handle);
            }
        }
    }

    /// Forgets what a `RestoreDC` may have changed.
    fn forget_state(&mut self) {
        self.brush_selected = false;
        self.pen_selected = false;
        self.fill_mode = None;
        self.miter = None;
    }

    fn set_fill_mode(&mut self, mode: u32) {
        if self.fill_mode != Some(mode) {
            self.words(EMR_SETPOLYFILLMODE, &[mode]);
            self.fill_mode = Some(mode);
        }
    }

    fn select_brush(&mut self, rgb: (u8, u8, u8)) {
        let color = colorref(rgb);
        if let Some((_, live)) = self.brush_live {
            if live == color {
                if !self.brush_selected {
                    let handle = self.brush_live.map_or(0, |(h, _)| h);
                    self.words(EMR_SELECTOBJECT, &[handle]);
                    self.brush_selected = true;
                    self.flush();
                }
                return;
            }
        }
        let handle = self.alloc();
        self.words(EMR_CREATEBRUSHINDIRECT, &[handle, 0, color, 0]);
        self.words(EMR_SELECTOBJECT, &[handle]);
        self.brush_selected = true;
        if let Some((old, _)) = self.brush_live.replace((handle, color)) {
            self.retire(old);
        }
    }

    fn select_pen(&mut self, key: PenKey, miter_limit: f32) {
        // MS-EMF: the miter limit is an unsigned integer (real GDI refuses a float).
        let miter = miter_limit.max(1.0).round() as u32;
        if self.miter != Some(miter) {
            self.words(EMR_SETMITERLIMIT, &[miter]);
            self.miter = Some(miter);
        }
        if let Some((handle, live)) = &self.pen_live {
            if *live == key {
                if !self.pen_selected {
                    let handle = *handle;
                    self.words(EMR_SELECTOBJECT, &[handle]);
                    self.pen_selected = true;
                    self.flush();
                }
                return;
            }
        }
        let handle = self.alloc();
        // EMR_EXTCREATEPEN: handle, offBmi, cbBmi, offBits, cbBits, then the
        // EXTLOGPEN (style, width, brush style, colour, hatch, entries, entries).
        let mut words = vec![
            handle,
            0,
            0,
            0,
            0,
            key.flags,
            key.width as u32,
            0,
            key.rgb,
            0,
            key.dashes.len() as u32,
        ];
        words.extend_from_slice(&key.dashes);
        // A pen without style entries still carries the one-entry array of the
        // structure.
        if key.dashes.is_empty() {
            words.push(0);
        }
        self.words(EMR_EXTCREATEPEN, &words);
        self.words(EMR_SELECTOBJECT, &[handle]);
        self.pen_selected = true;
        if let Some((old, _)) = self.pen_live.replace((handle, key)) {
            self.retire(old);
        }
    }

    /// The end of the file: stock objects selected, every object deleted.
    fn finish(&mut self) {
        while self.saved > 0 {
            self.words(EMR_RESTOREDC, &[(-1i32) as u32]);
            self.saved -= 1;
        }
        self.words(EMR_SELECTOBJECT, &[STOCK_BLACK_PEN]);
        self.words(EMR_SELECTOBJECT, &[STOCK_WHITE_BRUSH]);
        for handle in [
            self.pen_live.take().map(|(h, _)| h),
            self.brush_live.take().map(|(h, _)| h),
        ]
        .into_iter()
        .flatten()
        {
            self.pending.push(handle);
        }
        self.flush();
        // EMR_EOF: no palette; the record is 20 bytes and says so twice.
        self.words(EMR_EOF, &[0, 16, 20]);
    }
}

/// One path of the figure in device units.
struct DevicePath {
    commands: Vec<DeviceSegment>,
}

enum DeviceSegment {
    Move([i32; 2]),
    Lines(Vec<[i32; 2]>),
    Curves(Vec<[i32; 2]>),
    Close,
}

fn round_unit(v: f64) -> i32 {
    v.round().clamp(-MAX_COORDINATE * 4.0, MAX_COORDINATE * 4.0) as i32
}

/// The path mapped by `ts` and the unit scale. `None` when empty.
fn device_path(
    data: &usvg::tiny_skia_path::Path,
    ts: Transform,
    sx: f64,
    sy: f64,
) -> Option<DevicePath> {
    let map = |p: Point| -> (f64, f64) {
        let x = f64::from(ts.sx) * f64::from(p.x)
            + f64::from(ts.kx) * f64::from(p.y)
            + f64::from(ts.tx);
        let y = f64::from(ts.ky) * f64::from(p.x)
            + f64::from(ts.sy) * f64::from(p.y)
            + f64::from(ts.ty);
        (x * sx, y * sy)
    };
    let pt = |q: (f64, f64)| [round_unit(q.0), round_unit(q.1)];
    let mut commands: Vec<DeviceSegment> = Vec::new();
    let mut start = (0.0, 0.0);
    let mut current = (0.0, 0.0);
    let mut open = false;
    let push_line = |commands: &mut Vec<DeviceSegment>, p: [i32; 2]| {
        if let Some(DeviceSegment::Lines(v)) = commands.last_mut() {
            v.push(p);
        } else {
            commands.push(DeviceSegment::Lines(vec![p]));
        }
    };
    let push_curve = |commands: &mut Vec<DeviceSegment>, c: [[i32; 2]; 3]| {
        if let Some(DeviceSegment::Curves(v)) = commands.last_mut() {
            v.extend_from_slice(&c);
        } else {
            commands.push(DeviceSegment::Curves(c.to_vec()));
        }
    };
    for segment in data.segments() {
        match segment {
            PathSegment::MoveTo(p) => {
                let q = map(p);
                commands.push(DeviceSegment::Move(pt(q)));
                start = q;
                current = q;
                open = true;
            }
            PathSegment::LineTo(p) => {
                if !open {
                    commands.push(DeviceSegment::Move(pt(current)));
                    open = true;
                }
                let q = map(p);
                push_line(&mut commands, pt(q));
                current = q;
            }
            PathSegment::QuadTo(c, p) => {
                if !open {
                    commands.push(DeviceSegment::Move(pt(current)));
                    open = true;
                }
                let (c, q) = (map(c), map(p));
                // A quadratic raised to a cubic: two thirds of the way to the
                // control point from each end.
                let c1 = (
                    current.0 + 2.0 / 3.0 * (c.0 - current.0),
                    current.1 + 2.0 / 3.0 * (c.1 - current.1),
                );
                let c2 = (q.0 + 2.0 / 3.0 * (c.0 - q.0), q.1 + 2.0 / 3.0 * (c.1 - q.1));
                push_curve(&mut commands, [pt(c1), pt(c2), pt(q)]);
                current = q;
            }
            PathSegment::CubicTo(c1, c2, p) => {
                if !open {
                    commands.push(DeviceSegment::Move(pt(current)));
                    open = true;
                }
                let (c1, c2, q) = (map(c1), map(c2), map(p));
                push_curve(&mut commands, [pt(c1), pt(c2), pt(q)]);
                current = q;
            }
            PathSegment::Close => {
                commands.push(DeviceSegment::Close);
                current = start;
                open = false;
            }
        }
    }
    let drawn = commands
        .iter()
        .any(|c| matches!(c, DeviceSegment::Lines(_) | DeviceSegment::Curves(_)));
    drawn.then_some(DevicePath { commands })
}

impl Emitter {
    /// `BeginPath` ... `EndPath` around the segments of `path`.
    fn path_body(&mut self, path: &DevicePath) {
        for command in &path.commands {
            match command {
                DeviceSegment::Move(p) => {
                    self.words(EMR_MOVETOEX, &[p[0] as u32, p[1] as u32]);
                }
                DeviceSegment::Close => self.words(EMR_CLOSEFIGURE, &[]),
                DeviceSegment::Lines(points) => self.poly(EMR_POLYLINETO, points),
                DeviceSegment::Curves(points) => self.poly(EMR_POLYBEZIERTO, points),
            }
        }
    }

    fn poly(&mut self, kind: u32, points: &[[i32; 2]]) {
        let bounds = points
            .iter()
            .fold([i32::MAX, i32::MAX, i32::MIN, i32::MIN], |b, p| {
                [
                    b[0].min(p[0]),
                    b[1].min(p[1]),
                    b[2].max(p[0]),
                    b[3].max(p[1]),
                ]
            });
        let mut words: Vec<u32> = bounds.iter().map(|v| *v as u32).collect();
        words.push(points.len() as u32);
        for p in points {
            words.push(p[0] as u32);
            words.push(p[1] as u32);
        }
        self.words(kind, &words);
    }

    fn fill(&mut self, path: &DevicePath, rgb: (u8, u8, u8), even_odd: bool) {
        self.select_brush(rgb);
        self.set_fill_mode(if even_odd { ALTERNATE } else { WINDING });
        self.words(EMR_BEGINPATH, &[]);
        self.path_body(path);
        self.words(EMR_ENDPATH, &[]);
        self.words(EMR_FILLPATH, &[0, 0, 0, 0]);
    }

    /// The hit rectangle of #646: the whole frame filled with the stock null
    /// brush and pen, so that nothing is drawn. The selected brush and pen
    /// are forgotten, for the next real fill or stroke to select its own.
    fn hit_area(&mut self, path: &DevicePath) {
        self.words(EMR_SELECTOBJECT, &[STOCK_NULL_BRUSH]);
        self.words(EMR_SELECTOBJECT, &[STOCK_NULL_PEN]);
        self.brush_selected = false;
        self.pen_selected = false;
        self.words(EMR_BEGINPATH, &[]);
        self.path_body(path);
        self.words(EMR_ENDPATH, &[]);
        self.words(EMR_FILLPATH, &[0, 0, 0, 0]);
    }

    fn stroke(&mut self, path: &DevicePath, key: PenKey, miter_limit: f32) {
        self.select_pen(key, miter_limit);
        self.words(EMR_BEGINPATH, &[]);
        self.path_body(path);
        self.words(EMR_ENDPATH, &[]);
        self.words(EMR_STROKEPATH, &[0, 0, 0, 0]);
    }
}

struct Walker {
    emitter: Emitter,
}

impl Walker {
    fn group(&mut self, group: &usvg::Group, parent: Transform, alpha: f32) {
        let ts = parent.pre_concat(group.transform());
        let alpha = alpha * group.opacity().get();
        let clipped = group.clip_path().is_some();
        if let Some(clip) = group.clip_path() {
            self.emitter.words(EMR_SAVEDC, &[]);
            self.emitter.saved += 1;
            if !self.clip(clip, ts) {
                // An empty clip hides everything.
                self.emitter.words(EMR_RESTOREDC, &[(-1i32) as u32]);
                self.emitter.saved -= 1;
                self.emitter.forget_state();
                return;
            }
        }
        for node in group.children() {
            self.node(node, ts, alpha);
        }
        if clipped {
            self.emitter.words(EMR_RESTOREDC, &[(-1i32) as u32]);
            self.emitter.saved -= 1;
            self.emitter.forget_state();
        }
    }

    /// Selects the clip path as the clip region. `false` when it has no area.
    fn clip(&mut self, clip: &usvg::ClipPath, ts: Transform) -> bool {
        let clip_ts = ts.pre_concat(clip.transform());
        let mut paths = Vec::new();
        let mut even_odd = false;
        collect_clip_paths(
            clip.root(),
            clip_ts,
            &mut paths,
            &mut even_odd,
            self.emitter.sx,
            self.emitter.sy,
        );
        if paths.is_empty() {
            return false;
        }
        self.emitter
            .set_fill_mode(if even_odd { ALTERNATE } else { WINDING });
        self.emitter.words(EMR_BEGINPATH, &[]);
        for path in &paths {
            self.emitter.path_body(path);
        }
        self.emitter.words(EMR_ENDPATH, &[]);
        self.emitter.words(EMR_SELECTCLIPPATH, &[RGN_AND]);
        match clip.clip_path() {
            Some(inner) => self.clip(inner, ts),
            None => true,
        }
    }

    fn node(&mut self, node: &Node, ts: Transform, alpha: f32) {
        match node {
            Node::Group(group) => self.group(group, ts, alpha),
            Node::Path(path) => self.path(path, ts, alpha),
            Node::Text(text) => self.group(text.flattened(), ts, alpha),
            Node::Image(image) => self.image(node, image, alpha),
        }
    }

    fn path(&mut self, path: &usvg::Path, ts: Transform, alpha: f32) {
        if !path.is_visible() {
            return;
        }
        let Some(device) = device_path(path.data(), ts, self.emitter.sx, self.emitter.sy) else {
            return;
        };
        if path.id() == crate::export::HIT_AREA_ID {
            // Its fill is fully transparent, which draws nothing below: the
            // marked rectangle is written with the stock null objects instead.
            self.emitter.hit_area(&device);
            return;
        }
        let stroke_first = path.paint_order() == usvg::PaintOrder::StrokeAndFill;
        for step in 0..2 {
            let stroking = (step == 0) == stroke_first;
            if stroking {
                if let Some(stroke) = path.stroke() {
                    self.stroke_path(&device, stroke, ts, alpha);
                }
            } else if let Some(fill) = path.fill() {
                let (rgb, own) = paint_color(fill.paint());
                if let Some(rgb) = over_white(rgb, own * fill.opacity().get() * alpha) {
                    self.emitter
                        .fill(&device, rgb, fill.rule() == usvg::FillRule::EvenOdd);
                }
            }
        }
    }

    fn stroke_path(
        &mut self,
        device: &DevicePath,
        stroke: &usvg::Stroke,
        ts: Transform,
        alpha: f32,
    ) {
        let (rgb, own) = paint_color(stroke.paint());
        let Some(rgb) = over_white(rgb, own * stroke.opacity().get() * alpha) else {
            return;
        };
        // The width scales with the transforms, a non-uniform one on average.
        let det = (f64::from(ts.sx) * f64::from(ts.sy) - f64::from(ts.kx) * f64::from(ts.ky)).abs();
        let scale = det.sqrt() * (self.emitter.sx * self.emitter.sy).sqrt();
        let width = round_unit(f64::from(stroke.width().get()) * scale).max(1);
        let mut flags = PS_GEOMETRIC;
        flags |= match stroke.linecap() {
            usvg::LineCap::Butt => PS_ENDCAP_FLAT,
            usvg::LineCap::Square => PS_ENDCAP_SQUARE,
            usvg::LineCap::Round => 0,
        };
        flags |= match stroke.linejoin() {
            usvg::LineJoin::Round => 0,
            usvg::LineJoin::Bevel => PS_JOIN_BEVEL,
            usvg::LineJoin::Miter | usvg::LineJoin::MiterClip => PS_JOIN_MITER,
        };
        let mut dashes: Vec<u32> = Vec::new();
        if let Some(list) = stroke.dasharray() {
            for entry in list.iter().take(MAX_DASH_ENTRIES) {
                dashes.push(round_unit(f64::from(*entry) * scale).max(1) as u32);
            }
            // An odd count would not be read as on / off pairs.
            if dashes.len() % 2 == 1 {
                dashes.pop();
            }
        }
        if !dashes.is_empty() {
            flags |= PS_USERSTYLE;
        }
        let key = PenKey {
            rgb: colorref(rgb),
            width,
            flags,
            dashes,
        };
        self.emitter.stroke(device, key, stroke.miterlimit().get());
    }

    fn image(&mut self, node: &Node, image: &usvg::Image, alpha: f32) {
        if !image.is_visible() || alpha <= 0.0 {
            return;
        }
        let Some(bbox) = node.abs_layer_bounding_box() else {
            return;
        };
        let (w, h) = (f64::from(bbox.width()), f64::from(bbox.height()));
        let zoom = (MAX_IMAGE_SIDE / w.max(h)).min(3.0);
        let (pw, ph) = (
            (w * zoom).ceil().max(1.0) as u32,
            (h * zoom).ceil().max(1.0) as u32,
        );
        let Some(mut pixmap) = resvg::tiny_skia::Pixmap::new(pw, ph) else {
            return;
        };
        // `render_node` moves the node's own coordinates by the box's origin
        // after the transform it is given; what is wanted is the node's
        // absolute transform, then the zoom, the box at the pixmap's origin.
        use resvg::tiny_skia::Transform as Ts;
        let (bx, by) = (bbox.x(), bbox.y());
        let transform = Ts::from_scale(zoom as f32, zoom as f32)
            .pre_concat(Ts::from_translate(-bx, -by))
            .pre_concat(node.abs_transform())
            .pre_concat(Ts::from_translate(bx, by));
        if resvg::render_node(node, transform, &mut pixmap.as_mut()).is_none() {
            return;
        }
        // Bottom-up 24-bit rows, blended with white, padded to 4 bytes.
        let row = (pw as usize * 3).div_ceil(4) * 4;
        let mut bits = vec![0u8; row * ph as usize];
        for y in 0..ph as usize {
            for x in 0..pw as usize {
                let p = pixmap.pixels()[y * pw as usize + x];
                let a = f32::from(p.alpha()) / 255.0 * alpha;
                // `tiny_skia` stores premultiplied colours.
                let blend = |c: u8| {
                    let c = f32::from(c) / 255.0 * (alpha);
                    ((c + (1.0 - a)) * 255.0).round().clamp(0.0, 255.0) as u8
                };
                let at = (ph as usize - 1 - y) * row + x * 3;
                bits[at] = blend(p.blue());
                bits[at + 1] = blend(p.green());
                bits[at + 2] = blend(p.red());
            }
        }
        let (sx, sy) = (self.emitter.sx, self.emitter.sy);
        let (x0, y0) = (
            round_unit(f64::from(bbox.x()) * sx),
            round_unit(f64::from(bbox.y()) * sy),
        );
        let (x1, y1) = (
            round_unit(f64::from(bbox.right()) * sx),
            round_unit(f64::from(bbox.bottom()) * sy),
        );
        let mut body: Vec<u8> = Vec::new();
        let mut put = |v: u32| body.extend_from_slice(&v.to_le_bytes());
        for v in [x0, y0, x1, y1 - 1] {
            put(v as u32);
        }
        // Bounds, then dest, source, offsets, usage, rop, dest size.
        for v in [x0, y0, 0, 0, pw as i32, ph as i32] {
            put(v as u32);
        }
        for v in [80, 40, 120, bits.len() as u32, 0, SRCCOPY] {
            put(v);
        }
        put((x1 - x0) as u32);
        put((y1 - y0) as u32);
        // BITMAPINFOHEADER.
        for v in [40, pw, ph, 1 | (24 << 16), 0, bits.len() as u32, 0, 0, 0, 0] {
            put(v);
        }
        body.extend_from_slice(&bits);
        self.emitter.record(EMR_STRETCHDIBITS, &body);
    }
}

/// The paths of a clip path, in device units, and whether its rule is even-odd.
fn collect_clip_paths(
    group: &usvg::Group,
    parent: Transform,
    out: &mut Vec<DevicePath>,
    even_odd: &mut bool,
    sx: f64,
    sy: f64,
) {
    let ts = parent.pre_concat(group.transform());
    for node in group.children() {
        match node {
            Node::Group(g) => collect_clip_paths(g, ts, out, even_odd, sx, sy),
            Node::Path(path) => {
                if let Some(device) = device_path(path.data(), ts, sx, sy) {
                    if out.is_empty() {
                        *even_odd = path
                            .fill()
                            .is_some_and(|f| f.rule() == usvg::FillRule::EvenOdd);
                    }
                    out.push(device);
                }
            }
            Node::Text(text) => collect_clip_paths(text.flattened(), ts, out, even_odd, sx, sy),
            Node::Image(_) => {}
        }
    }
}

fn write_tree(tree: &usvg::Tree, size_pt: (f64, f64)) -> Result<Vec<u8>, EmfError> {
    write_tree_within(tree, size_pt, MAX_EMF_BYTES)
}

fn write_tree_within(
    tree: &usvg::Tree,
    size_pt: (f64, f64),
    limit: usize,
) -> Result<Vec<u8>, EmfError> {
    let (w_pt, h_pt) = size_pt;
    if !(w_pt.is_finite() && h_pt.is_finite() && w_pt > 0.0 && h_pt > 0.0) {
        return Err(EmfError::InvalidSize);
    }
    let svg_w = f64::from(tree.size().width());
    let svg_h = f64::from(tree.size().height());
    if !(svg_w > 0.0 && svg_h > 0.0) {
        return Err(EmfError::InvalidSize);
    }
    // The frame: the figure in 0.01 mm, rounded once.
    let frame_w = (w_pt * HUNDREDTHS_MM_PER_POINT).round();
    let frame_h = (h_pt * HUNDREDTHS_MM_PER_POINT).round();
    if frame_w < 1.0 || frame_h < 1.0 || frame_w > f64::from(i32::MAX) / 4.0 {
        return Err(EmfError::InvalidSize);
    }
    // Coordinates are whole units of `k` hundredths of a millimetre, with `k`
    // large enough for the figure to fit what a 16-bit conversion can scale.
    let k = (frame_w.max(frame_h) / MAX_COORDINATE).ceil().max(1.0);
    let units_w = (frame_w / k).round().max(1.0);
    let units_h = (frame_h / k).round().max(1.0);
    let sx = units_w / svg_w;
    let sy = units_h / svg_h;

    let mut walker = Walker {
        emitter: Emitter {
            out: Vec::new(),
            records: 0,
            sx,
            sy,
            overflow: false,
            limit,
            next_handle: 1,
            free: Vec::new(),
            pending: Vec::new(),
            brush_live: None,
            pen_live: None,
            brush_selected: false,
            pen_selected: false,
            fill_mode: None,
            miter: None,
            saved: 0,
        },
    };
    walker.emitter.out.resize(HEADER_BYTES, 0);
    walker.emitter.records = 1;
    walker.emitter.words(EMR_SETBKMODE, &[TRANSPARENT]);
    walker.group(tree.root(), Transform::identity(), 1.0);
    walker.emitter.finish();
    let mut emitter = walker.emitter;
    if emitter.overflow || emitter.out.len() > limit {
        return Err(EmfError::TooLarge { limit });
    }

    // The header, now that the counts are known.
    let total = emitter.out.len() as u32;
    let mut header: Vec<u32> = vec![EMR_HEADER, HEADER_BYTES as u32];
    // rclBounds (device units, inclusive) and rclFrame (0.01 mm).
    header.extend([
        0,
        0,
        (units_w as i32 - 1) as u32,
        (units_h as i32 - 1) as u32,
    ]);
    header.extend([0, 0, frame_w as u32, frame_h as u32]);
    header.push(0x464D_4520); // " EMF"
    header.push(0x0001_0000); // version
    header.push(total);
    header.push(emitter.records);
    header.push(emitter.next_handle); // nHandles (u16) and the reserved u16
    header.push(0); // nDescription
    header.push(0); // offDescription
    header.push(0); // nPalEntries
                    // The reference device is exactly one unit per pixel: 100 / k pixels per
                    // millimetre, whatever the figure.
    let kk = k as u32;
    header.extend([12_800, 7_200, 128 * kk, 72 * kk]);
    header.extend([0, 0, 0]); // cbPixelFormat, offPixelFormat, bOpenGL
    header.extend([128 * kk * 1000, 72 * kk * 1000]); // szlMicrometers
    debug_assert_eq!(header.len() * 4, HEADER_BYTES);
    for (i, word) in header.iter().enumerate() {
        emitter.out[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    Ok(emitter.out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCUMENT: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><path d="M0 0 L50 50 L0 50 L50 0 Z" fill="red"/></svg>"#;

    #[test]
    fn a_figure_over_the_bound_is_an_error_and_one_at_the_bound_is_not() {
        let tree = parse(DOCUMENT).expect("tree");
        let whole = write_tree_within(&tree, (100.0, 100.0), usize::MAX).expect("emf");
        assert!(matches!(
            write_tree_within(&tree, (100.0, 100.0), whole.len() - 1),
            Err(EmfError::TooLarge { limit }) if limit == whole.len() - 1
        ));
        assert_eq!(
            write_tree_within(&tree, (100.0, 100.0), whole.len()).expect("at the bound"),
            whole
        );
    }
}
