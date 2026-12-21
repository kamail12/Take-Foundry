import { ease, type pose } from './motion.ts'
import { sweep } from './timing.ts'

export function voyageCamera({ t, z }: ReturnType<typeof pose>) {
  const move = (a: number, b: number) => ease((t - a) / (b - a))
  const angle =
    18 +
    151 * sweep(t, 0.2, 5.9, 1.35) +
    10 * move(5, 9.6) +
    177 * sweep(t, 9.05, 15.65, 1.45) +
    184 * sweep(t, 15.7, 21.7, 1.45)
  const radians = (angle * Math.PI) / 180
  const impact = Math.exp(-((t - 4.9) ** 2) * 1.6)
  const broadside = move(9.4, 12.3) - move(12.3, 15.5)
  const arrival = move(16.2, 18.55) - move(18.55, 21.9)
  const close = move(21.3, 24.6)
  const tx = -0.75 * (move(5.3, 8.4) - move(8.4, 11.1))
  const beacon =
    move(12.5, 14.05) -
    move(14.05, 15.5) +
    0.26 * (move(13.9, 15.4) - move(18, 19.5)) +
    1.32 * (move(16, 18.05) - move(18.65, 20.35))
  const ty = 1.53 + beacon + 0.18 * move(0, 4) + 0.48 * impact + 0.23 * close
  const tz = z - 1.55 * (1 - move(0, 3.8)) - 1.8 * move(18.5, 21.2) - 3.18 * move(21, 23.9)
  const radius =
    11.6 +
    1.55 * (move(15.6, 17.85) - move(19.05, 21.7)) -
    3.3 * move(0, 4.7) +
    1.1 * move(5.2, 9.4) +
    2.8 * move(9.7, 14.4) -
    3.8 * move(18.7, 22) -
    5.2 * close
  const y =
    4.65 -
    2 * move(0, 4.5) +
    1.05 * move(5.2, 9.2) +
    4.4 * broadside +
    0.9 * move(9.9, 15.5) +
    3.6 * arrival -
    2.33 * close
  return {
    angle,
    tx,
    ty,
    tz,
    y,
    x: tx + radius * Math.sin(radians) + 0.2 * close - 0.4 * move(24, 29),
    z: tz + radius * Math.cos(radians),
  }
}
