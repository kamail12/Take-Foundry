import { useEffect, useState } from 'react'
import type { State } from '../server/studio.ts'

type Language = 'pl' | 'en'
const preference = 'take-foundry.language'

const pl = {
  language: 'Język',
  editNote: 'Edytuj adnotację',
  saveChanges: 'Zapisz zmiany',
  markerGroup: 'Adnotacje',
  finishEdit: 'Zapisz zmiany lub anuluj edycję bieżącej adnotacji.',
  queue: 'Kolejka',
  renderQueue: 'Kolejka renderów',
  export: 'Eksportuj',
  scenes: 'Sceny i ujęcia',
  select: 'Wybierz',
  approved: 'Ujęcia do eksportu',
  of: 'z',
  exportChoice: 'do eksportu',
  chosen: 'Wybrano',
  queueHelp: 'Podgląd to jedno ujęcie. Montaż łączy wszystkie ujęcia z dźwiękiem.',
  download: 'Pobierz MP4',
  tracks: { music: 'Muzyka', effects: 'Efekty', red: 'Kapitan', blue: 'Kapitanka', narration: 'Lektor' },
  objects: { music: 'muzykę', effects: 'efekty', red: 'kapitana', blue: 'kapitankę', narration: 'lektora' },
  enable: 'Włącz',
  level: 'Głośność',
  stems: 'Ścieżki WAV',
  review: 'Do oceny',
  plan: 'Plan',
  shotPlan: 'Plan ujęcia',
  preview: 'Podgląd filmu',
  planned: 'Zaplanowano',
  previousCut: 'Poprzednie cięcie',
  previousFrame: 'Poprzednia klatka',
  pause: 'Pauza',
  play: 'Odtwórz',
  nextFrame: 'Następna klatka',
  nextCut: 'Następne cięcie',
  unmute: 'Włącz dźwięk',
  mute: 'Wycisz',
  fullscreen: 'Pełny ekran',
  frames: 'Klatki kontrolne',
  noFrames: 'Klatki pojawią się po renderze.',
  versions: 'Wersje ujęcia',
  currentNotes: 'Bieżąca wersja',
  allNotes: 'Wszystkie',
  cut: 'Montaż',
  customCut: 'Wybór własny',
  versionApproved: 'Zaakceptowana',
  render: 'Render',
  accepted: 'Zaakceptowano',
  approve: 'Wybierz',
  cancel: 'Anuluj',
  renderPreview: 'Renderuj podgląd',
  notes: 'Adnotacje dla AI',
  note: 'Adnotacja dla AI',
  placeholder: 'Co zmienić i dlaczego?',
  discard: 'Odrzuć szkic',
  save: 'Zapisz adnotację',
  project: 'Projekt',
  exportFilm: 'Eksport filmu',
  close: 'Zamknij',
  noJobs: 'Brak zadań.',
  fps: 'kl./s',
  pending: 'Wybierz wersję',
  exportHint:
    'Do eksportu wybierz po jednej wersji każdego ujęcia. Montaż roboczy możesz obejrzeć bez tego wyboru. Używa najnowszych wersji i bieżącego miksu.',
  draft: 'Złóż montaż roboczy',
  opening: 'Otwieranie projektu…',
  offline: 'Utracono połączenie z lokalnym serwerem',
  trackOn: 'Włącz ścieżkę A1',
  trackOff: 'Wycisz ścieżkę A1',
  timeline: 'Oś czasu',
  addNote: 'Dodaj adnotację',
  zoomOut: 'Pomniejsz oś czasu',
  zoom: 'Powiększenie osi czasu',
  zoomIn: 'Powiększ oś czasu',
  fit: 'Dopasuj cały film',
  video: 'Obraz',
  audio: 'Dźwięk',
  position: 'Pozycja filmu',
  marker: 'Adnotacja',
  status: {
    queued: 'W kolejce',
    running: 'Renderowanie',
    cancelled: 'Anulowano',
    done: 'Gotowe',
    failed: 'Błąd',
  },
  kind: { preview: 'Podgląd', draft: 'Montaż roboczy', export: 'Eksport' },
}
const en: typeof pl = {
  language: 'Language',
  editNote: 'Edit note',
  saveChanges: 'Save changes',
  markerGroup: 'Notes',
  finishEdit: 'Save changes or cancel the current edit first.',
  queue: 'Queue',
  renderQueue: 'Render queue',
  export: 'Export',
  scenes: 'Scenes and shots',
  select: 'Select',
  approved: 'Shots for export',
  of: 'of',
  exportChoice: 'for export',
  chosen: 'Selected',
  queueHelp: 'A preview is one shot. A cut combines all shots with audio.',
  download: 'Download MP4',
  tracks: {
    music: 'Music',
    effects: 'Effects',
    red: 'Red captain',
    blue: 'Blue captain',
    narration: 'Narrator',
  },
  objects: {
    music: 'music',
    effects: 'effects',
    red: 'red captain',
    blue: 'blue captain',
    narration: 'narrator',
  },
  enable: 'Unmute',
  level: 'Volume',
  stems: 'WAV tracks',
  review: 'For review',
  plan: 'Planned',
  shotPlan: 'Shot plan',
  preview: 'Film preview',
  planned: 'Planned',
  previousCut: 'Previous cut',
  previousFrame: 'Previous frame',
  pause: 'Pause',
  play: 'Play',
  nextFrame: 'Next frame',
  nextCut: 'Next cut',
  unmute: 'Unmute',
  mute: 'Mute',
  fullscreen: 'Full screen',
  frames: 'Review frames',
  noFrames: 'Review frames will appear after rendering.',
  versions: 'Shot versions',
  currentNotes: 'Current version',
  allNotes: 'All',
  cut: 'Cut',
  customCut: 'Custom selection',
  versionApproved: 'Approved',
  render: 'Render',
  accepted: 'Approved',
  approve: 'Select',
  cancel: 'Cancel',
  renderPreview: 'Render preview',
  notes: 'Notes for AI',
  note: 'Note for AI',
  placeholder: 'What should change and why?',
  discard: 'Discard draft',
  save: 'Save note',
  project: 'Project',
  exportFilm: 'Export film',
  close: 'Close',
  noJobs: 'No jobs yet.',
  fps: 'fps',
  pending: 'Choose a version',
  exportHint:
    'Choose one version per shot for export. You can preview a rough cut anytime using the latest versions and the current mix.',
  draft: 'Build rough cut',
  opening: 'Opening project…',
  offline: 'Lost connection to the local server',
  trackOn: 'Unmute track A1',
  trackOff: 'Mute track A1',
  timeline: 'Timeline',
  addNote: 'Add note',
  zoomOut: 'Zoom out',
  zoom: 'Timeline zoom',
  zoomIn: 'Zoom in',
  fit: 'Fit entire film',
  video: 'Video',
  audio: 'Audio',
  position: 'Film position',
  marker: 'Note',
  status: { queued: 'Queued', running: 'Rendering', cancelled: 'Cancelled', done: 'Ready', failed: 'Failed' },
  kind: { preview: 'Preview', draft: 'Rough cut', export: 'Export' },
}

