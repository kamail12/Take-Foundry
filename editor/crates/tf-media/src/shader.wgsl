// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// Colours are gamma encoded BT.709 with premultiplied alpha, the way every editor mixes them.

struct Params {
    // Three rows for each moment of the open shutter: canvas pixels to 0..1 inside the card.
    inv: array<vec4f, 48>,
    crop: vec4f,    // visible part of the picture: left, top, width, height
    orient: vec4f,  // turns display directions into stored ones
    size: vec4f,    // card in pixels, visible texels
    kind: vec4f,    // moments, source (0 premultiplied, 1 straight, 2 film, 3 colour), transfer, graded
    light: vec4f,   // exposure, contrast, highlights, shadows
    tint: vec4f,    // temperature, tint, saturation, hue in radians
    lens: vec4f,    // vignette, grain, aberration, pixelate
    edge: vec4f,    // radius in pixels, opacity, seed, height of the canvas
    mask: vec4f,    // centre, size
    form: vec4f,    // mask shape, feather, invert, colour key on
    key: vec4f,     // colour, tolerance
    soft: vec4f,    // softness, spill, kr, kb
    c0: vec4f,      // film: offset and scale of luma, then of colour. Otherwise a colour
    c1: vec4f,
    step: vec4f,
    more: vec4f,
}

@group(0) @binding(0) var<uniform> P: Params;
@group(0) @binding(1) var a: texture_2d<f32>;
@group(0) @binding(2) var b: texture_2d<f32>;
@group(0) @binding(3) var s: sampler;

const LUMA = vec3f(0.2126, 0.7152, 0.0722);
const PI = 3.14159265;

struct V { @builtin(position) p: vec4f, @location(0) uv: vec2f }

@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
    let q = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return V(vec4f(q * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), q);
}

fn hash(v: vec3u) -> f32 {
    var x = v * 1664525u + 1013904223u;
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    x ^= x >> vec3u(16u);
    x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
    return f32(x.x >> 8u) / 16777215.0;
}

// ---- One clip ----

fn film() -> bool { return P.kind.y == 2.0; }

fn raw(p: vec2f) -> vec4f {
    let c = textureSampleLevel(a, s, p, 0.0);
    if (film()) {
        // Colour samples sit on the even columns of luma.
        let at = p + vec2f(0.25, 0.0) / vec2f(textureDimensions(b));
        return vec4f(c.r, textureSampleLevel(b, s, at, 0.0).rg, 1.0);
    }
    if (P.kind.y == 1.0) { return vec4f(c.rgb * c.a, c.a); }
    return c;
}

// Catmull-Rom in nine bilinear samples. On a whole pixel it returns exactly that pixel.
fn cubic(p: vec2f) -> vec4f {
    let size = vec2f(textureDimensions(a));
    let at = p * size;
    let c = floor(at - 0.5) + 0.5;
    let f = at - c;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let t0 = (c - 1.0) / size;
    let t12 = (c + w2 / w12) / size;
    let t3 = (c + 2.0) / size;
    var out = raw(vec2f(t12.x, t12.y)) * w12.x * w12.y;
    out += raw(vec2f(t0.x, t0.y)) * w0.x * w0.y + raw(vec2f(t12.x, t0.y)) * w12.x * w0.y + raw(vec2f(t3.x, t0.y)) * w3.x * w0.y;
    out += raw(vec2f(t0.x, t12.y)) * w0.x * w12.y + raw(vec2f(t3.x, t12.y)) * w3.x * w12.y;
    out += raw(vec2f(t0.x, t3.y)) * w0.x * w3.y + raw(vec2f(t12.x, t3.y)) * w12.x * w3.y + raw(vec2f(t3.x, t3.y)) * w3.x * w3.y;
    if (film()) { out = vec4f(out.x, raw(p).yz, 1.0); }
    return out;
}

// 0..1 inside the card to 0..1 inside the stored picture.
fn stored(uv: vec2f) -> vec2f {
    let inset = min(0.5 / P.size.zw, vec2f(0.5));
    let d = P.crop.xy + clamp(uv, inset, 1.0 - inset) * P.crop.zw - 0.5;
    return vec2f(dot(P.orient.xy, d), dot(P.orient.zw, d)) + 0.5;
}

