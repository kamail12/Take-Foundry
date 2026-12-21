import * as T from 'three'
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js'

const ivory = 0xffeed1,
  ink = 0x152338,
  red = 0xf04317,
  gold = 0xffa41b
export function add(
  parent: T.Object3D,
  geometry: T.BufferGeometry,
  color: number,
  x: number,
  y: number,
  z: number
) {
  const mesh = new T.Mesh(geometry, new T.MeshStandardMaterial({ color, roughness: 0.65 }))
  mesh.position.set(x, y, z)
  parent.add(mesh)
  return mesh
}
export function box(
  g: T.Object3D,
  c: number,
  x: number,
  y: number,
  z: number,
  w: number,
  h: number,
  d: number,
  r = 0.045
) {
  return add(g, new RoundedBoxGeometry(w, h, d, 2, r), c, x, y, z)
}
export function tube(g: T.Object3D, c: number, x: number, y: number, z: number, r: number, h: number, b = r) {
  return add(g, new T.CylinderGeometry(r, b, h, 24), c, x, y, z)
}
function ring(g: T.Object3D, c: number, x: number, y: number, z: number, r: number, w: number) {
  return add(g, new T.TorusGeometry(r, w, 10, 40), c, x, y, z)
}
export function tug(paint = red, openBow = false) {
  const g = new T.Group()
  // Elliptical hull, raised bow and rubber rubbing strake.
  for (const [color, y, h, r, b] of [
    [ink, -0.08, 1.05, 1, 0.74],
    [paint, 0.59, 0.37, 1.04, 1],
    [ivory, 0.79, 0.07, 1.04, 1.04],
    [ink, 0.89, 0.16, 1.08, 1.08],
    [0xc2763f, 0.98, 0.06, 1.02, 1.02],
  ]) {
    const part = tube(g, color, 0, y, 0, r, h, b)
    part.scale.z = 2.04
    part.rotation.x = 0.066
  }
  box(g, ivory, 0, 1.32, -0.13, 1.42, 0.84, 2.1, 0.14)
  box(g, paint, 0, 1.77, -0.32, 1.68, 0.14, 1.98)
  box(g, ivory, 0, 2.12, -0.32, 1.5, 0.71, 1.76, 0.12)
  box(g, ink, 0, 2.51, -0.32, 1.8, 0.12, 2.05)
  box(g, paint, 0, 2.59, -0.32, 1.83, 0.11, 2.08)
  for (const side of [-1, 1]) {
    for (let i = -1; i <= 1; i++) {
      box(g, 0x123450, i * 0.43, 2.14, -0.32 + side * 0.88, 0.36, 0.48, 0.045)
      box(g, 0x16415b, side * 0.75, 2.14, -0.32 + i * 0.51, 0.045, 0.48, 0.43)
      const tire = ring(g, ink, side * (1.06 - 0.145 * Math.abs(i)), 0.65, i * 1.03, 0.235, 0.085)
      tire.rotation.y = Math.PI / 2 + side * i * -0.27
      tube(g, 0xe7be85, tire.position.x, 0.94, i * 1.03, 0.025, 0.32)
    }
    for (const z of [-0.84, -0.35, 0.14]) {
      const port = tube(g, ink, 0.716 * side, 1.39, z, 0.14, 0.05)
      port.rotation.z = Math.PI / 2
      ring(g, gold, 0.75 * side, 1.39, z, 0.14, 0.025).rotation.y = Math.PI / 2
    }
    tube(g, ink, side * 0.61, 2.72, -0.34, 0.09, 0.16)
    tube(g, side === 1 ? 0x00c88d : red, side * 0.61, 2.83, -0.34, 0.08, 0.08)
    for (const z of [-1.52, -1.85, 1.48])
      tube(g, ivory, side * (Math.abs(z) > 1.7 ? 0.35 : 0.65), 1.2, z, 0.023, 0.47)
  }
  const rail = ring(g, ivory, 0, 1.39, 0, 0.94, 0.023)
  rail.visible = !openBow
  rail.scale.y = 2.05
  rail.rotation.x = Math.PI / 2 + 0.065
  tube(g, ink, 0, 1.95, 1, 0.28, 1.9, 0.35)
  tube(g, paint, 0, 2.56, 1, 0.3, 0.35)
  tube(g, ivory, 0, 2.76, 1, 0.3, 0.09)
  tube(g, ink, 0, 2.92, 1, 0.34, 0.22)
  tube(g, ink, 0, 3.2, -0.38, 0.038, 1.2)
  tube(g, gold, 0, 3.81, -0.38, 0.077, 0.15)
  box(g, ink, 0, 3.2, -0.38, 0.88, 0.045, 0.045)
  box(g, paint, 0, 3.59, -0.04, 0.04, 0.3, 0.64).rotation.x = 0.12
  for (const z of [-1.99, 1.99]) {
    if (openBow && z < 0) continue
    ring(g, red, 0, 1.26, z, 0.24, 0.065)
    for (const a of [0, Math.PI / 2, Math.PI, Math.PI * 1.5]) {
      box(g, ivory, 0.24 * Math.sin(a), 1.26 + 0.24 * Math.cos(a), z, 0.09, 0.14, 0.14).rotation.z = -a
    }
  }
  return g
}
export function buoy(color: number) {
  const g = new T.Group()
  tube(g, ink, 0, 0.02, 0, 0.71, 0.47, 0.54)
  tube(g, color, 0, 0.4, 0, 0.48, 0.45, 0.72)
  tube(g, color, 0, 0.94, 0, 0.23, 0.68, 0.44)
  tube(g, ivory, 0, 0.95, 0, 0.318, 0.2, 0.39)
  tube(g, ink, 0, 1.32, 0, 0.32, 0.11)
  tube(g, 0xffdb81, 0, 1.53, 0, 0.14, 0.36)
  tube(g, color, 0, 1.76, 0, 0.04, 0.14, 0.24)
  return g
}

