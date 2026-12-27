// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// Building blocks for a rough film: plain shapes, flat light, movement from keys.
// Units are metres. Forward is -Z, right is +X, up is +Y. Colours are what the camera should see.
import * as THREE from 'three'
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js'
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js'

const materials = new Map()
/** One material per look, so that everything alike can be drawn in one go. */
export function paint(color, { opacity = 1, glow = false, smooth = false } = {}) {
  const id = `${color} ${opacity} ${glow} ${smooth}`
  if (!materials.has(id)) {
    const look = { color, side: THREE.DoubleSide, transparent: opacity < 1, opacity, depthWrite: opacity === 1 }
    const m = glow ? new THREE.MeshBasicMaterial(look) : new THREE.MeshLambertMaterial({ ...look, flatShading: !smooth })
    materials.set(id, m)
  }
  return materials.get(id)
}

const put = (geometry, color, at = [0, 0, 0], turn = [0, 0, 0], look) => {
  const m = new THREE.Mesh(geometry, color.isMaterial ? color : paint(color, look))
  m.position.set(...at)
  m.rotation.set(...turn)
  m.castShadow = m.receiveShadow = m.material.opacity === 1
  return m
}
export const box = (size, color, at, turn, look) => put(new THREE.BoxGeometry(...size), color, at, turn, look)
export const soft = (size, r, color, at, turn) => put(new RoundedBoxGeometry(...size, 2, r), color, at, turn)
/** Upright cylinder or cone, `at` is the middle of its foot. */
export const pole = (top, foot, height, color, at = [0, 0, 0], sides = 16, turn) => put(new THREE.CylinderGeometry(top, foot, height, sides).translate(0, height / 2, 0), color, at, turn)
export const ball = (r, color, at, squash = [1, 1, 1]) => put(new THREE.SphereGeometry(r, 14, 10).scale(...squash), color, at)
export const ring = (r, tube, color, at, turn) => put(new THREE.TorusGeometry(r, tube, 8, 28), color, at, turn)
export function group(...parts) {
  const g = new THREE.Group()
  for (const p of parts.flat()) g.add(p)
  return g
}

/** Skin over cross-sections. Each section is [z, [[x, y], …]] with the same number of points. */
export function loft(sections, color, { open = false, closed = true, glow = false } = {}) {
  const n = sections[0][1].length
  const v = [], ix = []
  for (const [z, ps] of sections) for (const [x, y] of ps) v.push(x, y, z)
  for (let s = 0; s + 1 < sections.length; s++)
    for (let i = 0; i < (closed ? n : n - 1); i++) {
      const a = s * n + i, b = s * n + ((i + 1) % n)
      ix.push(a, b, a + n, b, b + n, a + n)
    }
  // The ends get corners of their own, so the skin stays round and the cut stays sharp.
  if (!open) for (const s of [0, sections.length - 1]) {
    const first = v.length / 3
    for (const [x, y] of sections[s][1]) v.push(x, y, sections[s][0])
    for (let i = 1; i + 1 < n; i++) ix.push(first, first + i, first + i + 1)
  }
  const g = new THREE.BufferGeometry()
  g.setAttribute('position', new THREE.Float32BufferAttribute(v, 3))
  g.setIndex(ix)
  g.computeVertexNormals()
  return put(g, color, undefined, undefined, { glow, smooth: true })
}

/** Melts a group that never changes into one mesh per material. */
export function bake(g) {
  g.updateMatrixWorld(true)
  const back = g.matrixWorld.clone().invert()
  const lots = new Map()
  g.traverse((m) => {
    if (!m.isMesh) return
    let geo = m.geometry.index ? m.geometry.toNonIndexed() : m.geometry.clone()
    for (const k of Object.keys(geo.attributes)) if (k !== 'position' && k !== 'normal') geo.deleteAttribute(k)
    geo.applyMatrix4(new THREE.Matrix4().multiplyMatrices(back, m.matrixWorld))
    const id = `${m.material.uuid} ${m.castShadow}`
    if (!lots.has(id)) lots.set(id, { m, geos: [] })
    lots.get(id).geos.push(geo)
  })
  const out = new THREE.Group()
  for (const { m, geos } of lots.values()) {
    const one = new THREE.Mesh(mergeGeometries(geos), m.material)
    one.castShadow = m.castShadow
    one.receiveShadow = m.receiveShadow
    out.add(one)
  }
  out.position.copy(g.position)
  return out
}