fn hdr(e: vec3f) -> vec3f {
    // Linear light, 1 is the white of an ordinary screen (203 nits).
    var l: vec3f;
    if (P.kind.z == 1.0) {
        let lin = select((exp((e - 0.55991073) / 0.17883277) + 0.28466892) / 12.0, e * e / 3.0, e <= vec3f(0.5));
        l = lin * pow(max(dot(lin, vec3f(0.2627, 0.6780, 0.0593)), 1e-6), 0.2) * (1000.0 / 203.0);
    } else {
        let p = pow(max(e, vec3f(0.0)), vec3f(1.0 / 78.84375));
        l = pow(max(p - 0.8359375, vec3f(0.0)) / (18.8515625 - 18.6875 * p), vec3f(1.0 / 0.1593017578)) * (10000.0 / 203.0);
    }
    var c = vec3f(dot(l, vec3f(1.6605, -0.5876, -0.0728)), dot(l, vec3f(-0.1246, 1.1329, -0.0083)), dot(l, vec3f(-0.0182, -0.1006, 1.1187)));
    c = max(c, vec3f(0.0));
    // Everyday brightness stays, highlights roll off.
    let m = max(c.r, max(c.g, c.b));
    let k = 0.6;
    if (m > k) { c *= (k + (1.0 - k) * (1.0 - exp(-(m - k) / (1.0 - k)))) / m; }
    return pow(c, vec3f(1.0 / 2.2));
}

fn colour(r: vec4f) -> vec4f {
    if (!film()) { return r; }
    let y = (r.x - P.c0.x) * P.c0.y;
    let c = (r.yz - P.c0.z) * P.c0.w;
    let kr = P.soft.z;
    let kb = P.soft.w;
    let kg = 1.0 - kr - kb;
    let rgb = vec3f(y + 2.0 * (1.0 - kr) * c.y, y - 2.0 * (kb * (1.0 - kb) * c.x + kr * (1.0 - kr) * c.y) / kg, y + 2.0 * (1.0 - kb) * c.x);
    if (P.kind.z > 0.0) { return vec4f(hdr(clamp(rgb, vec3f(0.0), vec3f(1.0))), 1.0); }
    return vec4f(rgb, 1.0);
}

// The picture at a place on the card, averaged over the area one canvas pixel covers.
fn picture(uv: vec2f, dx: vec2f, dy: vec2f, most: f32) -> vec4f {
    if (P.kind.y == 3.0) {
        let d = P.step.xy;
        return mix(P.c0, P.c1, clamp(dot(uv - 0.5, d) / (abs(d.x) + abs(d.y)) + 0.5, 0.0, 1.0));
    }
    let n = vec2f(length(dx * P.size.zw), length(dy * P.size.zw));
    if (max(n.x, n.y) < 1.01) { return colour(cubic(stored(uv))); }
    let taps = clamp(ceil(n - 0.01), vec2f(1.0), vec2f(most));
    var sum = vec4f(0.0);
    for (var j = 0.0; j < taps.y; j += 1.0) {
        for (var i = 0.0; i < taps.x; i += 1.0) {
            sum += raw(stored(uv + dx * ((i + 0.5) / taps.x - 0.5) + dy * ((j + 0.5) / taps.y - 0.5)));
        }
    }
    return colour(sum / (taps.x * taps.y));
}

fn chroma(c: vec3f) -> vec2f {
    let y = dot(c, LUMA);
    return vec2f((c.b - y) / 1.8556, (c.r - y) / 1.5748);
}

fn keyed(c: vec4f) -> vec4f {
    let target_ = chroma(P.key.rgb);
    let own = chroma(c.rgb);
    let from_ = P.key.w * 0.5;
    let k = smoothstep(from_, from_ + P.soft.x * 0.5 + 0.004, distance(own, target_));
    let way = target_ / max(length(target_), 1e-4);
    let tinge = way * max(dot(own, way), 0.0) * P.soft.y;
    let y = dot(c.rgb, LUMA);
    let left = own - tinge;
    let r = y + 1.5748 * left.y;
    let bl = y + 1.8556 * left.x;
    return vec4f(r, (y - LUMA.r * r - LUMA.b * bl) / LUMA.g, bl, 1.0) * k * c.a;
}

