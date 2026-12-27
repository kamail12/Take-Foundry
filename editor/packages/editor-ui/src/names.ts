// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import type { Blend, Curve, Direction, Preset, Property, TransitionKind } from '@takefoundry/editor-client'
import { l } from './language.ts'

type Names<K extends string> = Record<K, [string, string]>

const PROPERTIES: Names<Property> = {
  x: ['Left and right', 'W poziomie'],
  y: ['Up and down', 'W pionie'],
  scale: ['Scale', 'Skala'],
  rotation: ['Rotation', 'Obrót'],
  tiltX: ['Tilt back', 'Pochylenie w tył'],
  tiltY: ['Turn aside', 'Skręt w bok'],
  opacity: ['Opacity', 'Krycie'],
  cropLeft: ['Crop left', 'Kadr z lewej'],
  cropTop: ['Crop top', 'Kadr z góry'],
  cropRight: ['Crop right', 'Kadr z prawej'],
  cropBottom: ['Crop bottom', 'Kadr z dołu'],
  maskX: ['Mask X', 'Maska X'],
  maskY: ['Mask Y', 'Maska Y'],
  maskW: ['Mask width', 'Szerokość maski'],
  maskH: ['Mask height', 'Wysokość maski'],
  exposure: ['Exposure', 'Ekspozycja'],
  contrast: ['Contrast', 'Kontrast'],
  highlights: ['Highlights', 'Światła'],
  shadows: ['Shadows', 'Cienie'],
  temperature: ['Temperature', 'Temperatura'],
  tint: ['Tint', 'Odcień'],
  saturation: ['Saturation', 'Nasycenie'],
  hue: ['Hue', 'Barwa'],
  blur: ['Blur', 'Rozmycie'],
  sharpen: ['Sharpen', 'Ostrość'],
  glow: ['Glow', 'Poświata'],
  vignette: ['Vignette', 'Winieta'],
  grain: ['Grain', 'Ziarno'],
  aberration: ['Colour fringes', 'Rozszczepienie barw'],
  pixelate: ['Pixels', 'Piksele'],
  radius: ['Round corners', 'Zaokrąglenie rogów'],
  shadow: ['Shadow', 'Cień'],
  reveal: ['Written part', 'Napisana część'],
  gainDb: ['Level', 'Głośność'],
  pan: ['Left and right', 'Lewo i prawo'],
}
const PRESETS: Names<Preset> = {
  zoomIn: ['Zoom in', 'Zbliżenie'],
  zoomOut: ['Zoom out', 'Oddalenie'],
  pan: ['Travel', 'Przejazd'],
  focus: ['Zoom to an area', 'Zbliżenie na obszar'],
  kenBurns: ['Slow drift', 'Powolny dryf'],
  orbit: ['Orbit', 'Orbita'],
  shake: ['Shake', 'Drżenie'],
  pulse: ['Pulse', 'Puls'],
  popIn: ['Pop in', 'Wyskok'],
  popOut: ['Pop out', 'Zniknięcie'],
  slideIn: ['Slide in', 'Wjazd'],
  slideOut: ['Slide out', 'Wyjazd'],
  spinIn: ['Spin in', 'Wejście z obrotem'],
  blurIn: ['From blur', 'Z rozmycia'],
  blurOut: ['Into blur', 'W rozmycie'],
  typewriter: ['Typewriter', 'Maszyna do pisania'],
}
const TRANSITIONS: Names<TransitionKind> = {
  dissolve: ['Dissolve', 'Przenikanie'],
  dip: ['Dip to colour', 'Przez kolor'],
  wipe: ['Wipe', 'Wycieranie'],
  slide: ['Slide', 'Nasunięcie'],
  push: ['Push', 'Wypchnięcie'],
  iris: ['Iris', 'Okrąg'],
  zoom: ['Zoom', 'Najazd'],
  whip: ['Whip pan', 'Szybki obrót kamery'],
  spin: ['Spin', 'Wirowanie'],
  blur: ['Blur', 'Rozmycie'],
  flash: ['Flash', 'Błysk'],
  glitch: ['Glitch', 'Zakłócenie'],
  pixelate: ['Pixels', 'Piksele'],
}
const BLENDS: Names<Blend> = {
  normal: ['Normal', 'Zwykłe'],
  multiply: ['Multiply', 'Mnożenie'],
  screen: ['Screen', 'Ekran'],
  overlay: ['Overlay', 'Nakładka'],
  add: ['Add', 'Dodawanie'],
  darken: ['Darken', 'Przyciemnianie'],
  lighten: ['Lighten', 'Rozjaśnianie'],
  softLight: ['Soft light', 'Łagodne światło'],
  difference: ['Difference', 'Różnica'],
}
const CURVES: Names<Curve> = {
  inOut: ['Smooth', 'Płynnie'],
  linear: ['Even', 'Równo'],
  in: ['Slow start', 'Wolny start'],
  out: ['Slow arrival', 'Wolny koniec'],
  hold: ['Jump', 'Skokowo'],
  back: ['Overshoot', 'Z zapasem'],
  elastic: ['Elastic', 'Sprężyście'],
  bounce: ['Bounce', 'Z odbiciem'],
}
const DIRECTIONS: Names<Direction> = { left: ['left', 'w lewo'], right: ['right', 'w prawo'], up: ['up', 'w górę'], down: ['down', 'w dół'] }

const say = <K extends string>(names: Names<K>) => (k: K) => {
  const name: [string, string] | undefined = names[k]
  return name ? l(name[0], name[1]) : k
}
const keys = <K extends string>(names: Names<K>) => Object.keys(names) as K[]
export const propertyName = say(PROPERTIES)
export const presetName = say(PRESETS)
export const transitionName = say(TRANSITIONS)
export const blendName = say(BLENDS)
export const curveName = say(CURVES)
export const directionName = say(DIRECTIONS)
export const isProperty = (k: string): k is Property => k in PROPERTIES
export const [transitions, blends, curves, directions] = [keys(TRANSITIONS), keys(BLENDS), keys(CURVES), keys(DIRECTIONS)]
