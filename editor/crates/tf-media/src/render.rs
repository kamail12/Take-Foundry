// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Turns the time line at one instant into a picture. Preview, still frames and export all end here.

use crate::frames::{Pictures, Scale};
use crate::gpu::{Draw, Fetch, Gpu, MOMENTS, Onto, Params, Recorder, Tex, Ticket, WORK};
use crate::library::{Library, Source};
use crate::os::{Matrix, Pixel, Stream, Surface, Transfer};
use crate::pixels::Pixels;
use crate::text::Texts;
use std::collections::HashMap;
use std::sync::Arc;
use tf_core::eval::{Layer, Node, Passage, captions_at, nodes_at};
use tf_core::geometry::{Placed, inverse, place};
use tf_core::motion::*;
use tf_core::ops::parse_color;
use tf_core::*;
use wgpu::TextureFormat;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// For the finished film: missing media is an error instead of a placeholder, and films are
    /// always decoded at full size.
    pub strict: bool,
}

/// Opaque RGBA picture in memory.
#[derive(Clone, Debug)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub data: Pixels,
}

/// A canvas the graphics processor still works on.
pub struct Drawing {
    w: usize,
    h: usize,
    fetch: Fetch,
    gpu: Arc<Gpu>,
}

impl Drawing {
    pub fn finish(self) -> Result<Canvas> {
        let mut data = Pixels::zeroed(self.w * self.h * 4);
        self.fetch.take(&self.gpu, &mut data)?;
        Ok(Canvas { w: self.w, h: self.h, data })
    }
}

/// What a request for one picture is about.
#[derive(Clone, Copy)]
struct Scene<'a> {
    p: &'a Project,
    seq: &'a Sequence,
    t: Ticks,
    w: usize,
    h: usize,
    o: Options,
}

impl Scene<'_> {
    fn long(&self) -> f64 {
        self.w.max(self.h) as f64
    }
    fn short(&self) -> f64 {
        self.w.min(self.h) as f64
    }
}

/// The picture inside a clip, before it is placed.
struct Stuff {
    params: Params,
    a: Option<wgpu::TextureView>,
    b: Option<wgpu::TextureView>,
    /// Size as seen, in texels.
    texels: [f64; 2],
    /// Has parts that are not opaque.
    alpha: bool,
    keep: Option<Arc<Tex>>,
}

/// A clip that only has to be drawn.
struct Card {
    params: Params,
    a: Option<wgpu::TextureView>,
    b: Option<wgpu::TextureView>,
    area: Option<[u32; 4]>,
    /// Keeps the texture from being lent out again before the card is drawn.
    _keep: Option<Arc<Tex>>,
}

impl Card {
    fn draw(&self) -> Draw<'_> {
        Draw { pass: "layer", params: self.params, a: self.a.as_ref(), b: self.b.as_ref(), area: self.area }
    }
}

const LABEL: &str = "#7A1F1FE6";
/// Memory for still pictures.
const STILLS: usize = 256 << 20;

pub struct Renderer {
    lib: Arc<Library>,
    gpu: Arc<Gpu>,
    rec: Recorder,
    pub pictures: Pictures,
    stills: HashMap<(String, usize), (Arc<Tex>, u64)>,
    clock: u64,
    pub texts: Texts,
}

fn even(v: f64) -> usize {
    ((v / 2.0).round() as usize * 2).max(2)
}

fn rgba(text: &str) -> [f32; 4] {
    parse_color(text).unwrap_or([0, 0, 0, 255]).map(|c| c as f32 / 255.0)
}
fn premultiplied(c: [f32; 4]) -> [f32; 4] {
    [c[0] * c[3], c[1] * c[3], c[2] * c[3], c[3]]
}

/// Largest value a property reaches while the clip plays.
fn largest(c: &Clip, p: Property, fixed: f64) -> f64 {
    c.motion.iter().find(|m| m.property == p).map_or(fixed, |m| m.keys.iter().map(|k| k.value).fold(f64::MIN, f64::max))
}

fn moves(c: &Clip) -> bool {
    use Property::*;
    c.motion.iter().any(|m| matches!(m.property, X | Y | Scale | Rotation | TiltX | TiltY | CropLeft | CropRight | CropTop | CropBottom))
}

