// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { Store } from '@takefoundry/editor-client'

export type Lang = 'en' | 'pl'
/** The system decides until the settings of the person arrive from the engine. */
export const language = new Store<{ lang: Lang }>({ lang: navigator.language.startsWith('pl') ? 'pl' : 'en' })
export function setLanguage(lang: Lang) {
  language.set({ lang })
  document.documentElement.lang = lang
}
/** Both versions stay next to each other in the code, so neither gets forgotten. */
export const l = (en: string, pl: string) => (language.value.lang === 'pl' ? pl : en)

/** Polish needs three forms: 1 klip, 2 klipy, 5 klipów. */
export function count(n: number, en: [string, string], pl: [string, string, string]) {
  if (language.value.lang === 'en') return `${n} ${n === 1 ? en[0] : en[1]}`
  const few = n % 10 >= 2 && n % 10 <= 4 && (n % 100 < 12 || n % 100 > 14)
  return `${n} ${n === 1 ? pl[0] : few ? pl[1] : pl[2]}`
}

/** Space on disk, in the units the system shows. */
export const space = (b: number) => (b >= 1e9 ? `${(b / 1e9).toFixed(b < 1e10 ? 2 : 1)} GB` : b >= 1e6 ? `${(b / 1e6).toFixed(b < 1e7 ? 1 : 0)} MB` : `${Math.ceil(b / 1e3)} kB`)

const messages: Record<string, [string, string]> = {
  conflict: ['Someone else changed the project a moment ago. Try again.', 'Ktoś przed chwilą zmienił projekt. Spróbuj jeszcze raz.'],
  overlap: ['Another clip is in the way. Hold ⌘ or Ctrl to overwrite it.', 'W tym miejscu leży inny klip. Przytrzymaj ⌘ lub Ctrl, żeby go nadpisać.'],
  track_locked: ['This track is locked.', 'Ta ścieżka jest zablokowana.'],
  project_in_use: ['The project is open in another TakeFoundry window.', 'Projekt jest otwarty w innym oknie TakeFoundry.'],
  newer_version: ['This project comes from a newer version of TakeFoundry.', 'Ten projekt pochodzi z nowszej wersji TakeFoundry.'],
  bad_project: ['The project file is damaged and there is no autosave to use.', 'Plik projektu jest uszkodzony, a autozapisu nie ma.'],
  does_not_fit: ['The film does not fit this size. A lower resolution, HEVC or a shorter range helps.', 'Film nie zmieści się w tym rozmiarze. Pomoże niższa rozdzielczość, HEVC albo krótszy fragment.'],
  file_exists: ['There is already a file or project with this name.', 'Plik lub projekt o tej nazwie już istnieje.'],
  disk_full: ['There is not enough free space on the disk.', 'Na dysku brakuje miejsca.'],
  media_offline: ['A source file is missing. Relink it first.', 'Brakuje pliku źródłowego. Najpierw wskaż jego nowe miejsce.'],
  different_file: ['This is not the file that was imported.', 'To nie jest ten sam plik, który został zaimportowany.'],
  not_approved: ['Every shot needs an approved take first.', 'Najpierw zatwierdź wersję każdego ujęcia.'],
  unreachable: ['The editing engine does not answer.', 'Silnik montażu nie odpowiada.'],
  no_encoder: ['This computer cannot write films in this format.', 'Ten komputer nie potrafi zapisać filmu w tym formacie.'],
  unsupported_system: ['This version plays and exports films on macOS only for now.', 'Ta wersja na razie odtwarza i eksportuje filmy tylko na macOS.'],
  no_storage: ['Choose a folder for your work first.', 'Najpierw wybierz folder na swoją pracę.'],
  storage_missing: ['The folder with your work cannot be reached. Connect its disk.', 'Folder z Twoją pracą jest niedostępny. Podłącz jego dysk.'],
  not_adjacent: ['A transition needs a clip that ends exactly where this one starts.', 'Przejście wymaga klipu, który kończy się dokładnie tam, gdzie ten się zaczyna.'],
  out_of_memory: ['There is not enough memory for this picture.', 'Brakuje pamięci na ten obraz.'],
}
/** People get a sentence in their language, details of rarer refusals stay in English. */
export const explain = (e: { code?: string; message?: string }) => {
  const known = messages[e.code ?? '']
  return known ? l(...known) : (e.message ?? String(e))
}
