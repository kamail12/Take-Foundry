// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

/** The TF mark of the first generation, traced from `client/assets/take-foundry.png`. */
export const Mark = ({ size = 20 }: { size?: number }) => (
  <svg className="mark-tf" height={size} width={(size * 1197) / 962} viewBox="30 181 1197 962" aria-hidden="true">
    <path d="M152 181H857L730 380H670V526H1057L942 706H670V1021L583 1143H451V380H30ZM884 181H1227L1103 380H758Z" fill="var(--brand)" />
  </svg>
)

export const Logo = ({ size = 24 }: { size?: number }) => (
  <span className="logo" style={{ '--logo': `${size}px` } as object}>
    <Mark size={size} />
    Take Foundry
  </span>
)