fn graded(from_: vec3f) -> vec3f {
    let warm = P.tint.x;
    let pink = P.tint.y;
    var c = from_ * exp2(P.light.x / 2.2) * vec3f(1.0 + 0.22 * warm + 0.06 * pink, 1.0 - 0.16 * pink, 1.0 - 0.22 * warm + 0.06 * pink);
    if (P.tint.w != 0.0) {
        // Turns colours around the grey axis and keeps their lightness.
        let y = dot(c, LUMA);
        let q = chroma(c);
        let t = vec2f(q.x * cos(P.tint.w) - q.y * sin(P.tint.w), q.x * sin(P.tint.w) + q.y * cos(P.tint.w));
        let r = y + 1.5748 * t.y;
        let bl = y + 1.8556 * t.x;
        c = vec3f(r, (y - LUMA.r * r - LUMA.b * bl) / LUMA.g, bl);
    }
    c = clamp(c, vec3f(0.0), vec3f(1.0));
    // Both ends of the curve move the lightness, so colours keep their hue.
    let l = dot(c, LUMA);
    let d = 1.0 - l;
    var m = l + l * d * d * d * P.light.w * select(0.9, 2.2, P.light.w > 0.0);
    m += (1.0 - m) * m * m * m * P.light.z * select(1.8, 0.9, P.light.z > 0.0);
    c = min(c * (m / max(l, 1e-4)), vec3f(1.0));
    c = (c - 0.5) * (1.0 + P.light.y) + 0.5;
    return mix(vec3f(dot(c, LUMA)), c, 1.0 + P.tint.z);
}

// Signed distance to a box with round corners, negative inside.
fn box(q: vec2f, half: vec2f, r: f32) -> f32 {
    let d = abs(q) - half + r;
    return length(max(d, vec2f(0.0))) + min(max(d.x, d.y), 0.0) - r;
}

fn local(px: vec2f, i: i32) -> vec2f {
    let h = vec3f(px, 1.0);
    let w = dot(P.inv[i * 3 + 2].xyz, h);
    if (w < 1e-6) { return vec2f(-9.0); }
    return vec2f(dot(P.inv[i * 3].xyz, h), dot(P.inv[i * 3 + 1].xyz, h)) / w;
}

fn card(px: vec2f, i: i32, most: f32) -> vec4f {
    var uv = local(px, i);
    var dx = local(px + vec2f(1.0, 0.0), i) - uv;
    var dy = local(px + vec2f(0.0, 1.0), i) - uv;
    // How much of the card one pixel spans.
    let per = max(sqrt(dx * dx + dy * dy), vec2f(1e-9));
    let near = clamp(min(uv, 1.0 - uv) / per + 0.501, vec2f(0.0), vec2f(1.0));
    var cover = near.x * near.y;
    if (cover <= 0.0) { return vec4f(0.0); }
    let grown = P.size.xy * per;
    let zoom = max(grown.x, grown.y);
    if (P.edge.x > 0.0) { cover *= clamp(0.5 - box((uv - 0.5) * P.size.xy, P.size.xy * 0.5, P.edge.x) / zoom, 0.0, 1.0); }
    if (P.form.x > 0.0) {
        let half = P.mask.zw * P.size.xy * 0.5;
        let q = (uv - P.mask.xy) * P.size.xy;
        let short = max(min(half.x, half.y), 1e-3);
        var d = box(q, half, 0.0);
        if (P.form.x > 1.5) { d = (length(q / max(half, vec2f(1e-3))) - 1.0) * short; }
        let blur = P.form.y * short + 0.5 * zoom;
        var m = clamp(0.5 - 0.5 * d / blur, 0.0, 1.0);
        if (P.form.y > 0.0) { m = m * m * (3.0 - 2.0 * m); }
        cover *= select(m, 1.0 - m, P.form.z > 0.0);
    }
    let whole = uv;
    if (P.lens.w > 0.0) {
        let cell = vec2f(max(P.lens.w * P.lens.w * 0.16 * min(P.size.x, P.size.y), 1.0)) / P.size.xy;
        // Blocks grow from the middle, so they do not crawl while their size changes.
        uv = (floor((uv - 0.5) / cell) + 0.5) * cell + 0.5;
        dx = vec2f(cell.x, 0.0);
        dy = vec2f(0.0, cell.y);
    }
    var c = picture(uv, dx, dy, most);
    if (P.lens.z > 0.0) {
        let drift = (uv - 0.5) * P.lens.z * 0.03;
        let r = picture(uv + drift, dx, dy, most);
        let l = picture(uv - drift, dx, dy, most);
        c = vec4f(r.r, c.g, l.b, max(c.a, max(r.a, l.a)));
    }
    if (P.form.w > 0.0 && c.a > 0.0) { c = keyed(vec4f(c.rgb / c.a, c.a)); }
    if (P.kind.w > 0.0 && c.a > 0.0) { c = vec4f(graded(c.rgb / c.a) * c.a, c.a); }
    if (P.lens.x > 0.0) {
        c = vec4f(c.rgb * (1.0 - P.lens.x * smoothstep(0.25, 1.05, length(whole - 0.5) * 1.41421356)), c.a);
    }
    return c * cover;
}