export function pier(openLanding = false) {
  const g = new T.Group()
  const timber = 0x763e27
  const boards = [0xbe7547, 0xd69055, 0xc48152, 0xb96b3d]
  // L-shaped deck. Rubber fenders hang just outside the supporting piles.
  for (let i = 0; i < 32; i++) {
    box(g, boards[i % 4], 4, 1, -4.8 - i * 0.3, 2.5, 0.15, 0.285, 0.02)
    box(g, boards[(i + 1) % 4], 2.6 - i * 0.3, 1, -13.2, 0.285, 0.15, 2.4, 0.02)
  }
  for (const x of [2.95, 5]) {
    box(g, timber, x, 0.78, -9.45, 0.26, 0.33, 9.6)
    for (let i = 0; i <= 5; i++) {
      const z = -5 - 1.8 * i
      tube(g, timber, x, 0.55, z, 0.16, 1.95)
      tube(g, ivory, x, 1.49, z, 0.18, 0.13)
      if (x < 4) {
        ring(g, ink, 2.71, 0.64, z, 0.31, 0.1).rotation.y = Math.PI / 2
        tube(g, gold, 2.76, 1.01, z, 0.03, 0.33)
      }
    }
  }
  box(g, timber, -2, 0.8, -12.2, 9.6, 0.31, 0.26)
  for (let i = 0; i <= 5; i++) {
    const x = openLanding && i === 2 ? -0.55 : 2.5 - i * 1.8
    for (const z of [-12.2, -14]) {
      tube(g, timber, x, 0.46, z, 0.16, 1.9)
      tube(g, ivory, x, 1.4, z, 0.17, 0.13)
    }
    ring(g, ink, x, 0.64, -11.94, 0.31, 0.1)
  }
  for (const [x, z] of [
    [5, -5],
    [5, -10.4],
    [2.5, -14],
    [-2.9, -14],
  ]) {
    tube(g, ink, x, 2.26, z, 0.055, 2.15)
    tube(g, ink, x, 3.28, z, 0.2, 0.12)
    tube(g, gold, x, 3.55, z, 0.17, 0.45).material.emissive.setHex(0xffbb52)
    tube(g, ink, x, 3.85, z, 0.04, 0.19, 0.3)
  }
  // Small striped harbor beacon.
  const x = -5.2,
    z = -13.15
  for (let i = 0; i < 4; i++)
    tube(g, i % 2 ? ivory : red, x, 1.51 + i * 0.88, z, 0.87 - 0.09 * i, 0.88, 0.96 - 0.09 * i)
  tube(g, ink, x, 4.65, z, 0.92, 0.2)
  tube(g, gold, x, 5.12, z, 0.48, 0.8).material.emissive.setHex(0xffd171)
  for (let i = 0; i < 8; i++) {
    const a = (i * Math.PI) / 4
    tube(g, ink, x + Math.sin(a) * 0.5, 5.1, z + Math.cos(a) * 0.5, 0.04, 0.8)
  }
  tube(g, red, x, 5.73, z, 0.06, 0.52, 0.8)
  tube(g, ink, x, 6.1, z, 0.045, 0.35)
  return g
}
