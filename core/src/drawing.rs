//! Draws the moving pictures Telegram keeps in ".tgs" files: Lottie, but only the part of it such files may use.
//! Everything is read into plain numbers once, so one picture after the other can be drawn quickly and by several
//! threads at the same time.

use serde_json::Value;
use std::time::Instant;
use tiny_skia::{
    BlendMode, Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Mask, MaskType, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Point, RadialGradient, Rect,
    Shader, SpreadMode, Stroke, StrokeDash, Transform,
};

type At = [f32; 2];

/// Scenes inside scenes. Nobody nests more, and a file that contains itself has to end somewhere.
const DEEPEST: usize = 8;

fn num(v: &Value, or: f32) -> f32 {
    v.as_f64().map_or(or, |n| n as f32)
}

fn yes(v: &Value) -> bool {
    v.as_bool().unwrap_or(false) || v.as_i64() == Some(1)
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// How a value goes from one key to the next: x1, y1, x2 and y2 of the curve.
type Ease = [f32; 4];

fn eased(e: &Ease, x: f32) -> f32 {
    let [x1, y1, x2, y2] = *e;
    if x <= 0. || x >= 1. || (x1 == y1 && x2 == y2) {
        return x.clamp(0., 1.);
    }
    let curve = |a: f32, b: f32, t: f32| ((1. - 3. * b + 3. * a) * t + (3. * b - 6. * a)) * t * t + 3. * a * t;
    let (mut low, mut high, mut t) = (0., 1., x);
    for _ in 0..14 {
        let off = curve(x1, x2, t) - x;
        if off.abs() < 1e-4 {
            break;
        }
        if off > 0. { high = t } else { low = t }
        t = (low + high) / 2.;
    }
    curve(y1, y2, t)
}

#[derive(Debug, Default)]
struct Key {
    at: f32,
    from: Vec<f32>,
    to: Vec<f32>,
    /// One for all numbers, or one for each. Empty when the value waits and then jumps.
    ease: Vec<Ease>,
    /// The points of a bent way, each with how much of the way lies behind it.
    way: Vec<(f32, At)>,
}

/// A number, a point, a colour or an outline that may change with time.
#[derive(Debug, Default)]
struct Prop(Vec<Key>);

impl Prop {
    fn read(v: &Value, flat: fn(&Value) -> Vec<f32>) -> Self {
        let keys = list(&v["k"]);
        if !keys.first().is_some_and(|k| k.is_object() && !k["t"].is_null()) {
            return Self(if v["k"].is_null() { vec![] } else { vec![Key { from: flat(&v["k"]), ..Default::default() }] });
        }
        let mut all: Vec<Key> = Vec::with_capacity(keys.len());
        for (i, k) in keys.iter().enumerate() {
            let mut from = flat(&k["s"]);
            if from.is_empty() {
                // The last key often says only when it is.
                from = all.last().map(|b: &Key| b.to.clone()).unwrap_or_default();
            }
            let next = keys.get(i + 1);
            let mut to = flat(&k["e"]);
            if to.is_empty() {
                to = next.map(|n| flat(&n["s"])).unwrap_or_default();
            }
            if to.len() != from.len() {
                to = from.clone();
            }
            let part = |v: &Value, i: usize, or: f32| v.as_array().map_or_else(|| num(v, or), |a| a.get(i).or(a.first()).map_or(or, |v| num(v, or)));
            let many = list(&k["i"]["x"]).len().max(list(&k["o"]["x"]).len()).max(1);
            let ease = if yes(&k["h"]) {
                vec![]
            } else {
                (0..many).map(|n| [part(&k["o"]["x"], n, 0.).clamp(0., 1.), part(&k["o"]["y"], n, 0.), part(&k["i"]["x"], n, 1.).clamp(0., 1.), part(&k["i"]["y"], n, 1.)]).collect()
            };
            let (out, into) = (flat(&k["to"]), flat(&k["ti"]));
            let way = if out.len() > 1 && into.len() > 1 && from.len() > 1 && out.iter().chain(&into).any(|n| *n != 0.) {
                let (a, d) = ([from[0], from[1]], [to[0], to[1]]);
                let curve = [a, [a[0] + out[0], a[1] + out[1]], [d[0] + into[0], d[1] + into[1]], d];
                let mut way: Vec<(f32, At)> = lengths(&curve, 32);
                let all = way.last().map_or(0., |w| w.0);
                way.iter_mut().for_each(|w| w.0 = if all > 0. { w.0 / all } else { 1. });
                way
            } else {
                vec![]
            };
            all.push(Key { at: num(&k["t"], 0.), from, to, ease, way });
        }
        Self(all)
    }

    fn numbers(v: &Value) -> Self {
        Self::read(v, |v| v.as_array().map_or_else(|| v.as_f64().map(|n| n as f32).into_iter().collect(), |a| a.iter().map(|n| num(n, 0.)).collect()))
    }

    /// An outline is three points for each corner: where it is, and the two handles of its curve.
    fn outline(v: &Value) -> Self {
        Self::read(v, |v| {
            let v = v.get(0).unwrap_or(v);
            let (at, into, out) = (list(&v["v"]), list(&v["i"]), list(&v["o"]));
            (0..at.len()).flat_map(|n| [&at[n], into.get(n).unwrap_or(&Value::Null), out.get(n).unwrap_or(&Value::Null)].into_iter().flat_map(|p| [num(&p[0], 0.), num(&p[1], 0.)])).collect()
        })
    }

    fn put(&self, frame: f32, out: &mut [f32]) {
        let Some(first) = self.0.first() else { return };
        let copy = |from: &[f32], out: &mut [f32]| out.iter_mut().zip(from).for_each(|(o, n)| *o = *n);
        let i = self.0.partition_point(|k| k.at <= frame);
        if i == 0 {
            return copy(&first.from, out);
        }
        let k = &self.0[i - 1];
        let Some(next) = self.0.get(i).filter(|_| !k.ease.is_empty()) else { return copy(&k.from, out) };
        let x = (frame - k.at) / (next.at - k.at);
        let t = eased(&k.ease[0], x);
        if !k.way.is_empty() {
            let n = k.way.partition_point(|w| w.0 < t).clamp(1, k.way.len() - 1);
            let (a, b) = (k.way[n - 1], k.way[n]);
            let t = if b.0 > a.0 { (t - a.0) / (b.0 - a.0) } else { 0. };
            return copy(&[mix(a.1[0], b.1[0], t), mix(a.1[1], b.1[1], t)], out);
        }
        for (n, o) in out.iter_mut().enumerate().take(k.from.len()) {
            let t = match k.ease.get(n) {
                Some(e) if n > 0 => eased(e, x),
                _ => t,
            };
            *o = mix(k.from[n], k.to[n], t);
        }
    }

    fn get<const N: usize>(&self, frame: f32, or: [f32; N]) -> [f32; N] {
        let mut out = or;
        self.put(frame, &mut out);
        out
    }

    fn one(&self, frame: f32, or: f32) -> f32 {
        self.get(frame, [or])[0]
    }

    fn all(&self, frame: f32) -> Vec<f32> {
        let mut out = vec![0.; self.0.first().map_or(0, |k| k.from.len())];
        self.put(frame, &mut out);
        out
    }
}

fn along(c: &[At; 4], t: f32) -> At {
    let u = 1. - t;
    let of = |n: usize| u * u * u * c[0][n] + 3. * u * u * t * c[1][n] + 3. * u * t * t * c[2][n] + t * t * t * c[3][n];
    [of(0), of(1)]
}

/// Points on a curve and how long it is up to each of them.
fn lengths(c: &[At; 4], steps: usize) -> Vec<(f32, At)> {
    let (mut long, mut before) = (0., c[0]);
    (0..=steps)
        .map(|n| {
            let p = along(c, n as f32 / steps as f32);
            long += (p[0] - before[0]).hypot(p[1] - before[1]);
            before = p;
            (long, p)
        })
        .collect()
}

/// The part of a curve between two of its places.
fn cut(c: &[At; 4], from: f32, to: f32) -> [At; 4] {
    let half = |c: &[At; 4], t: f32| -> ([At; 4], [At; 4]) {
        let m = |a: At, b: At| [mix(a[0], b[0], t), mix(a[1], b[1], t)];
        let (a, b, d) = (m(c[0], c[1]), m(c[1], c[2]), m(c[2], c[3]));
        let (e, f) = (m(a, b), m(b, d));
        let g = m(e, f);
        ([c[0], a, e, g], [g, f, d, c[3]])
    };
    let rest = half(c, from).1;
    half(&rest, if from < 1. { (to - from) / (1. - from) } else { 1. }).0
}

/// One line: its start, then two handles and an end for every curve.
#[derive(Clone, Debug)]
struct Line {
    points: Vec<At>,
    closed: bool,
}

impl Line {
    fn curves(&self) -> impl Iterator<Item = [At; 4]> + '_ {
        (0..self.points.len() / 3).map(|n| [self.points[3 * n], self.points[3 * n + 1], self.points[3 * n + 2], self.points[3 * n + 3]])
    }

    /// From corners with their handles, which are kept relative to the corner.
    fn corners(all: &[f32], closed: bool) -> Self {
        let many = all.len() / 6;
        let corner = |n: usize, what: usize| {
            let c = &all[6 * n..6 * n + 6];
            if what == 0 { [c[0], c[1]] } else { [c[0] + c[2 * what], c[1] + c[2 * what + 1]] }
        };
        let mut points = Vec::with_capacity(3 * many + 1);
        if many > 0 {
            points.push(corner(0, 0));
            for n in 0..if closed { many } else { many - 1 } {
                let next = (n + 1) % many;
                points.extend([corner(n, 2), corner(next, 1), corner(next, 0)]);
            }
        }
        Self { points, closed }
    }

    fn moved(&self, by: &Transform) -> Self {
        Self { points: self.points.iter().map(|p| moved(by, *p)).collect(), closed: self.closed }
    }

    /// What is left between two places, given as parts of the whole. The second one may go around the end.
    fn between(&self, from: f32, to: f32) -> Vec<Self> {
        if to - from >= 0.9999 {
            return vec![self.clone()];
        }
        let measured: Vec<([At; 4], Vec<(f32, At)>)> = self.curves().map(|c| (c, lengths(&c, 16))).collect();
        let whole: f32 = measured.iter().map(|m| m.1[16].0).sum();
        if to - from <= 1e-5 || whole <= 0. {
            return vec![];
        }
        let piece = |from: f32, to: f32| {
            let (from, to) = (from * whole, to * whole);
            let (mut points, mut behind) = (vec![], 0.);
            for (c, steps) in &measured {
                let long = steps[16].0;
                let (a, b) = ((from - behind).max(0.), (to - behind).min(long));
                behind += long;
                if b <= a || long <= 0. {
                    continue;
                }
                let place = |at: f32| {
                    let n = steps.partition_point(|s| s.0 < at).clamp(1, 16);
                    let (x, y) = (steps[n - 1].0, steps[n].0);
                    (n as f32 - 1. + if y > x { (at - x) / (y - x) } else { 0. }) / 16.
                };
                let c = cut(c, place(a), place(b));
                if points.is_empty() {
                    points.push(c[0]);
                }
                points.extend(&c[1..]);
            }
            Self { points, closed: false }
        };
        if to <= 1. {
            return vec![piece(from, to)];
        }
        let (mut first, second) = (piece(from, 1.), piece(0., to - 1.));
        if !self.closed || first.points.is_empty() || second.points.is_empty() {
            return vec![first, second];
        }
        first.points.extend(&second.points[1..]);
        vec![first]
    }
}

