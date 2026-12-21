import * as T from 'three'
import { tug, buoy, add, pier } from './models.ts'
import { sailor, gangways } from './farewell.ts'
import { voyageCamera } from './camera.ts'
import { pose, ease, escortPose } from './motion.ts'
import { sea, sky, uniforms } from './sea.ts'
import type { Settings } from '../server/project.ts'

const renderer = new T.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true })
renderer.setSize(960, 540)
const world = new T.Scene(),
  camera = new T.PerspectiveCamera(36, 16 / 9, 0.08, 220)
const dock = pier(),
  ship = tug(),
  escort = tug(0x0960ff),
  marks = [buoy(0xff3411), buoy(0x00c38a)]
const key = new T.DirectionalLight(0xffddaa, 3.2)
const rim = new T.DirectionalLight(0xffae55, 2.1)
world.add(dock, ship, escort, ...marks, sky, sea, key, rim, new T.HemisphereLight(0xffefee, 0x679adb, 1.85))
const arrival = new T.Group()
const crew = [sailor(1), sailor(-1)]
const moored = [tug(undefined, true), tug(0x0960ff, true)]
moored[1].scale.setScalar(0.81)
const ramps = gangways()
arrival.add(pier(true), ...crew.map((s) => s.root), ramps, ...moored)
world.add(arrival)
const puffs = Array.from({ length: 8 }, () => {
  const m = add(world, new T.IcosahedronGeometry(1, 1), 0xffe6c6, 0, 0, 0)
  m.material.transparent = true
  m.material.depthWrite = false
  return m
})
const drops = Array.from({ length: 110 }, () => add(world, new T.SphereGeometry(1, 6, 5), 0xd9fbff, 0, 0, 0))
type Frame = { shotId: string; frame: number; fps: number; settings: Settings }
declare global {
  interface Window {
    drawFrame: (options: Frame) => string
  }
}
window.drawFrame = ({ shotId, frame, fps, settings }) => {
  const continuous = settings.camera === 'continuous'
  const finale = shotId === 'farewell'
  const seconds = frame / fps
  const lead =
    finale && !continuous ? pose('pier', frame + 5 * fps, fps, settings) : pose(shotId, frame, fps, settings)
  arrival.visible = continuous || finale
  ship.visible = !arrival.visible
  const { t, z, crest, height, roll, progress } = lead
  const { x, formation, docking } = lead
  dock.visible = !continuous && (shotId === 'pier' || (shotId === 'exit' && !!settings.convoy))
  escort.visible = continuous || !!settings.convoy || (shotId === 'wave' && !!settings.escort)
  if (escort.visible) {
    const other = escortPose(lead, settings)
    escort.position.set(other.x, other.height - 0.08, other.z)
    escort.rotation.set(0.035 * Math.sin(t * 2.7), other.yaw, other.roll)
    escort.scale.setScalar(0.81)
    uniforms.escort.value.set(other.x, other.z, other.yaw)
  } else uniforms.escort.value.set(200, 200, 0)
  ship.position.set(x, height - 0.1, z)
  ship.rotation.set(
    0.039 * Math.sin(2.4 * t),
    0.04 * Math.sin(t * 1.2) - 0.11 * Math.sin(formation * Math.PI),
    roll
  )
  if (continuous) {
    escort.visible = false
    const settled = ease((t - 16) / 5)
    for (const [i, source] of [ship, escort].entries()) {
      const vessel = moored[i]
      vessel.position.copy(source.position)
      vessel.position.y *= 1 - 0.8 * settled
      vessel.rotation.copy(source.rotation)
      vessel.rotation.x *= 1 - settled
      vessel.rotation.y *= 1 - settled
      vessel.rotation.z *= 1 - settled
      const sailor = crew[i]
      sailor.move(Math.max(0, t - 21))
      // Emerge on deck while the camera is still behind the cabin.
      const emerge = ease((t - 15.35 - i * 0.25) / 1.8)
      sailor.root.visible = emerge > 0
      if (t < 21) {
        sailor.root.position.z += z + 8.125
        sailor.root.position.y -= 1.77 * (1 - emerge)
      }
    }
    const deploy = ease((t - 19.35) / 1.65)
    ramps.visible = deploy > 0
    ramps.scale.z = deploy
    ramps.position.z = -12.15 * (1 - deploy)
  } else if (finale) {
    ramps.scale.z = 1
    ramps.position.z = 0
    ramps.visible = true
    for (const vessel of moored) vessel.rotation.set(0, 0, 0)
    for (const sailor of crew) sailor.root.visible = true
    escort.visible = false
    moored[0].position.set(x, -0.085 + height * 0.2, z)
    moored[1].position.set(-x, -0.08 + escort.position.y * 0.2, escort.position.z)
    crew.forEach((s) => s.move(seconds))
  }
  marks.forEach((m, i) => {
    const x = i ? 3.4 : -3.4
    m.position.set(
      x,
      0.12 * Math.sin(t * 3 + x) + 0.86 * settings.wave * Math.exp(-((x - crest) ** 2) * 0.27),
      1.6
    )
    m.rotation.z = 0.084 * Math.sin(t * 2 + x)
  })
  puffs.forEach((m, i) => {
    const u = (t * 0.57 + i / 8) % 1
    m.position.set(x - roll * 2.7 + u * 0.48, height + 3.1 + u * 1.48, z + 1 + u * 3.1)
    m.scale.setScalar(0.14 + u * 0.47)
    m.material.opacity = 0.52 * (1 - u) ** 1.4
  })
  drops.forEach((m, i) => {
    const u = (t * 1.65 + i * 0.618) % 1,
      side = i % 2 ? 1 : -1
    const force = Math.exp(-((t - 4.95) ** 2) * 4)
    m.position.set(
      x + side * (0.65 + u * (0.65 + force) + 0.3 * Math.sin(i)),
      height + 0.06 + 4 * u * (1 - u) * (0.26 + force * 0.95) * (0.8 + 0.42 * Math.cos(i)),
      z - 1.45 + u * 2.8 + Math.sin(i * 12) * 0.54
    )
    m.scale.setScalar((0.017 + 0.014 * Math.cos(i * 17)) * (1 + force) * (1 - docking))
  })
  uniforms.time.value = t
  uniforms.crest.value = crest
  uniforms.amp.value = settings.wave
  uniforms.boat.value.set(x, z, 1 - docking)
  if (continuous) {
    const rig = voyageCamera(lead)
    camera.position.set(rig.x, rig.y, rig.z)
    camera.lookAt(rig.tx, rig.ty, rig.tz)
  } else if (finale) {
    const close = ease((seconds - 0.9) / 2.5)
    camera.position.set(0.3 - (0.5 * seconds) / 8, 4.85 - 2.58 * close, -18.4 + 2.15 * close)
    camera.lookAt(0, 1.66 + 0.28 * close, -10.18 - 2.88 * ease(seconds / 2.85))
  } else if (shotId === 'approach') {
    camera.position.set(-7 + t * 0.85, 3.65 - t * 0.31, z + 9.4)
    camera.lookAt(1, 1, z - 3)
  } else if (shotId === 'wave') {
    const pan = ease(progress / 0.83)
    const wide = escort.visible ? ease(progress / 0.62) : 0
    const follow = escort.visible && !settings.convoy ? ease((progress - 0.77) / 0.23) : 0
    const x = escort.visible ? -5.25 + 3.8 * pan - 2.8 * follow + 1.45 * formation : -7.6 + progress * 3.36
    camera.position.set(x, 2.65 + 0.24 * Math.cos(t * 1.4) + wide * 1.2, z - 7.5 - 1.6 * wide)
    camera.lookAt(
      escort.visible ? (-0.7 - 0.8 * pan) * (1 - follow) * (1 - formation) : 0,
      1.67 + height * 0.48,
      z
    )
  } else if (shotId === 'pier') {
    camera.position.set(-6.5 + 6 * ease(docking), 5.3 - 1.55 * docking, z + 11.6 + docking)
    camera.lookAt(0, 1.9, z - 1.8)
  } else if (settings.convoy) {
    const u = frame / fps / 3
    camera.position.set(2.2 - 2.2 * u, 3.9 + 1.6 * u, 15.2 - 4.5 * u)
    camera.lookAt(0, 1.55 + 0.3 * u, z - 1)
  } else {
    camera.position.set(3.1 - (t - 7) * 0.95, 2.95 + (t - 7) * 0.53, 15.2 - (t - 7) * 0.84)
    camera.lookAt(0, 1.48, z - 1)
  }
  camera.zoom = continuous ? 1 : settings.zoom
  camera.updateProjectionMatrix()
  sky.position.copy(camera.position)
  const dir = camera.getWorldDirection(new T.Vector3())
  dir.y = 0
  dir.applyAxisAngle(new T.Vector3(0, 1, 0), -0.303).normalize()
  dir.y = shotId === 'wave' ? 0.118 : 0.094
  if (continuous) dir.set(-0.31, 0.102, 0.95)
  uniforms.sun.value.copy(dir.normalize())
  key.position.set(-5, 8, continuous || shotId === 'wave' || finale ? -3 : 3)
  rim.position.copy(dir).multiplyScalar(5)
  renderer.render(world, camera)
  return renderer.domElement.toDataURL('image/jpeg', 0.965)
}