/** Smooth value between keys [[frame, value], …]. A value is a number or a list. Never overshoots. */
export function between(keys, f) {
  const last = keys.length - 1
  if (f <= keys[0][0]) return keys[0][1]
  if (f >= keys[last][0]) return keys[last][1]
  let i = 0
  while (keys[i + 1][0] <= f) i++
  const one = (get) => {
    const x = (k) => keys[k][0], y = (k) => get(keys[k][1])
    const slope = (k) => (y(k + 1) - y(k)) / (x(k + 1) - x(k))
    const tangent = (k) => {
      if (k === 0 || k === last) return k === 0 ? slope(0) : slope(last - 1)
      const a = slope(k - 1), b = slope(k)
      if (a * b <= 0) return 0
      const w1 = 2 * (x(k + 1) - x(k)) + x(k) - x(k - 1), w2 = x(k + 1) - x(k) + 2 * (x(k) - x(k - 1))
      return (w1 + w2) / (w1 / a + w2 / b)
    }
    const h = x(i + 1) - x(i), u = (f - x(i)) / h
    return y(i) * (1 + 2 * u) * (1 - u) ** 2 + h * tangent(i) * u * (1 - u) ** 2 + y(i + 1) * u * u * (3 - 2 * u) + h * tangent(i + 1) * u * u * (u - 1)
  }
  return Array.isArray(keys[i][1]) ? keys[i][1].map((_, c) => one((v) => v[c])) : one((v) => v)
}

/** A camera path through keys [[frame, [numbers]], …]: one flowing curve, without a stop or a jerk at any key. */
export function glide(keys) {
  const n = keys.length, t = keys.map((k) => k[0])
  const curves = keys[0][1].map((_, c) => {
    // Natural cubic spline: m is the bend at every key.
    const y = keys.map((k) => k[1][c]), m = Array(n).fill(0), u = Array(n).fill(0), w = Array(n).fill(0)
    for (let i = 1; i < n - 1; i++) {
      const a = t[i] - t[i - 1], b = t[i + 1] - t[i], p = 2 * (a + b) - a * w[i - 1]
      w[i] = b / p
      u[i] = (6 * ((y[i + 1] - y[i]) / b - (y[i] - y[i - 1]) / a) - a * u[i - 1]) / p
    }
    for (let i = n - 2; i > 0; i--) m[i] = u[i] - w[i] * m[i + 1]
    return { y, m }
  })
  return (f) => {
    const g = Math.min(Math.max(f, t[0]), t[n - 1])
    let i = 0
    while (i < n - 2 && t[i + 1] <= g) i++
    const h = t[i + 1] - t[i], b = (g - t[i]) / h, a = 1 - b
    return curves.map(({ y, m }) => a * y[i] + b * y[i + 1] + (((a ** 3 - a) * m[i] + (b ** 3 - b) * m[i + 1]) * h * h) / 6)
  }
}

/**
 * Draws one take without a cut. `path` holds the camera: { fps, fov, keys, ride, aim, lens, mount }.
 * keys: [[frame, [right, up, back, turn, tilt, roll]], …] in metres and degrees. Turn 0 looks to -Z, more turns left.
 * ride: [[frame, [x, z]], …] or [x, y, z], what the camera rides along with. The keys count from there.
 * aim: [[frame, [right, up, back]], …], points to look at, counted like the keys, instead of turn, tilt and roll.
 * lens: [[frame, [roll, fov]], …], used together with aim.
 * mount: [[frame, 0 to 1], …], how firmly the camera sits on the object `on`. At 1 it tilts and shakes with it, as in a cockpit.
 * `pose(f, eye, camera)` puts everything where it is on frame f.
 */