fn moved(by: &Transform, p: At) -> At {
    [by.sx * p[0] + by.kx * p[1] + by.tx, by.ky * p[0] + by.sy * p[1] + by.ty]
}

fn drawn(lines: &[Line]) -> Option<Path> {
    let mut b = PathBuilder::new();
    for l in lines.iter().filter(|l| l.points.len() > 1) {
        b.move_to(l.points[0][0], l.points[0][1]);
        for [a, x, y, d] in l.curves() {
            if a == x && y == d { b.line_to(d[0], d[1]) } else { b.cubic_to(x[0], x[1], y[0], y[1], d[0], d[1]) }
        }
        if l.closed {
            b.close();
        }
    }
    b.finish()
}

/// Where something stands, how it is turned and how much of it can be seen.
#[derive(Debug, Default)]
struct Place {
    middle: Prop,
    at: Prop,
    /// Kept apart in some files.
    x: Prop,
    y: Prop,
    size: Prop,
    turn: Prop,
    lean: Prop,
    lean_way: Prop,
    seen: Prop,
}

impl Place {
    fn read(v: &Value) -> Self {
        let n = |k: &str| Prop::numbers(&v[k]);
        let apart = yes(&v["p"]["s"]);
        let of = |k: &str| if apart { Prop::numbers(&v["p"][k]) } else { Prop::default() };
        let turn = if v["r"].is_object() { n("r") } else { n("rz") };
        Self { middle: n("a"), at: if apart { Prop::default() } else { n("p") }, x: of("x"), y: of("y"), size: n("s"), turn, lean: n("sk"), lean_way: n("sa"), seen: n("o") }
    }