/// Whole pixels keep edges and letters crisp.
fn snapped(p: Placed) -> Placed {
    if p.sin != 0.0 || p.cos != 1.0 || !p.is_flat() {
        return p;
    }
    let side = |c: f64, len: f64| {
        let (a, b) = ((c - len / 2.0).round(), (c + len / 2.0).round());
        if b > a { ((a + b) / 2.0, b - a) } else { (c, len) }
    };
    let ((cx, w), (cy, h)) = (side(p.cx, p.w), side(p.cy, p.h));
    Placed { cx, cy, w, h, ..p }
}

/// Pixels a card may touch, `None` if there are none.
fn bounds(cards: &[Placed], w: usize, h: usize) -> Option<[u32; 4]> {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in cards {
        let m = p.matrix();
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            if m[2][0] * u + m[2][1] * v + m[2][2] < 0.02 {
                // Reaches behind the camera.
                return Some([0, 0, w as u32, h as u32]);
            }
            let (x, y) = p.to_canvas(u, v);
            for (i, c) in [x, y].into_iter().enumerate() {
                lo[i] = lo[i].min(c);
                hi[i] = hi[i].max(c);
            }
        }
    }
    let from = |v: f64, max: usize| (v.floor() - 1.0).clamp(0.0, max as f64) as u32;
    let to = |v: f64, max: usize| (v.ceil() + 1.0).clamp(0.0, max as f64) as u32;
    let (x0, y0, x1, y1) = (from(lo[0], w), from(lo[1], h), to(hi[0], w), to(hi[1], h));
    (x1 > x0 && y1 > y0).then(|| [x0, y0, x1 - x0, y1 - y0])
}

impl Renderer {
    /// `lead`: how many earlier frames to keep ready for stepping backwards.
    pub fn new(lib: Arc<Library>, cache_mb: usize, lead: usize) -> Result<Self> {
        let pictures = Pictures::new(cache_mb << 20, lead);
        Ok(Self { lib, gpu: Gpu::shared()?, rec: Recorder::default(), pictures, stills: HashMap::new(), clock: 0, texts: Texts::default() })
    }

    pub fn gpu(&self) -> &Arc<Gpu> {
        &self.gpu
    }

    fn still(&mut self, s: &Source, max: usize) -> Result<Arc<Tex>> {
        self.clock += 1;
        let key = (s.key(), max);
        if let Some((t, used)) = self.stills.get_mut(&key) {
            *used = self.clock;
            return Ok(t.clone());
        }
        let p = crate::os::still(&s.path, max)?;
        let size = |t: &Tex| t.w * t.h * 4;
        while !self.stills.is_empty() && self.stills.values().map(|v| size(&v.0)).sum::<usize>() + p.data.len() > STILLS {
            let oldest = self.stills.iter().min_by_key(|(_, v)| v.1).map(|(k, _)| k.clone()).unwrap();
            self.stills.remove(&oldest);
        }
        let t = Arc::new(self.gpu.upload(p.w, p.h, &p.data));
        self.stills.insert(key, (t.clone(), self.clock));
        Ok(t)
    }

    /// Output pixels per source pixel at the closest moment of the clip.
    fn zoom(x: &Scene, c: &Clip, v: &VideoInfo) -> f64 {
        let t = Transform { scale: largest(c, Property::Scale, c.transform.scale), ..c.transform.clone() };
        let at = place(x.w as f64, x.h as f64, v.width as f64, v.height as f64, &c.crop, &t);
        at.w / (1.0 - c.crop.left - c.crop.right) / v.width as f64
    }

    /// Previews of large films read them at a half or a quarter of their size.
    fn scale(x: &Scene, c: &Clip, v: &VideoInfo, s: &Stream) -> Scale {
        let k = Self::zoom(x, c, v);
        if x.o.strict || v.width.max(v.height) <= 1440 || k > 0.51 {
            return None;
        }
        let by = if k <= 0.26 { 4.0 } else { 2.0 };
        Some((even(s.size.0 as f64 / by), even(s.size.1 as f64 / by)))
    }