export function take({ canvas, width, height }, { scene, path, pose, on }) {
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true })
  renderer.setSize(width, height, false)
  renderer.shadowMap.enabled = true
  const camera = new THREE.PerspectiveCamera(path.fov ?? 45, width / height, path.near ?? 0.02, path.far ?? 900)
  camera.rotation.order = 'YXZ'
  scene.add(camera)
  const flow = glide(path.keys), sight = path.aim && glide(path.aim), rad = Math.PI / 180
  const ride = new THREE.Vector3(), offset = new THREE.Vector3(), lean = new THREE.Quaternion()
  return (t) => {
    const f = t * (path.fps ?? 24)
    const [x, y, z, turn = 0, tilt = 0, roll = 0] = flow(f), at = path.ride ? between(path.ride, f) : [0, 0]
    ride.set(at[0], at.length > 2 ? at[1] : 0, at[at.length - 1])
    offset.set(x, y, z)
    camera.position.copy(ride).add(offset)
    camera.rotation.set(tilt * rad, turn * rad, roll * rad)
    pose?.(f, camera.position, camera)
    const firm = on && path.mount ? between(path.mount, f) : 0
    lean.identity()
    if (firm > 0) {
      lean.slerp(on.quaternion, firm)
      ride.lerp(on.position, firm)
      camera.position.copy(ride).add(offset.applyQuaternion(lean))
      camera.quaternion.premultiply(lean)
    }
    if (sight) {
      const [lens, fov] = path.lens ? between(path.lens, f) : [0, path.fov ?? 45]
      camera.up.set(0, 1, 0).applyQuaternion(lean)
      camera.lookAt(offset.set(...sight(f)).applyQuaternion(lean).add(ride))
      camera.rotateZ(lens * rad)
      camera.fov = fov
      camera.updateProjectionMatrix()
    }
    renderer.render(scene, camera)
    return camera
  }
}

/** A part arrives: hidden before `from`, flies in from `away`, sits still from `to` on. */
export function arrive(part, f, from, to, away) {
  const home = (part.userData.home ??= part.position.clone())
  const u = Math.min(Math.max((f - from) / (to - from), 0), 1)
  const left = (1 - u) ** 2
  part.visible = f >= from
  part.position.set(home.x + away[0] * left, home.y + away[1] * left, home.z + away[2] * left)
}

/** Light of an overcast day with one soft sun, and shadows around `focus`. */
export function light(scene, { sky = '#a2a3a7', haze = [40, 420], sun = [-0.32, 1, 0.3] } = {}) {
  scene.background = new THREE.Color(sky)
  scene.fog = new THREE.Fog(sky, ...haze)
  const day = new THREE.HemisphereLight('#f4f5f7', '#b9b9bb', Math.PI * 0.58)
  const s = new THREE.DirectionalLight('#fffaf4', Math.PI * 0.39)
  s.castShadow = true
  s.shadow.mapSize.set(2048, 2048)
  s.shadow.bias = -0.0006
  Object.assign(s.shadow.camera, { left: -9, right: 9, top: 9, bottom: -9, near: 1, far: 60 })
  scene.add(day, s, s.target)
  return (focus) => {
    s.target.position.set(focus.x, 0, focus.z)
    s.position.set(focus.x + sun[0] * 30, sun[1] * 30, focus.z + sun[2] * 30)
  }
}

// ---------- People and things ----------

/** 1.8 m tall. `sit` from 0 to 1 lowers the person into a seat. Looks to -Z. */
export function person({ coat = '#a8a8ab', cap, glasses = true, print } = {}) {
  const body = group(pole(0.2, 0.175, 1.485, coat, [0, 0, 0], 20), pole(0.185, 0.2, 0.015, coat, [0, 1.485, 0], 20))
  body.scale.z = 0.9
  const head = group(ball(0.108, '#c4c8cc', [0, 0.085, 0], [1, 1.05, 1]))
  if (cap) {
    head.add(put(new THREE.SphereGeometry(0.116, 12, 6, 0, Math.PI * 2, 0, Math.PI * 0.52), cap, [0, 0.1, 0]))
    head.add(box([0.15, 0.014, 0.12], cap, [0, 0.11, 0.155], [0.12, 0, 0]))
  }
  if (glasses) head.add(box([0.17, 0.055, 0.045], '#232427', [0, 0.112, -0.104]))
  const back = print ? put(new THREE.CylinderGeometry(0.216, 0.21, 0.36, 10, 1, true, -0.72, 1.44), print, [0, 1.2, 0]) : null
  if (back) body.add(back)
  const g = group(body, head)
  g.userData.sit = (u) => {
    body.scale.y = 1 - 0.47 * u
    body.position.y = 0.3 * u
    head.position.y = body.position.y + 1.5 * body.scale.y
  }
  g.userData.sit(0)
  return g
}