    fn matrix(&self, frame: f32) -> Transform {
        let [mut x, mut y] = self.at.get(frame, [0.; 2]);
        (x, y) = (self.x.one(frame, x), self.y.one(frame, y));
        let ([sx, sy], [ax, ay]) = (self.size.get(frame, [100.; 2]), self.middle.get(frame, [0.; 2]));
        let mut m = Transform::from_translate(x, y).pre_concat(Transform::from_rotate(self.turn.one(frame, 0.)));
        let lean = self.lean.one(frame, 0.);
        if lean != 0. {
            let way = self.lean_way.one(frame, 0.);
            m = m.pre_concat(Transform::from_rotate(way)).pre_concat(Transform::from_skew((-lean).to_radians().tan(), 0.)).pre_concat(Transform::from_rotate(-way));
        }
        m.pre_scale(sx / 100., sy / 100.).pre_translate(-ax, -ay)
    }

    fn opacity(&self, frame: f32) -> f32 {
        (self.seen.one(frame, 100.) / 100.).clamp(0., 1.)
    }
}

#[derive(Debug)]
enum Outline {
    Free { points: Prop, closed: bool },
    Oval { at: Prop, size: Prop, back: bool },
    Box { at: Prop, size: Prop, round: Prop, back: bool },
}

impl Outline {
    fn line(&self, frame: f32) -> Line {
        match self {
            Self::Free { points, closed } => Line::corners(&points.all(frame), *closed),
            Self::Oval { at, size, back } => {
                let ([x, y], [w, h]) = (at.get(frame, [0.; 2]), size.get(frame, [0.; 2]));
                let (w, h) = (if *back { -w / 2. } else { w / 2. }, h / 2.);
                let (a, b) = (w * 0.5519, h * 0.5519);
                Line::corners(&[x, y - h, -a, 0., a, 0., x + w, y, 0., -b, 0., b, x, y + h, a, 0., -a, 0., x - w, y, 0., b, 0., -b], true)
            }
            Self::Box { at, size, round, back } => {
                let ([x, y], [w, h]) = (at.get(frame, [0.; 2]), size.get(frame, [0.; 2]));
                let r = round.one(frame, 0.).min(w.abs() / 2.).min(h.abs() / 2.).max(0.);
                let (s, w, h) = (if *back { -1. } else { 1. }, w / 2., h / 2.);
                let (l, t, k) = (-w * s, -h, r * 0.5519);
                let (rr, kk) = (r * s, k * s);
                let mut all = vec![x - l, y + t + r, 0., -k, 0., 0., x - l, y + h - r, 0., 0., 0., k, x - l - rr, y + h, kk, 0., 0., 0., x + l + rr, y + h, 0., 0., -kk, 0.];
                all.extend([x + l, y + h - r, 0., k, 0., 0., x + l, y + t + r, 0., 0., 0., -k, x + l + rr, y + t, -kk, 0., 0., 0., x - l - rr, y + t, 0., 0., kk, 0.]);
                Line::corners(&all, true)
            }
        }
    }
}