// The demo predates the language setting. Match only its original copy in the view.
const demo = new Map([
  ['Start za rufą', 'Opening behind the stern'],
  ['Łuk od burty do dziobu', 'Arc from the side to the bow'],
  ['Powrót nad kilwater', 'Back over the wake'],
  ['Łuk nad przystanią', 'Arc above the pier'],
  ['Zbliżenie na załogę', 'Push in on the crew'],
  ['Pożegnanie', 'Farewell'],
  [
    'Załogi schodzą na molo i dziękują sobie za wspólny rejs.',
    'The captains walk onto the pier and thank each other for the trip.',
  ],
  ['Przystań', 'Harbor'],
  ['Przy molo', 'At the pier'],
  ['Oba holowniki zwalniają przy drewnianym molo.', 'Both tugs slow down alongside the wooden pier.'],
  ['Wspólny kurs do boi', 'Heading for the buoys together'],
  ['Oba holowniki mijają boje', 'Both tugs pass the buoys'],
  ['Drugi holownik podpływa do burty · 10 s', 'A second tug pulls alongside · 10 s'],
  ['Między bojami', 'Between the Buoys'],
  ['Przeprawa', 'The Crossing'],
  ['Podejście', 'Approach'],
  ['Boczna fala', 'Wave impact'],
  ['Przejście', 'Passage'],
  ['Holownik obiera kurs na dwie boje.', 'The tug heads toward two buoys.'],
  [
    'Fala uderza w burtę. Statek przechyla się i odzyskuje równowagę.',
    'A wave hits the tug broadside. It heels over and rights itself.',
  ],
  [
    'Statek mija boje i wypływa w stronę słońca.',
    'The tug slips between the buoys and sails toward the sun.',
  ],
  ['Pierwsza wersja', 'Initial version'],
  ['Korekta', 'Revision'],
  ['Mocniejszy przechył i więcej miejsca nad masztem', 'Stronger roll and more headroom above the mast'],
])
const errors = new Map([
  ['Nie znaleziono adnotacji', 'Note not found.'],
  ['Treść została zmieniona. Otwórz adnotację ponownie.', 'The note has changed. Reopen it before editing.'],
  ['Wymagany interfejs studia', 'Use the studio interface.'],
  ['Zbyt długie żądanie', 'Request too long.'],
  ['Błąd żądania', 'Request failed.'],
  ['Nieznane ujęcie', 'Unknown shot.'],
  ['Nieznana wersja', 'Unknown version.'],
  ['Klatka poza ujęciem', 'Frame outside the shot.'],
  ['Brakuje akceptacji ujęć w UI', 'Approve each shot in the studio first.'],
  ['Serwer został zatrzymany. Ponów render.', 'The server stopped. Retry the render.'],
  ['Najpierw wyrenderuj podgląd', 'Render a preview first.'],
  ['Nieznane zadanie', 'Unknown job.'],
  ['Nieznana operacja', 'Unknown operation.'],
])
function translateError(error: string) {
  const message = error.replace(/^Error: /, '')
  if (message.startsWith('Brakuje podglądu: ')) {
    const shot = message.slice('Brakuje podglądu: '.length)
    return 'Missing preview for ' + (demo.get(shot) ?? shot)
  }
  return errors.get(message) ?? error
}
export function localize(state: State, language: Language): State {
  if (language === 'pl') return state
  const p = state.project
  const translate = (s: string) => demo.get(s) ?? s
  return {
    ...state,
    project: {
      ...p,
      title: translate(p.title),
      scenes: p.scenes.map((s) => ({ ...s, title: translate(s.title) })),
      shots: p.shots.map((s) => ({
        ...s,
        title: translate(s.title),
        plan: translate(s.plan),
        versions: s.versions.map((v) => ({ ...v, reason: translate(v.reason) })),
      })),
    },
    jobs: state.jobs.map((j) => (j.error ? { ...j, error: translateError(j.error) } : j)),
  }
}
function initialLanguage(): Language {
  try {
    return localStorage.getItem(preference) === 'en' ? 'en' : 'pl'
  } catch {
    return 'pl'
  }
}
export function useLanguage(state: State | undefined, error: string) {
  const [language, setLanguage] = useState(initialLanguage)
  const view = state && localize(state, language)
  const title = view?.project.title
  useEffect(() => {
    document.documentElement.lang = language
    document.title = title ? title + ' · Take Foundry' : 'Take Foundry'
  }, [language, title])
  function chooseLanguage(next: Language) {
    setLanguage(next)
    try {
      localStorage.setItem(preference, next)
    } catch {
      /* Private browsing may disable storage. */
    }
  }
  return {
    state: view,
    language,
    chooseLanguage,
    labels: language === 'en' ? en : pl,
    error: language === 'en' ? translateError(error) : error,
  }
}
