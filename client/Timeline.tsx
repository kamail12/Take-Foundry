import { Minus, Plus, Volume2, VolumeX, MessageSquareText } from 'lucide-react'
import { EditorIcon } from './editorIcons.tsx'
import { useTimeline } from './useTimeline.ts'
import { media, type Controller } from './useStudio.ts'
import './timeline.css'

import type { Clip } from '../server/project.ts'
import { useFilmstrip, useWaveform } from './useTrackMedia.ts'

function Waveform({
  clip,
  file,
  width,
  muted,
  label,
}: {
  label: string
  clip?: Clip
  file?: string
  width: number
  muted: boolean
}) {
  const wave = useWaveform(file ?? clip?.audio, width, clip?.peaks)
  return (
    <svg
      className="waveform"
      data-muted={muted}
      viewBox={'0 -20 ' + (wave?.units ?? 1) + ' 40'}
      preserveAspectRatio="none"
      aria-label={label}
    >
      {wave && <path d={wave.d} fill="currentColor" />}
    </svg>
  )
}

function Filmstrip({ clip, frames, width }: { clip?: Clip; frames: number; width: number }) {
  const columns = Math.min(frames, Math.round(width / 92))
  const ref = useFilmstrip(clip?.video, frames, columns > 5 ? columns : 0)
  return (
    <div className="filmstrip">
      {clip?.frames.map((f) => (
        <img key={f.index} alt="" src={media(f.file)} />
      ))}
      {columns > 5 && <canvas ref={ref} hidden aria-hidden="true" />}
    </div>
  )
}