#[derive(Debug)]
enum Ink {
    Plain(Prop),
    /// The colours: place, red, green and blue of each, then place and alpha of the others.
    Shades { round: bool, count: usize, colours: Prop, from: Prop, to: Prop, shift: Prop, shift_way: Prop },
}

#[derive(Debug)]
struct Pen {
    wide: Prop,
    cap: LineCap,
    join: LineJoin,
    sharp: f32,
    dashes: Vec<Prop>,
    offset: Prop,
}

#[derive(Debug)]
struct Style {
    ink: Ink,
    seen: Prop,
    odd: bool,
    blend: BlendMode,
    pen: Option<Pen>,
}

fn blend(v: &Value) -> BlendMode {
    use BlendMode::*;
    let all = [SourceOver, Multiply, Screen, Overlay, Darken, Lighten, ColorDodge, ColorBurn, HardLight, SoftLight, Difference, Exclusion, Hue, Saturation, Color, Luminosity];
    all.get(v.as_u64().unwrap_or(0) as usize).copied().unwrap_or(SourceOver)
}

impl Style {
    fn read(v: &Value) -> Self {
        let kind = v["ty"].as_str().unwrap_or_default();
        let n = |k: &str| Prop::numbers(&v[k]);
        let ink = if kind.starts_with('g') {
            let count = v["g"]["p"].as_u64().unwrap_or(0) as usize;
            Ink::Shades { round: v["t"] == 2, count, colours: Prop::numbers(&v["g"]["k"]), from: n("s"), to: n("e"), shift: n("h"), shift_way: n("a") }
        } else {
            Ink::Plain(n("c"))
        };
        let pen = matches!(kind, "st" | "gs").then(|| {
            let dashes = list(&v["d"]);
            Pen {
                wide: n("w"),
                cap: match v["lc"].as_i64() { Some(2) => LineCap::Round, Some(3) => LineCap::Square, _ => LineCap::Butt },
                join: match v["lj"].as_i64() { Some(2) => LineJoin::Round, Some(3) => LineJoin::Bevel, _ => LineJoin::Miter },
                sharp: num(&v["ml"], 4.),
                dashes: dashes.iter().filter(|d| d["n"] != "o").map(|d| Prop::numbers(&d["v"])).collect(),
                offset: dashes.iter().find(|d| d["n"] == "o").map(|d| Prop::numbers(&d["v"])).unwrap_or_default(),
            }
        });
        Self { ink, seen: n("o"), odd: v["r"] == 2 && pen.is_none(), blend: blend(&v["bm"]), pen }
    }

    fn paint(&self, frame: f32, opacity: f32) -> Option<Paint<'static>> {
        let opacity = opacity * (self.seen.one(frame, 100.) / 100.).clamp(0., 1.);
        if opacity <= 0. {
            return None;
        }
        let colour = |r: f32, g: f32, b: f32, a: f32| Color::from_rgba(r.clamp(0., 1.), g.clamp(0., 1.), b.clamp(0., 1.), (a * opacity).clamp(0., 1.));
        let shader = match &self.ink {
            Ink::Plain(c) => {
                let [r, g, b] = c.get(frame, [0.; 3]);
                Shader::SolidColor(colour(r, g, b, 1.)?)
            }
            Ink::Shades { round, count, colours, from, to, shift, shift_way } => {
                let all = colours.all(frame);
                let (hues, clear) = all.split_at_checked(4 * count)?;
                // What lies between two of the given places.
                let find = |all: &[f32], wide: usize, at: f32, n: usize| {
                    let row = |i: usize| (all[i * wide], all[i * wide + n]);
                    let many = all.len() / wide;
                    let i = (0..many).find(|i| row(*i).0 >= at).unwrap_or(many - 1);
                    let (b, a) = (row(i), row(i.saturating_sub(1)));
                    if b.0 <= at || b.0 <= a.0 { b.1 } else { mix(a.1, b.1, ((at - a.0) / (b.0 - a.0)).clamp(0., 1.)) }
                };
                if hues.is_empty() {
                    return None;
                }
                let alpha = |at: f32| if clear.len() < 2 { 1. } else { find(clear, 2, at, 1) };
                let mut stops: Vec<(f32, Color)> = hues.chunks_exact(4).filter_map(|c| Some((c[0], colour(c[1], c[2], c[3], alpha(c[0]))?))).collect();
                for c in clear.chunks_exact(2).filter(|c| !hues.chunks_exact(4).any(|h| h[0] == c[0])) {
                    stops.push((c[0], colour(find(hues, 4, c[0], 1), find(hues, 4, c[0], 2), find(hues, 4, c[0], 3), c[1])?));
                }
                stops.sort_by(|a, b| a.0.total_cmp(&b.0));
                let last = stops.last()?.1;
                let stops: Vec<GradientStop> = stops.into_iter().map(|(at, c)| GradientStop::new(at.clamp(0., 1.), c)).collect();
                let (a, b) = (from.get(frame, [0.; 2]), to.get(frame, [0.; 2]));
                let (start, end) = (Point::from_xy(a[0], a[1]), Point::from_xy(b[0], b[1]));
                let made = if *round {
                    let wide = (b[0] - a[0]).hypot(b[1] - a[1]);
                    let far = wide * (shift.one(frame, 0.) / 100.).clamp(-0.99, 0.99);
                    let way = (b[1] - a[1]).atan2(b[0] - a[0]) + shift_way.one(frame, 0.).to_radians();
                    let light = Point::from_xy(a[0] + way.cos() * far, a[1] + way.sin() * far);
                    if wide > 0. { RadialGradient::new(light, 0., start, wide, stops, SpreadMode::Pad, Transform::identity()) } else { None }
                } else {
                    LinearGradient::new(start, end, stops, SpreadMode::Pad, Transform::identity())
                };
                // Without any length only the last colour is left of it.
                made.unwrap_or(Shader::SolidColor(last))
            }
        };
        Some(Paint { shader, blend_mode: self.blend, anti_alias: true, ..Default::default() })
    }
}

