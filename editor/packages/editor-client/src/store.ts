// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

/** Smallest possible observable value. */
export class Store<T extends object> {
  private listeners = new Set<() => void>()
  value: T
  constructor(value: T) {
    this.value = value
  }
  get = () => this.value
  set(patch: Partial<T>) {
    if (Object.entries(patch).every(([k, v]) => Object.is(this.value[k as keyof T], v))) return
    this.value = { ...this.value, ...patch }
    this.listeners.forEach((f) => f())
  }
  subscribe = (f: () => void) => {
    this.listeners.add(f)
    return () => void this.listeners.delete(f)
  }
}