@fragment fn layer(v: V) -> @location(0) vec4f {
    let n = i32(P.kind.x);
    let most = select(8.0, 2.0, n > 4);
    var sum = vec4f(0.0);
    for (var i = 0; i < n; i++) { sum += card(v.p.xy, i, most); }
    var c = sum / f32(n);
    if (P.lens.y > 0.0) {
        let at = vec2u(v.p.xy * 1080.0 / P.edge.w);
        let grain = hash(vec3u(at, u32(P.edge.z))) + hash(vec3u(at, u32(P.edge.z) + 7919u)) - 1.0;
        let l = clamp(dot(c.rgb, LUMA), 0.0, 1.0);
        c = vec4f(c.rgb + grain * P.lens.y * (0.04 + 0.3 * l * (1.0 - l)) * c.a, c.a);
    }
    return c * P.edge.y;
}

// ---- Whole pictures ----

@fragment fn copy(v: V) -> @location(0) vec4f {
    let c = textureSampleLevel(a, s, v.uv, 0.0);
    return vec4f(c.rgb, select(c.a, 1.0, P.step.x > 0.0));
}

@fragment fn same(v: V) -> @location(0) vec4f { return textureLoad(a, vec2i(v.p.xy), 0); }

@fragment fn blur(v: V) -> @location(0) vec4f {
    let k = -0.5 / (P.step.z * P.step.z);
    var sum = textureSampleLevel(a, s, v.uv, 0.0);
    var all = 1.0;
    for (var i = 1.0; i <= ceil(3.0 * P.step.z); i += 2.0) {
        let w1 = exp(k * i * i);
        let w2 = exp(k * (i + 1.0) * (i + 1.0));
        let w = w1 + w2;
        let d = P.step.xy * (i + w2 / w);
        sum += (textureSampleLevel(a, s, v.uv + d, 0.0) + textureSampleLevel(a, s, v.uv - d, 0.0)) * w;
        all += 2.0 * w;
    }
    return sum / all;
}

@fragment fn bright(v: V) -> @location(0) vec4f {
    let c = textureSampleLevel(a, s, v.uv, 0.0);
    let l = max(c.r, max(c.g, c.b));
    return c * smoothstep(0.45, 0.95, l);
}

@fragment fn glow(v: V) -> @location(0) vec4f {
    let c = textureSampleLevel(a, s, v.uv, 0.0);
    let g = clamp(textureSampleLevel(b, s, v.uv, 0.0).rgb * P.step.x, vec3f(0.0), vec3f(1.0));
    return vec4f(1.0 - (1.0 - clamp(c.rgb, vec3f(0.0), vec3f(1.0))) * (1.0 - g), max(c.a, max(g.r, max(g.g, g.b))));
}

@fragment fn sharp(v: V) -> @location(0) vec4f {
    let d = P.step.xy;
    let c = textureSampleLevel(a, s, v.uv, 0.0);
    var around = vec4f(0.0);
    for (var i = 0; i < 4; i++) {
        around += textureSampleLevel(a, s, v.uv + d * vec2f(f32(i & 1) * 2.0 - 1.0, f32(i >> 1) * 2.0 - 1.0), 0.0);
    }
    let e = c.rgb + (c.rgb - around.rgb * 0.25) * P.step.z;
    return vec4f(clamp(e, vec3f(0.0), vec3f(max(c.a, 1e-4))), c.a);
}

// Soft dark shape of a clip, a little lower than the clip itself.
@fragment fn shade(v: V) -> @location(0) vec4f {
    return vec4f(0.0, 0.0, 0.0, textureSampleLevel(a, s, v.uv - P.step.xy, 0.0).a * P.step.z);
}