#[derive(Debug)]
enum Item {
    Outline(Outline),
    Group(Vec<Item>, Place),
    Style(Style),
    Trim { from: Prop, to: Prop, shift: Prop, joined: bool },
}

fn items(v: &Value, depth: usize) -> Vec<Item> {
    let back = |v: &Value| v["d"] == 3;
    let n = |v: &Value, k: &str| Prop::numbers(&v[k]);
    list(v)
        .iter()
        .filter(|v| !yes(&v["hd"]))
        .filter_map(|v| {
            Some(match v["ty"].as_str()? {
                "gr" if depth < 64 => {
                    let place = list(&v["it"]).iter().find(|i| i["ty"] == "tr").map(Place::read).unwrap_or_default();
                    Item::Group(items(&v["it"], depth + 1), place)
                }
                "sh" => {
                    let k = &v["ks"]["k"];
                    let first = k.get(0).map_or(k, |k| k["s"].get(0).unwrap_or(&k["s"]));
                    Item::Outline(Outline::Free { points: Prop::outline(&v["ks"]), closed: yes(&first["c"]) })
                }
                "el" => Item::Outline(Outline::Oval { at: n(v, "p"), size: n(v, "s"), back: back(v) }),
                "rc" => Item::Outline(Outline::Box { at: n(v, "p"), size: n(v, "s"), round: n(v, "r"), back: back(v) }),
                "fl" | "st" | "gf" | "gs" => Item::Style(Style::read(v)),
                "tm" => Item::Trim { from: n(v, "s"), to: n(v, "e"), shift: n(v, "o"), joined: v["m"] == 2 },
                _ => return None,
            })
        })
        .collect()
}

/// One fill or stroke with every line it applies to.
struct Job<'a> {
    style: &'a Style,
    matrix: Transform,
    opacity: f32,
    lines: Vec<Line>,
    open: bool,
}

/// From 0 to 1, the second one possibly beyond.
fn span(from: &Prop, to: &Prop, shift: &Prop, frame: f32) -> (f32, f32) {
    let shift = shift.one(frame, 0.) / 360.;
    let (a, b) = ((from.one(frame, 0.) / 100.).clamp(0., 1.), (to.one(frame, 100.) / 100.).clamp(0., 1.));
    let (a, b) = (a.min(b) + shift, a.max(b) + shift);
    let whole = a.floor();
    (a - whole, b - whole)
}

/// A style belongs to every line above it, also to those in the groups there, and all of them are filled as one.
fn collect<'a>(items: &'a [Item], frame: f32, matrix: Transform, opacity: f32, trims: &mut Vec<(f32, f32)>, jobs: &mut Vec<Job<'a>>) {
    let (own, cuts) = (jobs.len(), trims.len());
    let mut joined: Vec<((f32, f32), Vec<usize>)> = vec![];
    for item in items.iter().rev() {
        match item {
            Item::Style(style) => jobs.push(Job { style, matrix, opacity, lines: vec![], open: true }),
            Item::Trim { from, to, shift, joined: false } => trims.push(span(from, to, shift, frame)),
            Item::Trim { from, to, shift, joined: true } => joined.push((span(from, to, shift, frame), jobs.iter().map(|j| j.lines.len()).collect())),
            Item::Group(inside, place) => collect(inside, frame, matrix.pre_concat(place.matrix(frame)), opacity * place.opacity(frame), trims, jobs),
            Item::Outline(outline) => {
                if !jobs.iter().any(|j| j.open) {
                    continue;
                }
                let mut lines = vec![outline.line(frame)];
                for (from, to) in trims.iter().rev() {
                    lines = lines.iter().flat_map(|l| l.between(*from, *to)).collect();
                }
                for j in jobs.iter_mut().filter(|j| j.open) {
                    if j.matrix == matrix {
                        j.lines.extend(lines.iter().cloned());
                    } else if let Some(back) = j.matrix.invert() {
                        let by = back.pre_concat(matrix);
                        j.lines.extend(lines.iter().map(|l| l.moved(&by)));
                    }
                }
            }
        }
    }
    // One line after the other, as if they were a single long one.
    for ((from, to), starts) in joined {
        for (n, j) in jobs.iter_mut().enumerate().filter(|(_, j)| j.open) {
            let mut lines = j.lines.split_off(starts.get(n).copied().unwrap_or(0).min(j.lines.len()));
            lines.reverse();
            let long: Vec<f32> = lines.iter().map(|l| l.curves().map(|c| lengths(&c, 16)[16].0).sum()).collect();
            let whole: f32 = long.iter().sum();
            let mut behind = 0.;
            for (l, long) in lines.iter().zip(long).filter(|(_, long)| *long > 0.) {
                for (a, b) in [(from, to.min(1.)), (0., to - 1.)] {
                    let (a, b) = (((a * whole - behind) / long).max(0.), ((b * whole - behind) / long).min(1.));
                    if b > a {
                        j.lines.extend(l.between(a, b));
                    }
                }
                behind += long;
            }
        }
    }
    jobs[own..].iter_mut().for_each(|j| j.open = false);
    trims.truncate(cuts);
}