export function Timeline({ c }: { c: Controller }) {
  const axis = useTimeline(c)
  const { percent, level, setLevel } = axis
  const { rows } = c.mixer
  const sound = c.muted ? c.labels.trackOn : c.labels.trackOff
  return (
    <footer className="panel">
      <div className="timeline-tools">
        <h2>
          <EditorIcon name="timeline" />
          {c.labels.timeline}
        </h2>
        <button className="newNote" onClick={c.annotate} title={c.labels.addNote + ' (M)'}>
          <EditorIcon name="annotation" />
          <span>{c.labels.addNote}</span>
          <kbd aria-hidden="true">M</kbd>
        </button>
        <span className="meta">
          <span>{c.cutLabel}</span> <i />
          {c.total / c.fps} s <i />
          {c.fps} {c.labels.fps}
        </span>
        <div className="zoom">
          <button
            title={c.labels.zoomOut}
            aria-label={c.labels.zoomOut}
            disabled={level === 0}
            onClick={() => setLevel(level - 1)}
          >
            <Minus size={16} />
          </button>
          <input
            aria-label={c.labels.zoom}
            aria-valuetext={axis.zoom + '×'}
            type="range"
            min={0}
            max={3}
            value={level}
            onChange={(e) => setLevel(+e.target.value)}
          />
          <button
            title={c.labels.zoomIn}
            aria-label={c.labels.zoomIn}
            disabled={level === 3}
            onClick={() => setLevel(level + 1)}
          >
            <Plus size={16} />
          </button>
          <button title={c.labels.fit} aria-label={c.labels.fit} onClick={() => setLevel(0)}>
            <EditorIcon name="fit" />
          </button>
        </div>
      </div>
      <div className="tracks" data-split={!!rows.length}>
        <div className="track-labels">
          <div title={c.labels.video}>
            <EditorIcon name="clip" />
            <span>V1</span>
          </div>
          {rows.map(({ id, muted, volume }) => {
            const title = (muted ? c.labels.enable : c.labels.mute) + ' ' + c.labels.objects[id]
            return (
              <div className="track-control" key={id}>
                <button
                  onClick={() => c.mixer.toggle(id)}
                  aria-pressed={muted}
                  aria-label={title}
                  title={title}
                >
                  {muted ? <VolumeX size={15} /> : <Volume2 size={15} />}
                  <span>{c.labels.tracks[id]}</span>
                </button>
                <input
                  aria-label={c.labels.level + ' · ' + c.labels.tracks[id]}
                  type="range"
                  min="0"
                  max="100"
                  value={Math.round(volume * 100)}
                  title={Math.round(volume * 100) + '%'}
                  onChange={(e) => c.mixer.level(id, +e.target.value / 100)}
                />
              </div>
            )
          })}
          {!rows.length && (
            <button title={sound} aria-label={sound} aria-pressed={c.muted} onClick={c.mute}>
              {c.muted ? <VolumeX size={18} /> : <Volume2 size={18} />}
              <span>Mix</span>
            </button>
          )}
        </div>
        <div className="track-window" ref={axis.viewport} onScroll={axis.onScroll}>
          <div className="sequence" style={{ width: axis.zoom * 100 + '%' }}>
            <div className="ruler" aria-hidden="true">
              {axis.ticks.map((t) => (
                <div key={t.frame} className={t.label ? 'major' : ''} style={{ left: percent(t.frame) }}>
                  {t.label && !t.covered && <span>{t.label}</span>}
                </div>
              ))}
            </div>
            <div className="flex">
              {c.seq.map(({ shot, version, start, end, index }) => (
                <div
                  className="clip"
                  key={shot.id}
                  style={{ width: percent(end - start) }}
                  data-active={shot.id === c.current.shot.id}
                >
                  <div className="strip">
                    <div className="clip-info">
                      <span>{index}</span>
                      <strong>{shot.title}</strong>
                      <b>v{version.number}</b>
                      <span>{shot.duration} s</span>
                    </div>
                    <Filmstrip
                      key={version.number}
                      clip={version.clip}
                      frames={end - start}
                      width={axis.zoom > 1 ? axis.pixels(end - start) : 0}
                    />
                  </div>
                  {!rows.length && (
                    <Waveform
                      key={'audio' + version.number}
                      clip={version.clip}
                      width={axis.pixels(end - start)}
                      muted={c.muted}
                      label={c.labels.audio}
                    />
                  )}
                </div>
              ))}
            </div>
            {rows.map((row) => (
              <Waveform
                key={row.file}
                file={row.file}
                width={axis.pixels(c.total)}
                label={c.labels.tracks[row.id]}
                muted={row.muted || c.muted || !row.volume}
              />
            ))}
            <input
              className="scrubber"
              aria-label={c.labels.position}
              type="range"
              min={0}
              max={c.total - 1}
              value={c.frame}
              aria-valuetext={c.stamp(c.frame)}
              onChange={(e) => c.seek(+e.target.value)}
              onPointerDown={axis.start}
              onPointerMove={axis.track}
              onPointerLeave={axis.leave}
            />
            {axis.displayHover && axis.hover !== undefined && (
              <div className="ghost" style={{ left: percent(axis.hover) }} />
            )}
            <div className="head" style={{ left: percent(c.frame) }} />
            {axis.playVisible && (
              <span className="play-stamp" style={{ left: axis.playX }}>
                {c.stamp(c.frame)}
              </span>
            )}
            {axis.displayHover && axis.hover !== undefined && (
              <span className="hover-stamp" style={{ left: axis.hoverX }}>
                {c.stamp(axis.hover)}
              </span>
            )}
            {Array.from(c.markers, ([frame, notes]) => {
              const note = notes[0]
              const many = notes.length > 1
              const title = many
                ? c.labels.markerGroup + ': ' + notes.length
                : c.labels.marker + ' ' + (c.notes.indexOf(note) + 1)
              const expanded = axis.group === frame
              return (
                <div
                  key={frame}
                  onBlur={(e) => {
                    if (!e.currentTarget.contains(e.relatedTarget)) axis.openGroup(undefined)
                  }}
                  onKeyDown={(e) => {
                    if (e.key === 'Escape') axis.openGroup(undefined)
                  }}
                >
                  <button
                    className="marker"
                    style={{ left: 'clamp(16px, ' + percent(frame) + ', 100% - 16px)' }}
                    title={c.stamp(frame) + ' · ' + (many ? title : note.text)}
                    onClick={() => (many ? axis.openGroup(expanded ? undefined : frame) : c.showNote(note))}
                    aria-expanded={many ? expanded : undefined}
                    aria-label={title}
                  >
                    <MessageSquareText size={13} />
                    {many && notes.length}
                  </button>
                  {many && expanded && (
                    <div className="note-picker" style={{ left: axis.groupX(frame) }}>
                      {notes.map((n) => (
                        <button
                          key={n.id}
                          onClick={() => {
                            axis.openGroup(undefined)
                            c.showNote(n)
                          }}
                        >
                          <b>v{n.version}</b>
                          <span>{n.text}</span>
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              )
            })}
          </div>
        </div>
      </div>
    </footer>
  )
}