fn mixed(d: vec3f, c: vec3f) -> vec3f {
    switch (i32(P.step.x)) {
        case 1: { return d * c; }
        case 2: { return d + c - d * c; }
        case 3: { return select(1.0 - 2.0 * (1.0 - d) * (1.0 - c), 2.0 * d * c, d <= vec3f(0.5)); }
        case 4: { return min(d + c, vec3f(1.0)); }
        case 5: { return min(d, c); }
        case 6: { return max(d, c); }
        case 7: {
            let g = select(sqrt(d), ((16.0 * d - 12.0) * d + 4.0) * d, d <= vec3f(0.25));
            return select(d + (2.0 * c - 1.0) * (g - d), d - (1.0 - 2.0 * c) * d * (1.0 - d), c <= vec3f(0.5));
        }
        case 8: { return abs(d - c); }
        default: { return c; }
    }
}

// a over b with a blend mode.
@fragment fn blend(v: V) -> @location(0) vec4f {
    let top = clamp(textureSampleLevel(a, s, v.uv, 0.0), vec4f(0.0), vec4f(1.0));
    let low = clamp(textureSampleLevel(b, s, v.uv, 0.0), vec4f(0.0), vec4f(1.0));
    let c = top.rgb / max(top.a, 1e-5);
    let d = low.rgb / max(low.a, 1e-5);
    let rgb = top.rgb * (1.0 - low.a) + low.rgb * (1.0 - top.a) + top.a * low.a * mixed(d, min(c, vec3f(1.0)));
    return vec4f(rgb, top.a + low.a * (1.0 - top.a));
}

// ---- From one picture to the next ----

fn old(uv: vec2f) -> vec4f { return textureSampleLevel(a, s, uv, 0.0); }
fn new_(uv: vec2f) -> vec4f { return textureSampleLevel(b, s, uv, 0.0); }
fn mirror(uv: vec2f) -> vec2f { return 1.0 - abs(1.0 - fract(uv * 0.5) * 2.0); }
fn inside(uv: vec2f) -> bool { return all(uv >= vec2f(0.0)) && all(uv <= vec2f(1.0)); }