    fn film(p: &Surface, s: &Stream, gpu: &Gpu) -> Stuff {
        let planes = p.textures(&gpu.device, false);
        let turned = s.orient[0] == 0.0;
        let (w, h) = (p.w as f64, p.h as f64);
        let (kr, kb) = match s.matrix {
            Matrix::Bt601 => (0.299, 0.114),
            Matrix::Bt709 => (0.2126, 0.0722),
            Matrix::Bt2020 => (0.2627, 0.0593),
        };
        let transfer = match s.transfer {
            Transfer::Sdr => 0.0,
            Transfer::Hlg => 1.0,
            Transfer::Pq => 2.0,
        };
        let kind = match p.pixel {
            Pixel::Nv12 | Pixel::P010 => 2.0,
            Pixel::Bgra | Pixel::Half => !p.premultiplied as u8 as f32,
        };
        // Offset and scale of the numbers in the file.
        let c0 = if p.pixel == Pixel::P010 {
            [4096.0 / 65535.0, 65535.0 / (64.0 * 876.0), 32768.0 / 65535.0, 65535.0 / (64.0 * 896.0)]
        } else {
            [16.0 / 255.0, 255.0 / 219.0, 128.0 / 255.0, 255.0 / 224.0]
        };
        let params = Params { orient: s.orient, kind: [1.0, kind, transfer, 0.0], soft: [0.0, 0.0, kr, kb], c0, ..Default::default() };
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        Stuff { params, a: planes.first().map(view), b: planes.get(1).map(view), texels: if turned { [h, w] } else { [w, h] }, alpha: kind < 2.0, keep: None }
    }

    fn picture(t: Arc<Tex>, alpha: bool) -> Stuff {
        let params = Params { kind: [1.0, 0.0, 0.0, 0.0], ..Default::default() };
        Stuff { params, a: Some(t.view.clone()), b: None, texels: [t.w as f64, t.h as f64], alpha, keep: Some(t) }
    }

    fn media(&mut self, x: &Scene, asset: &Asset, l: &Layer) -> Result<Stuff> {
        let source = self.lib.source(asset)?;
        let v = asset.video.as_ref().ok_or_else(|| CoreError::invalid(format!("{} has no picture", asset.name)))?;
        if asset.kind == AssetKind::Image {
            let (natural, need) = (v.width.max(v.height) as f64, Self::zoom(x, l.clip, v) * v.width.max(v.height) as f64);
            let mut max = natural.min(16384.0);
            while max / 2.0 >= need {
                max /= 2.0;
            }
            return Ok(Self::picture(self.still(&source, max.ceil() as usize)?, v.alpha));
        }
        let stream = source.stream()?;
        let frame = stream.index.frame_at(l.source_time.clamp(0, asset.duration));
        let scale = Self::scale(x, l.clip, v, &stream);
        // Backwards, frames are decoded forwards in small batches and shown the other way round.
        let (w, h) = scale.unwrap_or(stream.size);
        let lead = if l.clip.reverse { (self.pictures.max_bytes / (w * h * 3 / 2).max(1)).saturating_sub(3).min(40) } else { self.pictures.lead };
        let p = self.pictures.get_from(&source.key(), &stream, frame, scale, lead)?;
        Ok(Self::film(&p, &stream, &self.gpu))
    }

    fn text(&mut self, x: &Scene, text: &str, style: &TextStyle, scale: f64, reveal: f64) -> Stuff {
        let s = self.texts.sprite(&self.gpu, text, style, scale, x.w as u32, x.h as u32, reveal);
        Self::picture(s, true)
    }

    fn label(&mut self, x: &Scene, asset: &Asset, e: &CoreError) -> Result<Card> {
        let style = TextStyle { y: 0.5, size: 0.045, background: LABEL.into(), outline: String::new(), ..Default::default() };
        let why = if e.code == "media_offline" { "offline" } else { e.code };
        self.caption(x, &format!("{}\n{why}", asset.name), &style)
    }

    fn caption(&mut self, x: &Scene, text: &str, style: &TextStyle) -> Result<Card> {
        let stuff = self.text(x, text, style, 1.0, 1.0);
        let at = snapped(Self::written(x, style, &Transform::default(), stuff.texels, 1.0));
        let area = bounds(&[at], x.w, x.h);
        let mut params = stuff.params;
        Self::moments(&mut params, &[at], [0.0; 2]);
        params.size = [at.w as f32, at.h as f32, stuff.texels[0] as f32, stuff.texels[1] as f32];
        params.edge = [0.0, area.is_some() as u8 as f32, 0.0, x.h as f32];
        Ok(Card { params, a: stuff.a, b: None, area: area.or(Some([0, 0, 1, 1])), _keep: stuff.keep })
    }

