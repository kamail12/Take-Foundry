import { createRoot } from 'react-dom/client'
import { useEffect, useRef } from 'react'
import {
  Activity,
  ArrowUp,
  Check,
  ChevronDown,
  CircleCheck,
  CircleDashed,
  Clapperboard,
  Clock3,
  Download,
  Film,
  Layers3,
  MessageSquareText,
  Pencil,
  MonitorPlay,
  Square,
  Volume2,
  VolumeX,
  X,
} from 'lucide-react'
import { busy, media, useConnection, useStudio, type Controller } from './useStudio.ts'
import type { State } from '../server/studio.ts'
import logo from './assets/take-foundry.png'
import { EditorIcon } from './editorIcons.tsx'
import { Timeline } from './Timeline.tsx'
import './style.css'

type Props = { c: Controller }
function Header({ c }: Props) {
  const count = c.jobs.filter(busy).length
  return (
    <header className="flex items-center justify-between">
      <div className="brand flex items-center gap-2.5">
        <img alt="" className="logo" src={logo} />
        Take Foundry
      </div>
      <button
        className="project flex items-center gap-2"
        title={c.p.title}
        onClick={() => c.setPanel('project')}
      >
        <Film size={16} />
        <span className="truncate">{c.p.title}</span>
        <ChevronDown size={14} />
      </button>
      <div className="header-actions flex items-center gap-3">
        <div className="languages" role="group" aria-label={c.labels.language}>
          <button
            lang="pl"
            aria-label="Polski"
            title="Polski"
            aria-pressed={c.language === 'pl'}
            onClick={() => c.chooseLanguage('pl')}
          >
            PL
          </button>
          <button
            lang="en"
            aria-label="English"
            title="English"
            aria-pressed={c.language === 'en'}
            onClick={() => c.chooseLanguage('en')}
          >
            EN
          </button>
        </div>
        <button
          className="queue flex items-center gap-2"
          aria-label={c.labels.renderQueue}
          onClick={() => c.setPanel('queue')}
        >
          <EditorIcon name="queue" />
          <span>{c.labels.queue}</span>
          {count > 0 && <b>{count}</b>}
        </button>
        <button
          className="primary"
          title={c.labels.export}
          aria-label={c.labels.export}
          onClick={() => c.setPanel('export')}
        >
          <EditorIcon name="export" />
          <span>{c.labels.export}</span>
        </button>
      </div>
    </header>
  )
}
function Shots({ c }: Props) {
  return (
    <aside className="panel shots flex flex-col">
      <h2>
        <Layers3 />
        {c.labels.scenes}
      </h2>
      <div className="grow">
        {c.p.scenes.map((scene) => {
          const list = c.seq.filter((e) => e.shot.sceneId === scene.id)
          const closed = c.collapsed.includes(scene.id)
          return (
            <section key={scene.id}>
              <button
                className="scene"
                aria-expanded={!closed}
                onClick={() =>
                  c.fold(closed ? c.collapsed.filter((x) => x !== scene.id) : [...c.collapsed, scene.id])
                }
              >
                <ChevronDown size={15} className={closed ? '-rotate-90' : ''} />
                {scene.title}
                <span className="ml-auto">{list.reduce((a, e) => a + e.shot.duration, 0)} s</span>
              </button>
              {!closed &&
                list.map(({ shot, version, index, start }) => (
                  <button
                    key={shot.id}
                    aria-label={c.labels.select + ' ' + shot.title}
                    className="shot"
                    aria-pressed={shot.id === c.current.shot.id}
                    onClick={() => c.seek(start)}
                  >
                    <span className="thumb">
                      {version.clip ? (
                        <img src={media(version.clip.frames[2].file)} alt="" />
                      ) : (
                        <Film size={18} />
                      )}
                      <small>{index}</small>
                    </span>
                    <span className="min-w-0 text-left">
                      <strong className="block truncate">{shot.title}</strong>
                      <span className="sub">
                        {shot.duration} s <i /> v{version.number}
                      </span>
                    </span>
                    {shot.approved === version.number ? (
                      <CircleCheck className="ok ml-auto" aria-label={c.labels.versionApproved} />
                    ) : version.clip ? (
                      <Clock3 aria-label={c.labels.review} className="ml-auto" />
                    ) : (
                      <CircleDashed aria-label={c.labels.plan} className="ml-auto" />
                    )}
                  </button>
                ))}
            </section>
          )
        })}
        <div className="plan">
          <h3>{c.labels.shotPlan}</h3>
          <p>{c.current.shot.plan}</p>
        </div>
      </div>
      <div className="approval">
        <span>{c.labels.approved}</span>
        <strong>
          {c.approved} {c.labels.of} {c.seq.length}
        </strong>
        <div className="flex gap-1">
          {c.seq.map((e) => (
            <div key={e.shot.id} className={e.shot.approved ? 'filled' : ''} />
          ))}
        </div>
      </div>
    </aside>
  )
}
function Player({ c }: Props) {
  const { shot, version: v, start } = c.current
  return (
    <main className="flex min-w-0 flex-col">
      <div className="screen">
        {c.file ? (
          <video
            key={c.file}
            ref={c.video}
            src={media(c.file)}
            muted={c.muted || !!c.mixer.rows.length}
            playsInline
            onEnded={c.ended}
            onClick={c.toggle}
            aria-label={c.labels.preview}
          />
        ) : (
          <div className="grid justify-items-center gap-3">
            <MonitorPlay size={40} />
            {c.job ? c.labels.status[c.job.status] : c.labels.planned} · {shot.title}
          </div>
        )}
      </div>
      {c.mixer.rows.map((row) => (
        <audio
          key={row.file}
          ref={(el) => c.mixer.bind(row.id, el)}
          src={media(row.file)}
          preload="auto"
          muted={row.muted || c.muted}
        />
      ))}
      <div className="transport flex items-center justify-between">
        <span className="time">
          {c.stamp(c.frame)} <span>/ {c.stamp(c.total)}</span>
        </span>
        <div className="shuttle">
          <button
            onClick={c.previousCut}
            title={c.labels.previousCut}
            aria-label={c.labels.previousCut}
            disabled={!c.frame}
          >
            <EditorIcon name="cut" />
          </button>
          <button
            onClick={() => c.seek(c.frame - 1)}
            title={c.labels.previousFrame}
            aria-label={c.labels.previousFrame}
            disabled={!c.frame}
          >
            <EditorIcon name="step" />
          </button>
          <button
            className="play"
            disabled={!c.file}
            onClick={c.toggle}
            aria-label={c.playing ? c.labels.pause : c.labels.play}
            title={c.playing ? c.labels.pause : c.labels.play}
          >
            <EditorIcon name={c.playing ? 'pause' : 'play'} />
          </button>
          <button
            onClick={() => c.seek(c.frame + 1)}
            title={c.labels.nextFrame}
            aria-label={c.labels.nextFrame}
            disabled={c.frame === c.total - 1}
          >
            <EditorIcon name="step" reverse />
          </button>
          <button
            onClick={c.nextCut}
            title={c.labels.nextCut}
            aria-label={c.labels.nextCut}
            disabled={c.frame === c.total - 1}
          >
            <EditorIcon name="cut" reverse />
          </button>
        </div>
        <div className="flex items-center gap-3">
          <span className="quality">540p</span>
          <button
            aria-label={c.muted ? c.labels.unmute : c.labels.mute}
            title={c.muted ? c.labels.unmute : c.labels.mute}
            onClick={c.mute}
          >
            {c.muted ? <VolumeX size={18} /> : <Volume2 size={18} />}
          </button>
          <button
            className="expand"
            disabled={!c.file}
            onClick={c.fullscreen}
            aria-label={c.labels.fullscreen}
            title={c.labels.fullscreen}
          >
            <EditorIcon name="full" />
          </button>
        </div>
      </div>
      <div className="review">
        <h3>
          <EditorIcon name="frames" />
          {c.labels.frames}
        </h3>
        <div className="grid grid-cols-5 gap-2.5">
          {v.clip?.frames.map((f) => (
            <button
              key={f.index}
              onClick={() => c.seek(f.index + start)}
              aria-pressed={c.frame === f.index + start}
            >
              <img alt="" src={media(f.file)} />
              <small>{c.stamp(f.index + start)}</small>
            </button>
          ))}
        </div>
        {!v.clip && <p>{c.labels.noFrames}</p>}
      </div>
    </main>
  )
}
function Inspector({ c }: Props) {
  const { shot, version: v, index } = c.current
  const job = c.job
  const accepted = shot.approved === v.number
  const notes = c.shotNotes
  return (
    <aside className="panel inspector">
      <h2>
        <Clapperboard />
        <span className="shot-index">{index}</span> {shot.title}
        <span className="ml-auto text-xs font-normal">{shot.duration} s</span>
      </h2>
      <section>
        <h3>
          <EditorIcon name="versions" />
          {c.labels.versions}
        </h3>
        <div className="version-list" key={shot.id}>
          {shot.versions.toReversed().map((t) => (
            <button
              className="version"
              key={t.number}
              title={t.reason}
              aria-pressed={t.number === v.number}
              onClick={() => c.review(t.number)}
            >
              <span className="badge">v{t.number}</span>
              <span className="text-left version-reason">{t.reason}</span>
              {t.number === shot.approved ? (
                <CircleCheck className="ok ml-auto" size={16} aria-label={c.labels.versionApproved} />
              ) : (
                <span className="radio ml-auto" />
              )}
            </button>
          ))}
        </div>
        <div className="render flex items-center gap-2">
          <Activity size={15} />
          {c.labels.render}
          <span className={'ml-auto ' + (job?.status === 'done' ? 'ok' : '')}>
            {job?.status === 'done' && <Check size={14} />}
            {job ? c.labels.status[job.status] : c.labels.planned}
            {job && busy(job) && ' ' + job.progress + '%'}
          </span>
        </div>
        {job?.error && <p role="alert">{job.error}</p>}
        {v.clip ? (
          <button className="accept" onClick={c.approve} disabled={accepted}>
            <CircleCheck size={16} />
            {accepted ? c.labels.chosen : c.labels.approve} v{v.number} {c.labels.exportChoice}
          </button>
        ) : job && busy(job) ? (
          <button className="accept" onClick={() => c.cancel(job)}>
            <Square size={13} />
            {c.labels.cancel}
          </button>
        ) : (
          <button className="accept" onClick={c.preview}>
            {c.labels.renderPreview}
          </button>
        )}
      </section>
      <section className="feedback">
        <h3>
          <MessageSquareText />
          {c.labels.notes}
        </h3>
        <div role="group" aria-label={c.labels.notes} className="note-filter">
          <button
            aria-label={c.labels.currentNotes}
            aria-pressed={!c.allNotes}
            onClick={() => c.setAllNotes(false)}
          >
            {c.labels.currentNotes} <span>{c.currentCount}</span>
          </button>
          <button
            aria-label={c.labels.allNotes}
            aria-pressed={c.allNotes}
            onClick={() => c.setAllNotes(true)}
          >
            {c.labels.allNotes} <span>{c.historyCount}</span>
          </button>
        </div>
        <div className="composer" data-editing={!!c.editing}>
          {c.editing ? (
            <strong className="edit-title">
              <Pencil size={14} />
              {c.labels.editNote}
            </strong>
          ) : (
            c.pinTitle && <p className="mb-1">{c.pinTitle}</p>
          )}
          <textarea
            ref={c.input}
            aria-label={c.labels.note}
            placeholder={c.labels.placeholder}
            maxLength={2000}
            readOnly={c.saving}
            value={c.text}
            onFocus={c.focusNote}
            onChange={(e) => c.change(e.target.value)}
            onKeyDown={(e) => {
              if ((e.metaKey || e.ctrlKey) && e.key === 'Enter') void c.save()
            }}
          />
          <div className="flex items-center gap-2">
            <span className="timestamp">
              <Clock3 size={12} />
              {c.stamp(c.pin?.frame ?? c.frame)}
            </span>
            <span className="text-xs">v{c.pin?.version ?? v.number}</span>
            {c.editing ? (
              <div className="edit-actions">
                <button onClick={c.cancelNote} disabled={c.saving}>
                  {c.labels.cancel}
                </button>
                <button className="primary" onClick={c.save} disabled={c.saving || !c.text.trim()}>
                  {c.labels.saveChanges}
                </button>
              </div>
            ) : (
              <>
                {c.pin && (
                  <button aria-label={c.labels.discard} onClick={c.cancelNote}>
                    <X size={14} />
                  </button>
                )}
                <button
                  className="send ml-auto"
                  aria-label={c.labels.save}
                  title={c.labels.save}
                  onClick={c.save}
                  disabled={c.saving || !c.text.trim()}
                >
                  <ArrowUp size={17} />
                </button>
              </>
            )}
          </div>
        </div>
        {notes.toReversed().map((n, i) => (
          <button
            ref={i === 0 ? c.firstNote : undefined}
            className="note"
            key={n.id}
            title={c.labels.editNote}
            aria-pressed={c.editing === n.id}
            onClick={() => c.showNote(n)}
          >
            <span>
              {c.stamp(n.frame)} · v{n.version}
              <Pencil size={13} className="ml-auto" />
            </span>
            {n.text}
          </button>
        ))}
      </section>
    </aside>
  )
}
function Panel({ c }: Props) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    ref.current?.showModal()
  }, [])
  if (!c.panel) return null
  return (
    <dialog
      ref={ref}
      className="panel"
      onClose={() => c.setPanel(null)}
      onClick={(e) => {
        if (e.target === ref.current) c.setPanel(null)
      }}
    >
      <div className="p-5">
        <h2>
          {
            {
              queue: c.labels.renderQueue,
              project: c.labels.project + ' · ' + c.p.title,
              export: c.labels.exportFilm,
            }[c.panel]
          }
          <button className="ml-auto" onClick={() => c.setPanel(null)} aria-label={c.labels.close}>
            <X size={18} />
          </button>
        </h2>
        {c.panel === 'queue' ? (
          <>
            <p className="queue-help">{c.jobs.length ? c.labels.queueHelp : c.labels.noJobs}</p>
            {c.jobs.toReversed().map((j) => (
              <div key={j.id} className="job">
                <div className="flex items-center justify-between">
                  <strong>{c.jobTitle(j)}</strong>
                  <span>
                    {c.labels.status[j.status]} {busy(j) && j.progress + '%'}
                  </span>
                </div>
                <p>
                  {j.kind === 'preview'
                    ? c.labels.kind.preview
                    : j.selection
                        .map((s) => c.p.shots.find((x) => x.id === s.shotId)?.title + ' v' + s.version)
                        .join(' · ')}
                </p>
                {j.error && <p role="alert">{j.error}</p>}
                {busy(j) && <button onClick={() => c.cancel(j)}>{c.labels.cancel}</button>}
                {j.files[0] && (
                  <a href={media(j.files[0])} download>
                    <Download size={14} />
                    {c.labels.download}
                  </a>
                )}
                {j.tracks && (
                  <details>
                    <summary>{c.labels.stems}</summary>
                    {Object.entries(j.tracks).map(([id, file]) => (
                      <a key={id} href={media(file)} download>
                        {c.labels.tracks[id as keyof typeof c.labels.tracks]}
                      </a>
                    ))}
                  </details>
                )}
              </div>
            ))}
          </>
        ) : (
          <>
            <p>
              960 × 540 · {c.fps} {c.labels.fps} · {c.total / c.fps} s · stereo
            </p>
            {c.seq.map((e) => (
              <div className="job flex justify-between" key={e.shot.id}>
                <strong>
                  {e.index} · {e.shot.title}
                </strong>
                <span>{e.shot.approved ? c.labels.accepted + ' v' + e.shot.approved : c.labels.pending}</span>
              </div>
            ))}
            <p>{c.labels.exportHint}</p>
            <div className="grid gap-2 mt-4">
              <button
                className="primary"
                disabled={c.approved !== c.seq.length}
                onClick={() => c.assemble('queue_export')}
              >
                {c.labels.export} MP4
              </button>
              <button
                className="accept"
                disabled={c.seq.some((e) => !e.shot.versions.at(-1)?.clip)}
                onClick={() => c.assemble('queue_preview')}
              >
                {c.labels.draft}
              </button>
            </div>
          </>
        )}
      </div>
    </dialog>
  )
}
function Studio({ connection, state }: { connection: ReturnType<typeof useConnection>; state: State }) {
  const c = useStudio(state, connection)
  return (
    <>
      <Header c={c} />
      <div className="workspace">
        <Shots c={c} />
        <Player c={c} />
        <Inspector c={c} />
      </div>
      <Timeline c={c} />
      {c.panel && <Panel c={c} />}
    </>
  )
}
function App() {
  const connection = useConnection()
  return (
    <>
      {connection.state ? (
        <Studio connection={connection} state={connection.state} />
      ) : (
        <p>{connection.labels.opening}</p>
      )}
      {(connection.error || connection.offline) && (
        <button className="error" onClick={() => connection.setError('')} role="alert">
          {connection.offline ? connection.labels.offline : connection.error}
        </button>
      )}
    </>
  )
}
createRoot(document.getElementById('root')!).render(<App />)