impl Job<'_> {
    fn draw(&self, frame: f32, opacity: f32, on: &mut Pixmap) {
        let Some(paint) = self.style.paint(frame, self.opacity * opacity) else { return };
        let Some(path) = drawn(&self.lines) else { return };
        let Some(pen) = &self.style.pen else {
            return on.fill_path(&path, &paint, if self.style.odd { FillRule::EvenOdd } else { FillRule::Winding }, self.matrix, None);
        };
        let width = pen.wide.one(frame, 1.);
        if width <= 0. {
            return;
        }
        let mut dashes: Vec<f32> = pen.dashes.iter().map(|d| d.one(frame, 0.).max(0.)).collect();
        if dashes.len() % 2 == 1 {
            dashes.extend_from_within(..);
        }
        let dash = StrokeDash::new(dashes, pen.offset.one(frame, 0.));
        on.stroke_path(&path, &paint, &Stroke { width, line_cap: pen.cap, line_join: pen.join, miter_limit: pen.sharp, dash }, self.matrix, None);
    }
}

#[derive(Debug)]
struct Cover {
    way: char,
    inside_out: bool,
    points: Prop,
    closed: bool,
    seen: Prop,
}

#[derive(Debug)]
enum What {
    Nothing,
    Items(Vec<Item>),
    /// Another scene, with its size and what turns its time around.
    Scene { which: usize, wide: f32, high: f32, time: Option<Prop> },
}

#[derive(Debug)]
struct Layer {
    what: What,
    from: f32,
    to: f32,
    start: f32,
    stretch: f32,
    place: Place,
    above: Option<usize>,
    /// Only what lies on another layer can be seen, and which way that is meant.
    matte: Option<(usize, i64)>,
    is_matte: bool,
    covers: Vec<Cover>,
    blend: BlendMode,
}

#[derive(Debug)]
pub struct Drawing {
    pub width: f32,
    pub height: f32,
    pub rate: f32,
    pub first: f32,
    pub length: f32,
    scenes: Vec<Vec<Layer>>,
}

fn layers(v: &Value, names: &[&str]) -> Vec<Layer> {
    let all = list(v);
    all.iter()
        .enumerate()
        .map(|(i, v)| {
            let what = match v["ty"].as_i64() {
                _ if yes(&v["hd"]) => What::Nothing,
                Some(4) => What::Items(items(&v["shapes"], 0)),
                Some(0) => names.iter().position(|n| v["refId"] == *n).map_or(What::Nothing, |n| What::Scene {
                    which: n + 1,
                    wide: num(&v["w"], 0.),
                    high: num(&v["h"], 0.),
                    time: v["tm"].is_object().then(|| Prop::numbers(&v["tm"])),
                }),
                _ => What::Nothing,
            };
            let find = |ind: &Value| all.iter().position(|o| !ind.is_null() && o["ind"] == *ind);
            let matte = v["tt"].as_i64().filter(|t| *t > 0).and_then(|t| Some((find(&v["tp"]).or(i.checked_sub(1))?, t)));
            let covers = list(&v["masksProperties"])
                .iter()
                .map(|m| {
                    let k = &m["pt"]["k"];
                    let first = k.get(0).map_or(k, |k| k["s"].get(0).unwrap_or(&k["s"]));
                    Cover { way: m["mode"].as_str().and_then(|m| m.chars().next()).unwrap_or('a'), inside_out: yes(&m["inv"]), points: Prop::outline(&m["pt"]), closed: yes(&first["c"]), seen: Prop::numbers(&m["o"]) }
                })
                .filter(|c| c.way != 'n')
                .collect();
            Layer {
                what,
                from: num(&v["ip"], 0.),
                to: num(&v["op"], 0.),
                start: num(&v["st"], 0.),
                stretch: Some(num(&v["sr"], 1.)).filter(|s| *s > 0.).unwrap_or(1.),
                place: Place::read(&v["ks"]),
                above: find(&v["parent"]),
                matte,
                is_matte: yes(&v["td"]),
                covers,
                blend: blend(&v["bm"]),
            }
        })
        .collect()
}

/// What is asked for in one picture.
struct Sheet<'a> {
    drawing: &'a Drawing,
    until: Instant,
}

impl Drawing {
    pub fn read(v: &Value) -> Option<Self> {
        let assets: Vec<&Value> = list(&v["assets"]).iter().filter(|a| a["layers"].is_array()).collect();
        let names: Vec<&str> = assets.iter().map(|a| a["id"].as_str().unwrap_or_default()).collect();
        let scenes = std::iter::once(&v["layers"]).chain(assets.iter().map(|a| &a["layers"])).map(|l| layers(l, &names)).collect();
        let first = num(&v["ip"], 0.);
        let made = Self { width: num(&v["w"], 0.), height: num(&v["h"], 0.), rate: num(&v["fr"], 0.), first, length: num(&v["op"], 0.) - first, scenes };
        v["layers"].is_array().then_some(made)
    }

    /// One picture, its colours multiplied with their alpha. Nothing if it takes longer than until then.
    pub fn picture(&self, frame: f32, scale: f32, until: Instant) -> Option<Pixmap> {
        let mut on = Pixmap::new((self.width * scale).ceil() as u32, (self.height * scale).ceil() as u32)?;
        Sheet { drawing: self, until }.scene(0, frame, Transform::from_scale(scale, scale), 1., 0, &mut on)?;
        Some(on)
    }
}