/** Somebody in the distance. */
export const walker = (at) => group(pole(0.17, 0.2, 1.5, '#ccd4dd', at, 12), ball(0.13, '#ccd4dd', [at[0], at[1] + 1.63, at[2]]))
export const tree = (at, h = 5.2, r = 1.15) => group(pole(0.13, 0.19, h, '#8c857d', at, 8), ball(r, '#8b8f80', [at[0], h + r * 0.6, at[2]]))
export const lamp = (at, to = -1) => group(pole(0.05, 0.08, 8, '#a5a7aa', at, 8), box([1.7, 0.07, 0.12], '#a5a7aa', [at[0] + to * 0.8, 8, at[2]]))
/** Wheel of a car, axle along X. */
export const tyre = (r, w, at) => group(pole(r, r, w, '#212326', [at[0] + w / 2, at[1], at[2]], 22, [0, 0, Math.PI / 2]), pole(r * 0.62, r * 0.62, w + 0.02, '#cfd1d6', [at[0] + w / 2 + 0.01, at[1], at[2]], 10, [0, 0, Math.PI / 2]))

export function steeringWheel(r = 0.132) {
  const c = '#d2cec2'
  const g = group(ring(r, 0.012, c), pole(0.036, 0.036, 0.05, c, [0, 0, 0.03], 14, [-Math.PI / 2, 0, 0]), pole(0.03, 0.03, 0.11, '#39363a', [0, 0, -0.01], 10, [-Math.PI / 2, 0, 0]))
  for (const a of [0, 1.6, -1.6]) g.add(put(new THREE.BoxGeometry(0.026, r * 0.8, 0.014).translate(0, -r * 0.55, 0), c, [0, 0, 0.005], [0, 0, a]))
  return g
}

/** Plain saloon, 4.6 m long, for traffic. */
export function saloon(color = '#b9babd', lit = false) {
  const g = group(soft([1.8, 0.62, 4.6], 0.12, color, [0, 0.62, 0]))
  for (const x of [-0.72, 0.72]) {
    g.add(soft([0.07, 0.07, 1.75], 0.03, color, [x * 0.93, 1.42, 0.25]))
    for (const [z, z2, k] of [[-0.6, -1.25, 1], [0.25, 0.25, 0.7], [1.1, 1.75, 1]]) {
      const a = new THREE.Vector3(x * 0.93, 1.42, z), b = new THREE.Vector3(x * 1.1, 0.92, z2), d = b.clone().sub(a)
      const p = box([0.07 * k, d.length(), 0.08], color, a.clone().add(b).multiplyScalar(0.5).toArray())
      p.quaternion.setFromUnitVectors(new THREE.Vector3(0, -1, 0), d.normalize())
      g.add(p)
    }
    for (const z of [-1.4, 1.4]) g.add(tyre(0.31, 0.2, [x * 1.12, 0.31, z]))
    g.add(box([0.42, 0.13, 0.05], lit ? '#ffb1a8' : '#c98f8c', [x * 0.85, 0.74, 2.3], undefined, { glow: lit }), box([0.36, 0.12, 0.05], '#eef0ee', [x * 0.85, 0.7, -2.3], undefined, { glow: true }))
    g.add(soft([0.2, 0.13, 0.1], 0.03, color, [x * 1.38, 0.98, -0.85]), box([0.02, 0.5, 0.012], '#5c5d60', [x * 1.255, 0.62, 0.3]))
    for (const z of [-0.35, 0.75]) g.add(soft([0.5, 0.55, 0.14], 0.05, '#77787c', [x * 0.5, 1.05, z]))
  }
  g.add(soft([1.4, 0.05, 1.5], 0.02, color, [0, 1.46, 0.25]))
  return g
}