@fragment fn transition(v: V) -> @location(0) vec4f {
    let p = P.step.y;
    let way = P.step.zw;
    let uv = v.uv;
    let aspect = P.more.x;
    let swell = sin(PI * p);
    switch (i32(P.step.x)) {
        case 1: { // dip
            if (p < 0.5) { return mix(old(uv), P.c0, 2.0 * p); }
            return mix(P.c0, new_(uv), 2.0 * p - 1.0);
        }
        case 2: { // wipe
            let soft = 0.01;
            let edge = p * (1.0 + 2.0 * soft) - soft;
            return mix(new_(uv), old(uv), smoothstep(edge - soft, edge + soft, dot(uv - 0.5, way) + 0.5));
        }
        case 3: { // slide
            let q = uv + way * (1.0 - p);
            if (inside(q)) { let n = new_(q); return n + old(uv) * (1.0 - n.a); }
            return old(uv);
        }
        case 4: { // push
            let q = uv - way * p;
            if (inside(q)) { return old(q); }
            return new_(q + way);
        }
        case 5: { // iris
            let soft = 0.004;
            let edge = p * (length(vec2f(aspect, 1.0)) * 0.5 + 2.0 * soft) - soft;
            return mix(new_(uv), old(uv), smoothstep(edge - soft, edge + soft, length((uv - 0.5) * vec2f(aspect, 1.0))));
        }
        case 6: { // zoom
            let q = min(2.0 * p, 1.0);
            let r = max(2.0 * p - 1.0, 0.0);
            let za = 1.0 + 2.0 * q * q;
            let zb = 1.0 - 0.6 * (1.0 - r) * (1.0 - r);
            var x = vec4f(0.0);
            var y = vec4f(0.0);
            for (var i = 0; i < 16; i++) {
                let k = 1.0 + 0.4 * swell * (f32(i) / 15.0 - 0.5);
                x += old(mirror((uv - 0.5) / (za * k) + 0.5));
                y += new_(mirror((uv - 0.5) / (zb * k) + 0.5));
            }
            return mix(x, y, smoothstep(0.42, 0.58, p)) / 16.0;
        }
        case 7: { // whip
            var x = vec4f(0.0);
            for (var i = 0; i < 24; i++) {
                let q = uv - way * (p + 0.45 * swell * (f32(i) / 23.0 - 0.5));
                if (inside(q)) { x += old(q); } else { x += new_(mirror(q + way)); }
            }
            return x / 24.0;
        }
        case 8: { // spin
            var x = vec4f(0.0);
            var y = vec4f(0.0);
            let q = min(2.0 * p, 1.0);
            let r = 1.0 - max(2.0 * p - 1.0, 0.0);
            let sense = select(1.0, -1.0, way.x + way.y > 0.0);
            for (var i = 0; i < 16; i++) {
                let k = 0.25 * swell * (f32(i) / 15.0 - 0.5);
                x += old(mirror(turned(uv, sense * (1.9 * q * q + k), aspect)));
                y += new_(mirror(turned(uv, sense * (k - 1.9 * r * r), aspect)));
            }
            return mix(x, y, smoothstep(0.42, 0.58, p)) / 16.0;
        }
        case 10: { // flash
            let f = pow(1.0 - abs(2.0 * p - 1.0), 3.0) * 1.3;
            let c = mix(old(uv), new_(uv), smoothstep(0.45, 0.55, p));
            return min(c + f, vec4f(1.0));
        }
        case 11: { // glitch
            let tick = u32(p * 14.0);
            let band = hash(vec3u(u32(uv.y * 11.0), tick, 3u));
            let row = hash(vec3u(u32(uv.y * mix(18.0, 60.0, band)), tick, 1u));
            var shift = 0.0;
            if (row > 0.55) { shift = (hash(vec3u(u32(row * 9999.0), tick, 2u)) - 0.5) * 0.35 * swell; }
            let q = mirror(uv + vec2f(shift, 0.0));
            let split = vec2f(0.012 * swell * (1.0 + 2.0 * band), 0.0);
            let next = p + (row - 0.5) * 0.7 * swell > 0.5;
            if (next) { return vec4f(new_(q + split).r, new_(q).g, new_(q - split).b, new_(q).a); }
            return vec4f(old(q + split).r, old(q).g, old(q - split).b, old(q).a);
        }
        case 12: { // pixelate
            let rows = exp2(mix(9.0, 3.6, swell));
            let grid = vec2f(rows * aspect, rows);
            let cell = floor((uv - 0.5) * grid);
            var x = vec4f(0.0);
            for (var i = 0; i < 16; i++) {
                let q = (cell + (vec2f(f32(i & 3), f32(i >> 2)) + 0.5) * 0.25) / grid + 0.5;
                x += mix(old(q), new_(q), smoothstep(0.4, 0.6, p));
            }
            return x / 16.0;
        }
        default: { return mix(old(uv), new_(uv), p); }
    }
}

fn turned(uv: vec2f, angle: f32, aspect: f32) -> vec2f {
    let d = (uv - 0.5) * vec2f(aspect, 1.0);
    let c = cos(angle);
    let n = sin(angle);
    return vec2f(d.x * c - d.y * n, d.x * n + d.y * c) / vec2f(aspect, 1.0) + 0.5;
}

// ---- For encoders: BT.709, video range. step.x is 1 for ten bits ----

fn code(v: vec2f, base: vec2f, span: vec2f) -> vec2f {
    if (P.step.x > 0.0) { return clamp(round(v * span * 4.0 + base * 4.0), vec2f(0.0), vec2f(1023.0)) * 64.0 / 65535.0; }
    return (v * span + base) / 255.0;
}

@fragment fn to_y(v: V) -> @location(0) vec4f {
    let c = textureLoad(a, vec2i(v.p.xy), 0).rgb;
    return vec4f(code(vec2f(dot(c, LUMA)), vec2f(16.0), vec2f(219.0)), 0.0, 1.0);
}

@fragment fn to_uv(v: V) -> @location(0) vec4f {
    // Weights 1-2-1 across around the even column, both lines of the pair.
    let px = 1.0 / vec2f(textureDimensions(a));
    let at = vec2f(v.p.x * 2.0 - 0.5, v.p.y * 2.0);
    let c = (textureSampleLevel(a, s, (at - vec2f(0.5, 0.0)) * px, 0.0).rgb + textureSampleLevel(a, s, (at + vec2f(0.5, 0.0)) * px, 0.0).rgb) * 0.5;
    return vec4f(code(chroma(c), vec2f(128.0), vec2f(224.0)), 0.0, 1.0);
}