    /// Where a block of text goes. `drawn` is the scale its letters were drawn at.
    fn written(x: &Scene, style: &TextStyle, t: &Transform, size: [f64; 2], drawn: f64) -> Placed {
        let (cw, ch) = (x.w as f64, x.h as f64);
        let k = t.scale / drawn;
        let (sin, cos) = if t.rotation == 0.0 { (0.0, 1.0) } else { t.rotation.to_radians().sin_cos() };
        let tilt = [t.tilt_x.to_radians(), t.tilt_y.to_radians()];
        Placed { cx: (style.x + t.x) * cw, cy: (style.y + t.y) * ch, w: size[0] * k, h: size[1] * k, sin, cos, tilt, depth: 1.6 * cw.max(ch) }
    }

    /// Writes the way from the canvas back to the card for every moment of the open shutter. `margin`
    /// is the part of the card's size its picture reaches over each side.
    fn moments(params: &mut Params, cards: &[Placed], margin: [f64; 2]) {
        for (i, p) in cards.iter().enumerate() {
            let m = inverse(&p.matrix());
            for r in 0..3 {
                let v: [f64; 3] = std::array::from_fn(|k| if r < 2 { (m[r][k] + margin[r] * m[2][k]) / (1.0 + 2.0 * margin[r]) } else { m[2][k] });
                params.inv[i * 3 + r] = [v[0] as f32, v[1] as f32, v[2] as f32, 0.0];
            }
        }
        params.kind[0] = cards.len() as f32;
    }

    fn made(&mut self, d: Draw, w: usize, h: usize) -> Arc<Tex> {
        self.rec.made(&self.gpu, d, w, h)
    }

    /// Gaussian blur. The spread is in pixels of the given texture.
    fn blurred(&mut self, mut t: Arc<Tex>, mut spread: [f64; 2]) -> Arc<Tex> {
        while spread[0].max(spread[1]) > 4.0 && t.w.min(t.h) > 8 {
            t = self.made(Draw { a: Some(&t.view), ..Default::default() }, t.w.div_ceil(2), t.h.div_ceil(2));
            spread = spread.map(|s| s / 2.0);
        }
        for (way, s) in [([1.0 / t.w as f32, 0.0], spread[0]), ([0.0, 1.0 / t.h as f32], spread[1])] {
            if s > 0.08 {
                let params = Params { step: [way[0], way[1], s as f32, 0.0], ..Default::default() };
                t = self.made(Draw { pass: "blur", params, a: Some(&t.view), ..Default::default() }, t.w, t.h);
            }
        }
        t
    }

    /// Everything about a clip at this instant. `below` is what a camera clip looks at. `None` when
    /// nothing of it is on the canvas.
    fn card(&mut self, x: &Scene, l: &Layer, below: &Arc<Tex>) -> Result<Option<Card>> {
        let (c, s) = (l.clip, &l.state);
        let (cw, ch) = (x.w as f64, x.h as f64);
        let mut drawn = 1.0;
        // The shape of the clip before cropping, and what fills it.
        let mut shape = [cw, ch];
        let stuff = match &c.content {
            Content::Media { asset_id } => {
                let asset = x.p.asset(asset_id).ok_or_else(|| CoreError::not_found("Asset", asset_id))?;
                match self.media(x, asset, l) {
                    Ok(m) => {
                        shape = asset.video.as_ref().map_or(shape, |v| [v.width as f64, v.height as f64]);
                        m
                    }
                    Err(e) if x.o.strict => return Err(e),
                    Err(e) => return self.label(x, asset, &e).map(Some),
                }
            }
            Content::Text(t) => {
                drawn = largest(c, Property::Scale, c.transform.scale).clamp(0.01, 12.0);
                self.text(x, &t.text, &t.style, drawn, s.reveal)
            }
            Content::Solid(v) => {
                if v.aspect > 0.0 {
                    shape = [ch * v.aspect, ch];
                }
                let first = rgba(&v.color);
                let second = if v.to.is_empty() { first } else { rgba(&v.to) };
                let (sin, cos) = (v.angle.to_radians().sin() as f32, v.angle.to_radians().cos() as f32);
                let params = Params { kind: [1.0, 3.0, 0.0, 0.0], c0: premultiplied(first), c1: premultiplied(second), step: [-sin, cos, 0.0, 0.0], ..Default::default() };
                Stuff { params, a: None, b: None, texels: shape, alpha: first[3].min(second[3]) < 1.0 || v.aspect > 0.0, keep: None }
            }
            Content::Adjust => Self::picture(below.clone(), false),
        };
        let Stuff { mut params, mut a, mut b, texels, alpha, mut keep } = stuff;

        let at = |s: &State| match &c.content {
            Content::Text(t) => {
                let whole = Self::written(x, &t.style, &s.transform, texels, drawn);
                let (w, h) = (1.0 - s.crop.left - s.crop.right, 1.0 - s.crop.top - s.crop.bottom);
                Placed { w: whole.w * w, h: whole.h * h, ..whole }
            }
            _ => place(cw, ch, shape[0], shape[1], &s.crop, &s.transform),
        };
        let now = at(s);
        let mut cards = vec![if moves(c) { now } else { snapped(now) }];
        if c.motion_blur > 0.0 && moves(c) {
            let open = x.seq.rate.frame_ticks() as f64 * c.motion_blur;
            let moment = |f: f64| at(&c.state_at(x.t + (open * (f - 0.5)).round() as i64));
            let (first, last) = (moment(0.0), moment(1.0));
            let corner = |p: &Placed, u: f64, v: f64| p.to_canvas(u, v);
            let way = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(u, v)| {
                let (a, b) = (corner(&first, u, v), corner(&last, u, v));
                (a.0 - b.0).hypot(a.1 - b.1)
            });
            let n = (way.into_iter().fold(0.0, f64::max) / 1.5).ceil().clamp(1.0, MOMENTS as f64) as usize;
            if n > 1 {
                cards = (0..n).map(|i| moment((i as f64 + 0.5) / n as f64)).collect();
            }
        }

