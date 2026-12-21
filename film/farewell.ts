import * as T from 'three'
import { add, box, tube } from './models.ts'
import { ease } from './motion.ts'

export function sailorPose(side: number, t: number) {
  const phase = ease((t - (side > 0 ? 0 : 0.18)) / 2.65)
  const turn = ease((phase - 0.73) / 0.27)
  const z = (side === 1 ? -9.83 : -9.27) * (1 - phase) - 13.11 * phase
  const x = side * (1.32 - 0.65 * turn)
  const moving = Math.sin(phase * Math.PI)
  const stride = Math.sin(phase * Math.PI * 10) * Math.min(1, moving * 3)
  const y = 1.075 - (side === 1 ? 0.01 : 0.19) * (1 - phase) + Math.abs(stride) * 0.028
  const speaking = side === 1 ? t > 3 && t < 5.13 : t > 5.83 && t < 7.46
  return { x, y, z, turn, stride, speaking }
}

const ink = 0x14213c,
  white = 0xfff4dd
function ball(g: T.Object3D, c: number, x: number, y: number, z: number, w: number, h: number, d: number) {
  const part = add(g, new T.SphereGeometry(1, 24, 16), c, x, y, z)
  part.scale.set(w, h, d)
  return part
}

export function sailor(side: number) {
  const root = new T.Group(),
    body = new T.Group(),
    head = new T.Group()
  const red = side === 1
  const jacket = red ? 0xe82f12 : 0x074bff
  const skin = red ? 0xd68351 : 0xffb276
  const hair = red ? 0x512916 : 0x462116
  root.add(body)
  body.add(head)
  head.position.y = 1.01
  box(body, jacket, 0, 0.67, 0, 0.45, 0.55, 0.32, 0.12)
  box(body, ink, 0, 0.45, 0, 0.43, 0.09, 0.31)
  box(body, white, 0, 0.69, -0.16, 0.022, 0.43, 0.017)
  tube(body, 0xffac20, 0, 0.93, 0, 0.221, 0.096)
  ball(head, skin, 0, 0.205, 0, 0.293, 0.311, 0.276)
  ball(head, hair, 0, 0.31, 0.048, 0.306, 0.266, 0.263)
  if (red) {
    ball(head, hair, 0, 0.07, 0.001, 0.26, 0.179, 0.227)
    ball(head, skin, 0, 0.119, -0.19, 0.176, 0.119, 0.085)
  } else {
    ball(head, hair, 0, 0.22, 0.31, 0.157, 0.177, 0.164)
  }
  ball(head, skin, 0, 0.165, -0.273, 0.056, 0.046, 0.053)
  const mouth = ball(head, 0x461e17, 0, 0.085, -0.269, 0.062, 0.012, 0.014)
  ball(head, jacket, 0, 0.445, 0, 0.309, 0.173, 0.308)
  tube(head, red ? white : jacket, 0, 0.406, 0, 0.313, 0.093)
  if (red) box(head, ink, 0, 0.36, -0.222, 0.452, 0.04, 0.33, 0.02)
  else ball(head, white, 0, 0.626, 0, 0.072, 0.07, 0.072)
  ball(head, 0xffb427, 0, 0.433, -0.308, 0.046, 0.047, 0.014)
  const limbs = [-1, 1].map((sign) => {
    const leg = new T.Group(),
      arm = new T.Group()
    body.add(leg, arm)
    leg.position.set(sign * 0.116, 0.44, 0)
    arm.position.set(sign * 0.23, 0.838, 0)
    box(leg, ink, 0, -0.18, 0, 0.174, 0.375, 0.187, 0.058)
    box(leg, 0x201b23, 0, -0.379, -0.031, 0.185, 0.122, 0.283, 0.04)
    box(arm, jacket, 0, -0.134, 0, 0.158, 0.373, 0.172, 0.07)
    tube(arm, white, 0, -0.263, 0, 0.088, 0.05)
    ball(arm, skin, 0, -0.37, 0, 0.084, 0.105, 0.092)
    ball(head, skin, sign * 0.278, 0.176, 0, 0.058, 0.073, 0.05)
    const eye = ball(head, ink, sign * 0.109, 0.216, -0.255, 0.029, 0.046, 0.019)
    ball(head, white, sign * 0.11, 0.235, -0.273, 0.009, 0.009, 0.006)
    box(head, hair, sign * 0.113, 0.298, -0.239, 0.086, 0.023, 0.02).rotation.z = sign * 0.1
    return { leg, arm, eye, sign }
  })
  const shadow = ball(root, ink, 0, 0.008, 0, 0.305, 0.012, 0.19)
  shadow.material.transparent = true
  shadow.material.opacity = 0.28
  function move(t: number) {
    const { x, y, z, stride, turn, speaking } = sailorPose(side, t)
    root.position.set(x, y, z)
    body.rotation.y = side * turn * 1.03
    head.rotation.y = side * turn * 0.25
    head.rotation.x = (speaking ? 0.061 : 0.023) * Math.sin(t * 7 + side)
    mouth.scale.y = speaking ? 0.014 + 0.035 * Math.abs(Math.sin(t * 16) * Math.cos(t * 7)) : 0.009
    shadow.visible = turn > 0.3
    for (const { leg, arm, eye, sign } of limbs) {
      eye.scale.y = (t + side * 0.62) % 2.59 < 0.09 ? 0.005 : 0.046
      leg.rotation.x = sign * stride * 0.57
      arm.rotation.x = -sign * stride * 0.5
      const wave = ease((t - (red ? 6.7 : 5.5)) / 0.55)
      arm.rotation.z = sign * (0.17 + (sign === -side ? wave * (2.12 + 0.29 * Math.sin(t * 13)) : 0))
    }
  }
  return { root, move }
}

export function gangways() {
  const g = new T.Group()
  for (const side of [-1, 1]) {
    const end = side === 1 ? -9.81 : -9.24
    for (let i = 0; i < 16; i++) {
      const u = i / 16
      box(
        g,
        i % 2 ? 0xd99558 : 0xb46a35,
        side * 1.32,
        1.03 - (side === 1 ? 0.01 : 0.19) * (1 - u),
        end + (-12.15 - end) * u,
        0.7,
        0.085,
        (-end - 6.8) / 16,
        0.012
      )
    }
  }
  return g
}
