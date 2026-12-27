// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// The mark of Take Foundry as a solid: two pieces that meet at the splice.
import * as THREE from 'three'
import { SVGLoader } from 'three/addons/loaders/SVGLoader.js'
import { RoomEnvironment } from 'three/addons/environments/RoomEnvironment.js'

const PIECES = ['M152 181H857L730 380H670V526H1057L942 706H670V1021L583 1143H451V380H30Z', 'M884 181H1227L1103 380H758Z']
const smooth = (t, from, to) => { const x = Math.min(1, Math.max(0, (t - from) / (to - from))); return 1 - (1 - x) ** 4 }

export default async ({ canvas, width, height, params, random }) => {
  const font = new FontFace('Barlow Condensed', 'url(barlow-condensed-700.woff2)', { weight: '700' })
  document.fonts.add(await font.load())
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true })
  renderer.setSize(width, height, false)
  renderer.shadowMap.enabled = true
  renderer.toneMapping = THREE.ACESFilmicToneMapping
  const scene = new THREE.Scene()
  scene.background = new THREE.Color('#080606')
  scene.environment = new THREE.PMREMGenerator(renderer).fromScene(new RoomEnvironment(), 0.04).texture
  scene.environmentIntensity = 0.25
  const camera = new THREE.PerspectiveCamera(32, width / height, 0.1, 60)

  const red = new THREE.MeshPhysicalMaterial({ color: '#f8201f', roughness: 0.32, metalness: 0.1, clearcoat: 0.8, clearcoatRoughness: 0.25 })
  const mark = new THREE.Group()
  const pieces = PIECES.map((d) => {
    const { paths } = new SVGLoader().parse(`<svg xmlns="http://www.w3.org/2000/svg"><path d="${d}"/></svg>`)
    const solid = new THREE.ExtrudeGeometry(paths[0].toShapes(), { depth: 210, bevelEnabled: true, bevelSize: 7, bevelThickness: 7, bevelSegments: 4 })
    solid.translate(-628, -662, -105)
    const mesh = new THREE.Mesh(solid, red)
    mesh.scale.set(1 / 420, -1 / 420, 1 / 420)
    // The drawing counts downwards. Turned over, its faces look inwards, so both sides are drawn.
    mesh.castShadow = mesh.receiveShadow = true
    const holder = new THREE.Group()
    holder.add(mesh)
    mark.add(holder)
    return holder
  })
  red.side = THREE.DoubleSide
  mark.position.y = 1.02
  mark.scale.setScalar(0.86)
  scene.add(mark)

  const floor = new THREE.Mesh(new THREE.PlaneGeometry(60, 60), new THREE.MeshStandardMaterial({ color: '#150d0c', roughness: 0.62, metalness: 0.4 }))
  floor.rotation.x = -Math.PI / 2
  floor.position.y = -0.72
  floor.receiveShadow = true
  scene.add(floor)

  const key = new THREE.SpotLight('#fff1ea', 260, 0, 0.5, 0.7)
  key.position.set(4, 7, 7)
  key.castShadow = true
  key.shadow.mapSize.set(2048, 2048)
  key.shadow.bias = -0.0004
  const rim = new THREE.PointLight('#ff2a18', 60)
  const spark = new THREE.PointLight('#ffd9c8', 0, 6)
  spark.position.set(0.47, 1.9, 0.7)
  scene.add(key, key.target, rim, spark)

  // The word stands on the floor behind the mark's foot and is lit like everything else.
  const paper = document.createElement('canvas')
  paper.width = 2048
  paper.height = 320
  const pen = paper.getContext('2d')
  pen.font = '700 300px "Barlow Condensed"'
  pen.letterSpacing = '6px'
  pen.textAlign = 'center'
  pen.fillStyle = '#fff'
  pen.fillText('TAKE FOUNDRY', 1024, 268)
  const ink = new THREE.CanvasTexture(paper)
  ink.colorSpace = THREE.SRGBColorSpace
  ink.anisotropy = 8
  const word = new THREE.Mesh(new THREE.PlaneGeometry(4.6, 4.6 * 320 / 2048), new THREE.MeshBasicMaterial({ map: ink, transparent: true, toneMapped: false }))
  scene.add(word)

  const dust = new Float32Array(700 * 3).map((_, i) => (random() - 0.5) * [14, 7, 10][i % 3] + [0, 2, 0][i % 3])
  const grains = new THREE.BufferGeometry().setAttribute('position', new THREE.BufferAttribute(dust, 3))
  const motes = new THREE.Points(grains, new THREE.PointsMaterial({ color: '#ff6a50', size: 0.018, transparent: true, opacity: 0.55 }))
  scene.add(motes)

  const met = params.met ?? 1.1
  // An upright frame is narrow, so the camera steps back until the word fits.
  const far = Math.max(1, 1.12 / camera.aspect)
  scene.fog = new THREE.Fog('#080606', 9 * far, 22 * far)
  return (t) => {
    const come = smooth(t, 0.1, met)
    pieces[0].position.set(-3.4 * (1 - come), -0.5 * (1 - come), 0)
    pieces[0].rotation.y = -1.1 * (1 - come)
    pieces[1].position.set(4.2 * (1 - come), 1.6 * (1 - come), 1.5 * (1 - come))
    pieces[1].rotation.set(0.8 * (1 - come), 1.6 * (1 - come), 0)
    spark.intensity = t < met - 0.25 ? 0 : 55 * Math.exp(-Math.max(0, t - met + 0.25) * 5)
    mark.rotation.y = -0.34 + t * 0.09
    rim.position.set(-4 + t * 1.4, 1.6, -2.4)
    word.material.opacity = smooth(t, met + 0.15, met + 0.9)
    word.position.set(0, -0.34 - 0.25 * (1 - smooth(t, met + 0.15, met + 1)), 1.1)
    motes.rotation.y = t * 0.03
    motes.position.y = t * 0.06
    camera.position.set(0.7 - t * 0.12, 1.1, (8.6 - smooth(t, 0, 4.5) * 1.3) * far)
    camera.lookAt(0, 0.7, 0)
    renderer.render(scene, camera)
    return camera
  }
}
