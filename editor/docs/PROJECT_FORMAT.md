# Project format

A project is a folder. Copy it, put it in version control or back it up like any other folder.

| Path | Content |
| --- | --- |
| `project.json` | The document of the last save |
| `autosave.json` | Work in the window that has not been saved yet. Removed by a save |
| `history.jsonl` | One line per change: revision, time, person or agent, label, what changed, the operations |
| `backups/` | The ten previous versions of `project.json` |
| `exports/` | Finished films and `index.jsonl` with their settings. Exports that failed have a line with the reason |
| `scenes/NAME/` | Code of a scene drawn by a program: `scene.js` or `index.html` with its models, textures and fonts |
| `media/generated/` | Films made from code or from the pictures of other programs. They can be made again from `scenes/` |
| `media/` | Copies of imported files, when the setting for copying is on or after `media_collect` |
| `imports/` | Untouched copies of imported first-generation projects |
| `.lock` | Held while a process has the project open |

Media stays where it is, unless copying is switched on in the settings. The document stores a path, relative for files inside the folder.

New projects are created in the storage folder, which the person chooses at the first start and can change in the settings:

| Path | Content |
| --- | --- |
| `Projects/` | Project folders |
| `Settings/` | Settings, recent projects, permissions, and the address of an open window |
| `Cache/` | Waveforms and thumbnails, up to 1 GB by default. Deleting it loses nothing |

Outside that folder the program keeps one line of text, the path of the folder. On macOS it is
`~/Library/Application Support/TakeFoundry/location.txt`.

The window writes `autosave.json` after each change and `project.json` on save, on closing the project and on quitting. The command line and an assistant working
without a window save each change directly. Every file is written under a temporary name, flushed to disk and renamed. When the
autosave is newer than the document, or the document is damaged, opening the project uses the autosave and says so.

## Document

`project.json` is JSON with these top-level fields.

| Field | Meaning |
| --- | --- |
| `schema`, `schemaVersion` | Always `takefoundry.project`, and `1` |
| `id`, `title` | Random id, name shown to people |
| `revision` | Grows with every change, including undo and redo. Never reused |
| `nextId` | Counter behind the short ids (`c12`, `a6`, `n88`) |
| `activeSequence` | Sequence open in the editor |
| `assets` | Source files: path, size, fingerprint, length, picture and sound properties |
| `transcripts` | Words with source times, per asset |
| `sequences` | Films made from the same material, for example 16:9 and 9:16. Each has a size, a frame rate, tracks and captions |
| `annotations` | Notes, see below |
| `scenes`, `shots` | Plan and takes imported from the first generation. The `approved` take is a decision of a person |
| `imports` | Where imported material came from |

`takefoundry schema` prints the complete JSON Schema, including all operations. The Rust types are in
[`crates/tf-core/src/model.rs`](../crates/tf-core/src/model.rs).

### Time

Times are integers. One second is 705 600 000 units, so a frame at every common rate and a sample at 44.1 and 48 kHz are whole
numbers. Frame rates are fractions: `{ "num": 30000, "den": 1001 }`.

### Tracks and clips

Video tracks come first, from bottom to top, then audio tracks. Clips on a track are sorted and never overlap.

```json
{
  "id": "c12",
  "content": { "type": "media", "assetId": "a6" },
  "start": 0,
  "duration": 19204080000,
  "sourceIn": 0,
  "lineage": "c12",
  "link": "l13",
  "opacity": 1.0
}
```

`lineage` is shared by all pieces cut from one original clip. `link` joins a picture with its sound. Fields with their default value are
left out: `transform` (fit, position, scale, rotation, tilt), `crop`, `speed`, `reverse`, `gainDb`, `pan`, `fadeIn`, `fadeOut`, `look`, `mask`, `key`,
`blend`, `motionBlur`. Positions and sizes are fractions of the canvas, so a copy in another shape needs few corrections.

`content.type` is `media`, `text`, `solid` or `adjust`. The last one is the camera of the film: it has no picture, and its movement and look apply to all tracks below it.

`motion` holds keyframes: a list of properties, each with times from the start of the clip, values and the easing to the next key. A property with keyframes no longer
uses its fixed value. `crossfade` is the length of the transition from the clip before, centred on the cut, and `transition` its kind, direction, colour and easing.
Without `transition` it is a dissolve.

### Films from code

An asset made from a scene remembers what it came from. The hash covers the code, the parameters and the format, so the editor knows when a film is out of date.

```json
{
  "id": "a9",
  "kind": "video",
  "name": "title.mp4",
  "path": "media/generated/scenes/title.mp4",
  "origin": { "system": "scene", "scene": { "name": "title", "film": "title", "sha256": "5c1f0a…", "params": { "text": "Harbour" } } }
}
```

## Notes

A note has an `anchor`, which never changes, and a `placement`, which is computed again after every edit.

```json
{
  "id": "n88",
  "text": "Hold on the wave a little longer before the deck shot",
  "author": "user",
  "createdAt": "2026-12-23T23:24:34Z",
  "anchor": {
    "sequenceId": "s1",
    "revision": 7,
    "timelineStart": 20156640000,
    "timelineEnd": 20168400000,
    "range": false,
    "pieces": [
      { "clipId": "c82", "lineage": "c12", "assetId": "a6", "sourceStart": 24413760000, "sourceEnd": 24425520000 }
    ],
    "region": { "x": 0.175, "y": 0.392, "w": 0.266, "h": 0.417 },
    "sourceRegion": { "x": 0.175, "y": 0.392, "w": 0.266, "h": 0.417 }
  },
  "placement": {
    "link": "attached",
    "timelineStart": 20156640000,
    "timelineEnd": 20168400000,
    "segments": [
      {
        "clipId": "c82", "assetId": "a6",
        "timelineStart": 20156640000, "timelineEnd": 20168400000,
        "sourceStart": 24413760000, "sourceEnd": 24425520000
      }
    ],
    "region": { "x": 0.175, "y": 0.392, "w": 0.266, "h": 0.417 }
  },
  "resolution": {
    "by": "agent",
    "at": "2026-12-23T23:24:47Z",
    "revision": 9,
    "note": "The cut to the wave comes 30 frames earlier"
  }
}
```

The anchor stores the exact timeline frame or range, the clip, the source asset, the source time, the revision the author was looking at and
the marked area, both on the canvas and in coordinates of the source picture. The placement is found by source material: the engine looks for clips of
the same lineage that still show the marked source time. That is why a note follows its frame through trims, splits and moves.

| `placement.link` | Meaning |
| --- | --- |
| `attached` | All marked material is on the timeline |
| `partial` | Part of a marked range was cut away |
| `sourceReplaced` | The clip is there but shows other material, for example a newer take |
| `detached` | The material is gone. `detached.reason` is `clipDeleted`, `trimmedOut` or `sequenceDeleted`, with the revision that removed it |
| `timelineOnly` | The note was made over an empty spot |

A detached note keeps its last position and text. Undo, or bringing the material back, attaches it again. `annotation.relink` pins it to another frame.
Resolving stores who did it, when, in which revision and a sentence about what was changed.

## Versions

A file with a higher `schemaVersion` is refused with `newer_version` and stays as it is. Version 1 is the first one, so there are no migrations yet.
First-generation projects are not upgraded in place: `takefoundry import-legacy` reads them and creates a new folder.