impl Sheet<'_> {
    fn scene(&self, which: usize, frame: f32, base: Transform, opacity: f32, depth: usize, on: &mut Pixmap) -> Option<()> {
        for l in self.drawing.scenes[which].iter().rev().filter(|l| !l.is_matte) {
            self.layer(which, l, frame, base, opacity, depth, on)?;
        }
        Some(())
    }

    #[allow(clippy::too_many_arguments)]
    fn layer(&self, which: usize, l: &Layer, frame: f32, base: Transform, opacity: f32, depth: usize, on: &mut Pixmap) -> Option<()> {
        if Instant::now() > self.until {
            return None;
        }
        let opacity = opacity * l.place.opacity(frame);
        if frame < l.from || frame >= l.to || opacity <= 0. || matches!(l.what, What::Nothing) {
            return Some(());
        }
        let all = &self.drawing.scenes[which];
        let mut matrix = l.place.matrix(frame);
        let mut above = l.above;
        for _ in 0..all.len() {
            let Some(a) = above else { break };
            matrix = matrix.post_concat(all[a].place.matrix(frame));
            above = all[a].above;
        }
        let matrix = matrix.post_concat(base);
        let bare = l.covers.is_empty() && l.matte.is_none() && l.blend == BlendMode::SourceOver;
        let blank = || Pixmap::new(on.width(), on.height());
        let mut made = match &l.what {
            What::Items(items) => {
                let mut jobs = vec![];
                collect(items, frame, matrix, 1., &mut vec![], &mut jobs);
                // Things that cover each other fade as one picture, a single thing can fade by itself.
                if bare && (opacity >= 1. || jobs.len() < 2) {
                    jobs.iter().for_each(|j| j.draw(frame, opacity, on));
                    return Some(());
                }
                let mut made = blank()?;
                jobs.iter().for_each(|j| j.draw(frame, 1., &mut made));
                made
            }
            What::Scene { which, wide, high, time } => {
                if depth >= DEEPEST {
                    return Some(());
                }
                let inside = match time {
                    Some(t) => t.one(frame, 0.) * self.drawing.rate,
                    None => (frame - l.start) / l.stretch,
                };
                // A scene ends at its edges. Mostly they lie outside of the picture, and nothing has to be cut.
                let edge = Rect::from_xywh(0., 0., wide.max(1.), high.max(1.))?;
                let (w, h) = (on.width() as f32, on.height() as f32);
                let whole = matrix.invert().is_some_and(|back| [[0., 0.], [w, 0.], [0., h], [w, h]].iter().all(|p| {
                    let [x, y] = moved(&back, *p);
                    x >= -1. && y >= -1. && x <= edge.right() + 1. && y <= edge.bottom() + 1.
                }));
                if bare && whole && opacity >= 1. {
                    return self.scene(*which, inside, matrix, 1., depth + 1, on);
                }
                let mut made = blank()?;
                self.scene(*which, inside, matrix, 1., depth + 1, &mut made)?;
                if !whole {
                    let mut mask = Mask::new(on.width(), on.height())?;
                    mask.fill_path(&PathBuilder::from_rect(edge), FillRule::Winding, true, matrix);
                    made.apply_mask(&mask);
                }
                made
            }
            What::Nothing => return Some(()),
        };
        if let Some(mask) = l.cover(frame, matrix, on) {
            made.apply_mask(&mask);
        }
        if let Some((n, way)) = l.matte {
            let mut under = blank()?;
            if depth < DEEPEST {
                self.layer(which, &all[n], frame, base, 1., depth + 1, &mut under)?;
            }
            let mut mask = Mask::from_pixmap(under.as_ref(), if way > 2 { MaskType::Luminance } else { MaskType::Alpha });
            if way % 2 == 0 {
                mask.invert();
            }
            made.apply_mask(&mask);
        }
        on.draw_pixmap(0, 0, made.as_ref(), &PixmapPaint { opacity, blend_mode: l.blend, ..Default::default() }, Transform::identity(), None);
        Some(())
    }
}