        let look = &s.look;
        let f = |v: f64| v as f32;
        params.crop = [f(s.crop.left), f(s.crop.top), f(1.0 - s.crop.left - s.crop.right), f(1.0 - s.crop.top - s.crop.bottom)];
        let seen = [texels[0] * params.crop[2] as f64, texels[1] * params.crop[3] as f64];
        params.size = [f(cards[0].w), f(cards[0].h), f(seen[0]), f(seen[1])];
        params.light = [look.exposure, look.contrast, look.highlights, look.shadows].map(f);
        params.tint = [look.temperature, look.tint, look.saturation, look.hue.to_radians()].map(f);
        params.kind[3] = params.light.iter().chain(&params.tint).any(|v| *v != 0.0) as u8 as f32;
        params.lens = [look.vignette, look.grain, look.aberration, look.pixelate].map(f);
        params.edge = [f(look.radius * cards[0].w.min(cards[0].h) / 2.0), f(l.opacity), x.seq.rate.frame_at(x.t) as f32, f(ch)];
        if s.mask.shape != Shape::None {
            params.mask = [s.mask.x, s.mask.y, s.mask.w, s.mask.h].map(f);
            let kind = if s.mask.shape == Shape::Ellipse { 2.0 } else { 1.0 };
            params.form = [kind, f(s.mask.feather), s.mask.invert as u8 as f32, 0.0];
        }
        if !c.key.color.is_empty() {
            let k = rgba(&c.key.color);
            params.key = [k[0], k[1], k[2], f(c.key.tolerance)];
            params.soft[..2].copy_from_slice(&[f(c.key.softness), f(c.key.spill)]);
            params.form[3] = 1.0;
        }

