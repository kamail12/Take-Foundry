// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// A wall of screens that play films of the project. The camera flies past and ends in one of them,
// exactly where the next shot on the timeline goes on.
import * as THREE from 'three'

const COLUMNS = 5, ROWS = 3, WIDE = 1.6, TALL = 0.9, GAP = 0.09
const ease = (x) => x < 0.5 ? 4 * x ** 3 : 1 - (2 - 2 * x) ** 3 / 2

export default async ({ canvas, width, height, seconds, params, footage }) => {
  const films = await Promise.all(params.films.map(footage))
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true })
  renderer.setSize(width, height, false)
  const scene = new THREE.Scene()
  scene.background = new THREE.Color('#090707')
  const camera = new THREE.PerspectiveCamera(30, width / height, 0.05, 60)
  const last = films.length - 1
  const spots = []
  for (let r = 0; r < ROWS; r++) for (let c = 0; c < COLUMNS; c++) {
    const middle = r === 1 && c === 2
    const film = middle ? last : (c + r * 2) % last
    const place = new THREE.Vector3((c - 2) * (WIDE + GAP), (1 - r) * (TALL + GAP), 0)
    const screen = new THREE.Mesh(new THREE.PlaneGeometry(WIDE, TALL), new THREE.MeshBasicMaterial({ map: films[film].texture(THREE), toneMapped: false }))
    screen.position.copy(place)
    // A thin red frame lights up around the screens one after the other.
    const frame = new THREE.Mesh(new THREE.PlaneGeometry(WIDE + 0.03, TALL + 0.03), new THREE.MeshBasicMaterial({ color: '#f8201f', transparent: true, toneMapped: false }))
    frame.position.copy(place).setZ(-0.004)
    scene.add(screen, frame)
    spots.push({ screen, frame, middle, turn: c * 0.13 + r * 0.21 })
  }
  const fills = TALL / 2 / Math.tan(THREE.MathUtils.degToRad(camera.fov / 2))
  const start = new THREE.Vector3(-3.3, 1.35, 3.1), look = new THREE.Vector3(-1.2, 0.5, 0)
  const stay = params.stay ?? 1.6
  return async (t) => {
    await Promise.all(films.map((f, i) => f.seek(i === last ? Math.max(0, t - (seconds - stay)) : (t + i * 0.7) % f.seconds)))
    const dive = ease(Math.min(1, Math.max(0, (t - 1) / (seconds - 1.15))))
    camera.position.lerpVectors(start, new THREE.Vector3(0, 0, fills), dive)
    camera.position.x += Math.min(t, 1) * 0.35 * (1 - dive)
    camera.lookAt(look.clone().multiplyScalar(1 - dive))
    for (const s of spots) {
      s.frame.material.opacity = 0.9 * Math.exp(-(((t - 0.35 - s.turn) / 0.5) ** 2)) + (s.middle ? 0 : 0.12)
      s.screen.material.color.setScalar(s.middle ? 1 : 1 - 0.65 * dive)
    }
    renderer.render(scene, camera)
    return camera
  }
}