impl Layer {
    fn cover(&self, frame: f32, matrix: Transform, on: &Pixmap) -> Option<Mask> {
        let first = self.covers.first()?;
        let mut all = Mask::new(on.width(), on.height())?;
        if first.way != 'a' {
            all.invert();
        }
        for c in &self.covers {
            let mut one = Mask::new(on.width(), on.height())?;
            if let Some(path) = drawn(&[Line::corners(&c.points.all(frame), c.closed)]) {
                one.fill_path(&path, FillRule::Winding, true, matrix);
            }
            if c.inside_out {
                one.invert();
            }
            let seen = (c.seen.one(frame, 100.) * 2.55).clamp(0., 255.) as u32;
            for (a, b) in all.data_mut().iter_mut().zip(one.data()) {
                let (x, y) = (u32::from(*a), u32::from(*b) * seen / 255);
                *a = match c.way {
                    's' => x * (255 - y) / 255,
                    'i' => x * y / 255,
                    _ => x + y - x * y / 255,
                } as u8;
            }
        }
        Some(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Duration;

    fn oval(size: f32, back: bool) -> Value {
        json!({"ty": "el", "p": {"k": [50, 50]}, "s": {"k": [size, size]}, "d": if back { 3 } else { 1 }})
    }

    fn fill(colour: [f32; 3]) -> Value {
        json!({"ty": "fl", "c": {"k": colour}, "o": {"k": 100}})
    }

    fn picture(shapes: Value, more: Value, frame: f32) -> Pixmap {
        let mut layer = json!({"ty": 4, "ind": 1, "ip": 0, "op": 60, "ks": {}, "shapes": shapes});
        for (k, v) in more.as_object().into_iter().flatten() {
            layer[k] = v.clone();
        }
        let all = json!({"w": 100, "h": 100, "fr": 60, "ip": 0, "op": 60, "layers": [layer]});
        Drawing::read(&all).unwrap().picture(frame, 1., Instant::now() + Duration::from_secs(5)).unwrap()
    }

    fn at(p: &Pixmap, x: u32, y: u32) -> [u8; 4] {
        let c = p.pixel(x, y).unwrap();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }

    /// The faces of many emoji are a yellow disc with an orange rim on top of it. The rim has a hole.
    #[test]
    fn a_rim_does_not_cover_the_face() {
        let rim = json!({"ty": "gr", "it": [oval(90., false), oval(70., true), fill([1., 0.4, 0.])]});
        let face = json!({"ty": "gr", "it": [oval(88., false), fill([1., 0.8, 0.])]});
        let p = picture(json!([rim, face]), json!({}), 0.);
        assert_eq!(at(&p, 50, 50), [255, 204, 0, 255]);
        assert_eq!(at(&p, 50, 10), [255, 102, 0, 255]);
        assert_eq!(at(&p, 2, 2)[3], 0);
    }

    #[test]
    fn a_style_reaches_into_the_groups_above_it() {
        let inside = json!({"ty": "gr", "it": [oval(40., false), {"ty": "tr", "p": {"k": [20, 0]}}]});
        let p = picture(json!([inside, fill([0., 0., 1.])]), json!({}), 0.);
        assert_eq!((at(&p, 70, 50), at(&p, 45, 50)[3]), ([0, 0, 255, 255], 0));
    }

    #[test]
    fn things_move_from_key_to_key() {
        let keys = json!({"a": 1, "k": [{"t": 0, "s": [0, 0], "i": {"x": 1, "y": 1}, "o": {"x": 0, "y": 0}}, {"t": 40, "s": [40, 0], "h": 1}, {"t": 50, "s": [-40, 0]}]});
        let layer = json!({"ks": {"p": keys}});
        let shapes = json!([oval(20., false), fill([1., 1., 1.])]);
        let seen = |frame, x| at(&picture(shapes.clone(), layer.clone(), frame), x, 50)[3];
        assert_eq!((seen(0., 50), seen(20., 50), seen(20., 70)), (255, 0, 255));
        // The second key waits, then jumps.
        assert_eq!((seen(49., 90), seen(50., 90), seen(50., 10)), (255, 0, 255));
    }

    #[test]
    fn shades_keep_their_own_alpha() {
        let shade = json!({"ty": "gf", "t": 1, "o": {"k": 100}, "s": {"k": [0, 0]}, "e": {"k": [100, 0]}, "g": {"p": 2, "k": {"k": [0, 1, 0, 0, 1, 1, 0, 0, 0, 1, 0.5, 0, 1, 0]}}});
        let p = picture(json!([oval(100., false), shade]), json!({}), 0.);
        assert!(at(&p, 25, 50)[3].abs_diff(126) < 6 && at(&p, 60, 50)[3] == 0);
    }

    #[test]
    fn a_line_can_be_cut_and_a_cover_hides() {
        let line = json!([oval(80., false), {"ty": "tm", "s": {"k": 0}, "e": {"k": 25}, "o": {"k": 0}, "m": 1}, {"ty": "st", "c": {"k": [1, 1, 1]}, "w": {"k": 6}, "o": {"k": 100}}]);
        let p = picture(line, json!({}), 0.);
        assert_eq!((at(&p, 78, 22)[3], at(&p, 22, 78)[3]), (255, 0));
        let half = json!({"masksProperties": [{"mode": "a", "o": {"k": 100}, "pt": {"k": {"c": true, "v": [[0, 0], [50, 0], [50, 100], [0, 100]], "i": [[0, 0], [0, 0], [0, 0], [0, 0]], "o": [[0, 0], [0, 0], [0, 0], [0, 0]]}}}]});
        let p = picture(json!([oval(90., false), fill([1., 1., 1.])]), half, 0.);
        assert_eq!((at(&p, 30, 50)[3], at(&p, 70, 50)[3]), (255, 0));
    }

    #[test]
    fn strange_files_end_quietly() {
        let own = json!([{"ty": 0, "refId": "a", "ip": 0, "op": 9, "w": 9, "h": 9, "ks": {}}, {"ty": 0, "refId": "a", "ip": 0, "op": 9, "ks": {}}]);
        let odd = [
            json!({}),
            json!({"layers": 4}),
            json!({"w": 9, "h": 9, "fr": 9, "op": 9, "layers": own, "assets": [{"id": "a", "layers": own}]}),
            json!({"w": 9, "h": 9, "layers": [{"ty": 4, "ind": 1, "parent": 1, "tt": 1, "op": 9, "ks": {"p": {"k": [{"t": 0}]}}, "shapes": [{"ty": "sh", "ks": {"k": [{"t": 0, "s": [{"v": [[1]]}]}]}}, {"ty": "gf", "g": {"p": 900, "k": {"k": [1]}}}, {"ty": "st"}, {"ty": "tm", "m": 2}, 7]}]}),
        ];
        for v in odd {
            if let Some(d) = Drawing::read(&v) {
                d.picture(1., 1., Instant::now() + Duration::from_secs(2));
            }
        }
    }
}