        let Some(mut area) = bounds(&cards, x.w, x.h) else { return Ok(None) };
        let mut margin = [0.0; 2];
        if look.blur > 0.0 || look.glow > 0.0 || look.sharpen > 0.0 {
            // These look at neighbouring pixels, so the picture is made on its own first.
            let k = (x.long() / texels[0].max(texels[1])).min(1.0);
            let own = texels.map(|v| (v * k).round().max(2.0));
            // Pixels of that picture for one pixel of the canvas.
            let per = [own[0] / cards[0].w, own[1] / cards[0].h];
            let blur = look.blur * look.blur * 0.04 * x.short();
            let halo = if look.glow > 0.0 { 0.02 * x.short() } else { 0.0 };
            // Room for the soft edge of anything that has an outline.
            let room = if alpha || params.form[3] > 0.0 { per.map(|p| ((blur.max(halo) * 2.6 * p / 32.0).ceil() * 32.0).min(1024.0)) } else { [0.0; 2] };
            let size = [own[0] + 2.0 * room[0], own[1] + 2.0 * room[1]];
            let flat = Placed { cx: size[0] / 2.0, cy: size[1] / 2.0, w: own[0], h: own[1], sin: 0.0, cos: 1.0, tilt: [0.0; 2], depth: 1.0 };
            let mut first = params;
            Self::moments(&mut first, &[flat], [0.0; 2]);
            first.size[..2].copy_from_slice(&[f(own[0]), f(own[1])]);
            first.edge = [f(look.radius * own[0].min(own[1]) / 2.0), 1.0, 0.0, f(ch)];
            first.lens[1] = 0.0;
            let edged = room[0] > 0.0;
            if !edged {
                (first.edge[0], first.lens[0]) = (0.0, 0.0);
                first.form[0] = 0.0;
            }
            let (w, h) = (size[0] as usize, size[1] as usize);
            let mut t = self.made(Draw { pass: "layer", params: first, a: a.as_ref(), b: b.as_ref(), area: None }, w, h);
            let step = |v: [f64; 4]| Params { step: v.map(f), ..Default::default() };
            if look.sharpen > 0.0 {
                let params = step([1.0 / t.w as f64, 1.0 / t.h as f64, look.sharpen * 1.6, 0.0]);
                t = self.made(Draw { pass: "sharp", params, a: Some(&t.view), ..Default::default() }, w, h);
            }
            if look.glow > 0.0 {
                let light = self.made(Draw { pass: "bright", a: Some(&t.view), ..Default::default() }, w, h);
                let light = self.blurred(light, per.map(|p| p * halo));
                let params = step([look.glow * 1.3, 0.0, 0.0, 0.0]);
                t = self.made(Draw { pass: "glow", params, a: Some(&t.view), b: Some(&light.view), area: None }, w, h);
            }
            if blur > 0.0 {
                t = self.blurred(t, per.map(|p| p * blur));
            }
            let plain = Params::default();
            params = Params { crop: plain.crop, orient: plain.orient, kind: [0.0; 4], light: plain.light, tint: plain.tint, ..params };
            params.size = [params.size[0], params.size[1], t.w as f32, t.h as f32];
            params.form[3] = 0.0;
            params.lens[2..].fill(0.0);
            if edged {
                (params.form[0], params.lens[0], params.edge[0]) = (0.0, 0.0, 0.0);
                margin = [room[0] / own[0], room[1] / own[1]];
                let wide = |p: &Placed| Placed { w: p.w * (1.0 + 2.0 * margin[0]), h: p.h * (1.0 + 2.0 * margin[1]), ..*p };
                area = bounds(&cards.iter().map(wide).collect::<Vec<_>>(), x.w, x.h).unwrap_or(area);
                params.size[0] *= f(1.0 + 2.0 * margin[0]);
                params.size[1] *= f(1.0 + 2.0 * margin[1]);
            }
            (a, b, keep) = (Some(t.view.clone()), None, Some(t));
        }
        Self::moments(&mut params, &cards, margin);
        Ok(Some(Card { params, a, b, area: Some(area), _keep: keep }))
    }

    /// A clip by itself on an empty canvas.
    fn alone(&mut self, x: &Scene, l: &Layer, below: &Arc<Tex>) -> Result<Arc<Tex>> {
        let card = self.card(x, l, below)?;
        Ok(match &card {
            Some(c) => self.made(c.draw(), x.w, x.h),
            None => self.empty(x),
        })
    }

    fn empty(&mut self, x: &Scene) -> Arc<Tex> {
        self.made(Draw { area: Some([0, 0, 1, 1]), ..Default::default() }, x.w, x.h)
    }

    fn over(&mut self, d: Draw, canvas: &Tex) {
        self.rec.draw(&self.gpu, d, &canvas.view, WORK, Onto::Over);
    }

    /// Puts a finished picture on the canvas with its blend mode.
    fn lay(&mut self, x: &Scene, canvas: Arc<Tex>, top: &Tex, blend: Blend) -> Arc<Tex> {
        if blend == Blend::Normal {
            self.over(Draw { a: Some(&top.view), ..Default::default() }, &canvas);
            return canvas;
        }
        let params = Params { step: [blend as u8 as f32, 0.0, 0.0, 0.0], ..Default::default() };
        self.made(Draw { pass: "blend", params, a: Some(&top.view), b: Some(&canvas.view), area: None }, x.w, x.h)
    }

    fn layer(&mut self, x: &Scene, canvas: Arc<Tex>, l: &Layer) -> Result<Arc<Tex>> {
        let camera = matches!(l.clip.content, Content::Adjust);
        let Some(card) = self.card(x, l, &canvas)? else { return Ok(if camera { self.empty(x) } else { canvas }) };
        if camera {
            if l.opacity >= 1.0 && l.state.mask.shape == Shape::None {
                return Ok(self.made(card.draw(), x.w, x.h));
            }
            let out = self.made(Draw { a: Some(&canvas.view), ..Default::default() }, x.w, x.h);
            self.over(card.draw(), &out);
            return Ok(out);
        }
        let shadow = l.state.look.shadow;
        if l.clip.blend == Blend::Normal && shadow <= 0.0 {
            self.over(card.draw(), &canvas);
            return Ok(canvas);
        }
        let own = self.made(card.draw(), x.w, x.h);
        if shadow > 0.0 {
            let soft = self.blurred(own.clone(), [0.018 * x.short(); 2]);
            let params = Params { step: [0.0, 0.01 * x.w.min(x.h) as f32 / x.h as f32, shadow as f32 * 0.8, 0.0], ..Default::default() };
            self.over(Draw { pass: "shade", params, a: Some(&soft.view), ..Default::default() }, &canvas);
        }
        Ok(self.lay(x, canvas, &own, l.clip.blend))
    }

    fn passage(&mut self, x: &Scene, canvas: Arc<Tex>, p: &Passage) -> Result<Arc<Tex>> {
        let from = self.alone(x, &p.from, &canvas)?;
        let to = self.alone(x, &p.to, &canvas)?;
        let (kind, progress) = (p.transition.kind, p.progress);
        let (dx, dy) = p.transition.direction.step();
        let soft = kind == TransitionKind::Blur;
        let step = if soft { [0.0, tf_core::eval::smooth(progress) as f32, 0.0, 0.0] } else { [kind as u8 as f32, progress as f32, dx as f32, dy as f32] };
        let params = Params { step, more: [x.w as f32 / x.h as f32, 0.0, 0.0, 0.0], c0: premultiplied(rgba(&p.transition.color)), ..Default::default() };
        let mut both = self.made(Draw { pass: "transition", params, a: Some(&from.view), b: Some(&to.view), area: None }, x.w, x.h);
        drop((from, to));
        if soft {
            both = self.blurred(both, [(progress * std::f64::consts::PI).sin().max(0.0) * 0.045 * x.short(); 2]);
        }
        Ok(self.lay(x, canvas, &both, p.to.clip.blend))
    }

    fn scene(&mut self, x: &Scene) -> Result<Arc<Tex>> {
        self.rec.restart();
        let mut canvas = self.empty(x);
        for n in nodes_at(x.seq, x.t) {
            canvas = match &n {
                Node::Layer(l) => self.layer(x, canvas, l)?,
                Node::Passage(p) => self.passage(x, canvas, p)?,
            };
        }
        for c in captions_at(x.seq, x.t) {
            let card = self.caption(x, &c.text, &x.seq.caption_style)?;
            self.over(card.draw(), &canvas);
        }
        Ok(canvas)
    }

    /// Renders the sequence at `t` for a canvas of `w` x `h` pixels.
    pub fn frame(&mut self, p: &Project, seq: &Sequence, t: Ticks, w: usize, h: usize, o: Options) -> Result<Canvas> {
        self.begin(p, seq, t, w, h, o)?.finish()
    }

    /// The same, without waiting for the graphics processor. Several can be on their way at once.
    pub fn begin(&mut self, p: &Project, seq: &Sequence, t: Ticks, w: usize, h: usize, o: Options) -> Result<Drawing> {
        let canvas = self.scene(&Scene { p, seq, t, w, h, o })?;
        let out = self.rec.texture(&self.gpu, w, h, TextureFormat::Rgba8Unorm);
        let params = Params { step: [1.0, 0.0, 0.0, 0.0], ..Default::default() };
        self.rec.draw(&self.gpu, Draw { params, a: Some(&canvas.view), ..Default::default() }, &out.view, TextureFormat::Rgba8Unorm, Onto::Clear);
        self.rec.submit(&self.gpu);
        Ok(Drawing { w, h, fetch: self.gpu.fetch(&out), gpu: self.gpu.clone() })
    }

    /// Renders into the picture of an encoder. The ticket tells when it is finished.
    pub fn film_frame(&mut self, p: &Project, seq: &Sequence, t: Ticks, to: &Surface, transparent: bool) -> Result<Ticket> {
        let canvas = self.scene(&Scene { p, seq, t, w: to.w, h: to.h, o: Options { strict: true } })?;
        let planes = to.textures(&self.gpu.device, true);
        let ten = (to.pixel == Pixel::P010) as u8 as f32;
        let passes: &[(&'static str, f32)] = match to.pixel {
            Pixel::Nv12 | Pixel::P010 => &[("to_y", ten), ("to_uv", ten)],
            Pixel::Bgra | Pixel::Half => &[("copy", !transparent as u8 as f32)],
        };
        for ((pass, flag), plane) in passes.iter().zip(planes) {
            let params = Params { step: [*flag, 0.0, 0.0, 0.0], ..Default::default() };
            let view = plane.create_view(&Default::default());
            self.rec.draw(&self.gpu, Draw { pass, params, a: Some(&canvas.view), ..Default::default() }, &view, plane.format(), Onto::Clear);
        }
        Ok(self.rec.submit(&self.gpu))
    }

    /// Copies the decoded picture bit by bit, when the canvas shows nothing but one untouched film
    /// of the same size and kind. `None` when there is more to draw.
    pub fn untouched(&mut self, p: &Project, seq: &Sequence, t: Ticks, to: &Surface) -> Result<Option<Ticket>> {
        let (w, h, pixel) = (to.w, to.h, to.pixel);
        let nodes = nodes_at(seq, t);
        let [Node::Layer(l)] = nodes.as_slice() else { return Ok(None) };
        let (c, s) = (l.clip, &l.state);
        let plain = Transform { fit: s.transform.fit, ..Default::default() };
        let clean = l.opacity == 1.0 && s.transform == plain && s.crop == Crop::default() && s.look == Look::default() && s.mask.shape == Shape::None;
        if !clean || c.blend != Blend::Normal || !c.key.color.is_empty() || captions_at(seq, t).next().is_some() {
            return Ok(None);
        }
        let Some(asset) = c.asset_id().and_then(|a| p.asset(a)).filter(|a| a.kind == AssetKind::Video) else { return Ok(None) };
        let source = self.lib.source(asset)?;
        let stream = source.stream()?;
        let same = stream.size == (w, h) && stream.orient == [1.0, 0.0, 0.0, 1.0] && stream.pixel == pixel && stream.matrix == Matrix::Bt709 && stream.transfer == Transfer::Sdr;
        if !same || c.reverse {
            return Ok(None);
        }
        let frame = stream.index.frame_at(l.source_time.clamp(0, asset.duration));
        let film = self.pictures.get(&source.key(), &stream, frame, None)?;
        // The encoder keeps pictures for a while. With a copy, the decoder has its memory back at once.
        self.rec.restart();
        for (from, to) in film.textures(&self.gpu.device, false).iter().zip(to.textures(&self.gpu.device, true)) {
            let (from, view) = (from.create_view(&Default::default()), to.create_view(&Default::default()));
            self.rec.draw(&self.gpu, Draw { pass: "same", a: Some(&from), ..Default::default() }, &view, to.format(), Onto::Clear);
        }
        Ok(Some(self.rec.submit(&self.gpu)))
    }

    /// Opens decoders for clips that start within `ahead`, so cuts play without a pause.
    #[allow(clippy::too_many_arguments)]
    pub fn prewarm(&mut self, p: &Project, seq: &Sequence, t: Ticks, ahead: Ticks, w: usize, h: usize, o: Options) {
        let x = Scene { p, seq, t, w, h, o };
        for track in seq.tracks.iter().filter(|t| t.kind == TrackKind::Video && !t.hidden) {
            for c in track.clips.iter().filter(|c| c.start > t && c.start - c.crossfade / 2 <= t + ahead && !c.reverse) {
                let Some(asset) = c.asset_id().and_then(|a| p.asset(a)).filter(|a| a.kind == AssetKind::Video) else { continue };
                let (Some(v), Ok(source)) = (&asset.video, self.lib.source(asset)) else { continue };
                if let Ok(stream) = source.stream() {
                    let frame = stream.index.frame_at(c.source_at(c.start - c.crossfade / 2).max(0));
                    let _ = self.pictures.prewarm(&source.key(), &stream, frame, Self::scale(&x, c, v, &stream));
                }
            }
        }
    }

    /// Lets go of memory when nobody needs pictures for a while.
    pub fn rest(&mut self, after: std::time::Duration) {
        if self.pictures.rest(after) {
            self.stills.clear();
            self.rec.rest();
        }
    }

    pub fn forget(&mut self, source: &str) {
        self.pictures.forget(source);
        self.stills.retain(|k, _| k.0 != source);
    }
}

pub fn preview_size(seq: &Sequence, long_side: usize) -> (usize, usize) {
    let k = (long_side as f64 / seq.width.max(seq.height) as f64).min(1.0);
    (even(seq.width as f64 * k), even(seq.height as f64 * k))
}
