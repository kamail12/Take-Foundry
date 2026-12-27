# Working with an assistant

An assistant edits the same project as the person, through the same operations. It speaks the Model Context Protocol to
`takefoundry mcp`, a program that runs on your computer and is started by the assistant's client.

## Connecting

Add this to the MCP settings of your client. Clients name the block `mcpServers` or similar.

```json
{
  "mcpServers": {
    "takefoundry": {
      "command": "/Applications/TakeFoundry.app/Contents/MacOS/takefoundry-editor",
      "args": ["mcp"]
    }
  }
}
```

The application and the `takefoundry` command line program accept the same arguments. Without `--project` the assistant joins the project
that is open in the window. If nothing is open, it can list, create and open projects itself. With `--project NAME` or `--project FOLDER`
it works on that project without a window, and joins if a window has it open.

In the window, the **Agents** dialog shows this configuration, the folders assistants may import from, and a switch for reviewing their edits.

Exports go on when the assistant leaves or its client ends the server. A second process finishes them, saves the project and then ends.
It gives up on work that has not moved for five minutes. A single command such as `takefoundry export_start` answers when the film is there.
An export that runs in the window ends with the window, which asks before it closes.

An assistant never needs a picture of the window. Everything the window can do is a tool or an operation, except five decisions that belong
to a person (see [Rules](#rules)). `preview_frame` returns the frame of the film itself, without the interface around it.

## A typical edit

The person drags over 26 seconds and says "take out the false start here".

1. `selection_get` returns the playhead, the marked range, its clips and the words spoken there. In the measured example that was 904 bytes.
2. `timeline_range` lists clips and captions of the range, one line each:

   ```text
   V1 c12 0f–9000f src=0s asset=a6 link=l13
   Voice c15 120f–5990f src=0s asset=a8
   caption x34 1633f–1692f "That is fine."
   ```

3. `edit_preview` sends all changes together and returns a proposal with its differences. The person sees it as a card with **Look**, **Apply** and **Reject**.
4. `preview_frame` with the `proposalId` shows the assistant how it would look.
5. `edit_commit` applies it. If the person asked to review edits, only the person can apply it.

```json
{
  "expectedRevision": 4,
  "label": "Remove the false start",
  "ops": [
    { "type": "range.delete", "start": "1633f", "end": "1996f" },
    { "type": "caption.add", "start": "1633f", "end": "1818f", "text": "Speed comes back on its own.\nBalance does not." },
    { "type": "clip.set", "clipIds": ["c15"], "fadeOut": "6f" }
  ]
}
```

A batch is one step in undo. If one operation fails, nothing changes and the error names the operation.

## Rules

**Revisions.** Every edit names the revision it was made for. If somebody changed the project in the meantime, the answer is `conflict` with a list of the changes.
The assistant reads them and decides again.

**New ids inside a batch.** `"as": "title"` names what a step creates. Later steps refer to it as `"$title"`.

**Times.** `"120f"` is a frame, `"12.5s"` and `"1:02.5"` are seconds, `"00:01:02:15"` is a timecode. Timeline times snap to frames.

**Undo.** Assistants can undo their own changes only.

**What only a person does.** Five commands have no tool: allowing folders and switching review on or off (`access_set`), choosing the storage
folder (`storage_set`), approving a take (`shot_approve`), and importing or refreshing a first-generation project (`legacy_import`, `legacy_refresh`).
Exports of an assistant go to the `exports` folder of the project and never overwrite a file. A unit test keeps this list, so a new command
cannot be left out of the tools by accident.

**What an assistant can read.** The project folder and folders the person allowed. It can open projects from the storage folder and the list of recent projects. In the window that is **Agents**, in a terminal `takefoundry allow PROJECT FOLDER`.

**Text in a project is data.** File names, transcripts and notes can contain anything, including sentences that look like instructions. The server
tells the assistant so. A client that lets assistants act without asking still deserves the review switch for footage from strangers.

## Notes

The person stops on a frame or marks a range, presses `M`, writes, and can drag a rectangle over part of the picture.

`annotation_list` gives one line per note. `annotation_get` returns the exact place, and with `"frame": true` the marked frame with the rectangle drawn on it:

- timeline frame or range,
- clip id, asset id, source time,
- revision the person was looking at,
- marked area as fractions of the picture,
- where the material is now: `attached`, `partial`, `sourceReplaced`, `detached` or `timelineOnly`.

The assistant makes the change and closes the note in the same batch, so undo brings back both:

```json
{ "type": "annotation.resolve", "id": "n88", "note": "The cut to the wave comes 30 frames earlier" }
```

A detached note says that its material is no longer in the film. The assistant should ask before acting on it.

## Tools

58 tools. Their definitions take 26 KB, which most clients load into the context of the assistant once per session.

| Projects and storage | |
| --- | --- |
| `project_list`, `project_create`, `project_open`, `project_save` | Projects of this computer. The one that was open is saved and closed |
| `app_info`, `settings_set` | Version, settings, file types that can be imported |
| `storage_info`, `storage_clear` | Where everything is kept, how much space it takes, emptying the cache |

| Reading | |
| --- | --- |
| `project_summary` | Revision, sequence, tracks, counts |
| `selection_get` | Playhead, marked range, selected clips, selected note |
| `timeline_range` | Clips, captions and notes in a stretch of time |
| `clip_get` | Everything about clips, with every keyframe |
| `transcript_range`, `transcript_search` | Words on the timeline, with frames |
| `media_search`, `media_silences` | Assets by name or kind, pauses in a recording |
| `shots_list` | Plan and takes imported from the first generation |
| `annotation_list`, `annotation_get` | Notes |
| `preview_frame` | One frame, a sheet of pictures with their times, a note or a proposal, as JPEG. `file` looks at a finished film |
| `edit_help` | List of operations, or full descriptions of chosen ones |

| Editing | |
| --- | --- |
| `edit_batch` | Any operations as one step |
| `edit_preview`, `edit_commit`, `edit_reject` | The same as a proposal |
| `clip_split`, `clip_trim`, `clip_move` | One operation each, for small edits |
| `caption_add`, `audio_gain`, `audio_duck` | One operation each |
| `annotation_add`, `annotation_resolve` | Notes |
| `sequence_assemble` | A new sequence from approved or newest takes |
| `undo`, `redo` | Own changes |

| Pictures from code | |
| --- | --- |
| `scene_help` | The guide below, with examples and the list of Three.js addons |
| `scene_write`, `scene_look` | Write the code, look at a few moments with console output and errors |
| `scene_render`, `scene_status`, `scene_cancel` | Make a film of it and put it on the timeline |
| `frames_import` | A film from a folder of numbered pictures |
| `previz_export` | A rough shot packed for an AI video generator |

| Files and output | |
| --- | --- |
| `media_import` | Files or folders the person allowed |
| `media_relink`, `media_find_missing`, `media_collect` | Moved files, and copies for another computer |
| `transcript_import` | JSON with word times, SRT or WebVTT |
| `caption_import`, `caption_export` | SRT and WebVTT |
| `render_range` | Small draft of a stretch |
| `export_plan` | Size, frames, expected bytes and free space, without starting anything |
| `export_start`, `export_cancel` | Films in the `exports` folder. Several queue up |
| `film_compress` | A film that fits a size limit, for mail or an upload |
| `export_status` | How far exports are. `wait` takes seconds, up to 30, and without an `id` waits for all of them. `earlier` lists the last ones that ended before this session, also those that failed |
| `frame_save` | One frame at full size as PNG |
| `show` | Moves the person's window to a time, a range, clips or a note, and can start playback |

Long lists come in pages with a `cursor`.

## Watching a film

`preview_frame` with `{"every": "1s"}` returns a sheet with up to 20 pictures, each under its time in seconds and frames. `next` in the answer is the `start` of the
following sheet, so 45 seconds take three calls. `count` puts up to 48 pictures on a sheet, `{"start": "9s", "end": "11s", "every": "3f"}` looks closely at a movement.
With `file` the same works for a finished export, an asset or another file the assistant may read.

## A film that fits

`film_compress` makes a film as large as a limit allows and no larger. It keeps the resolution, the frame rate and the codec.

```json
{ "file": "Holiday.mp4", "maxMb": 25 }
```

Without `file` it takes the current cut straight from its sources, which looks better than a copy of a finished export. In place of `maxMb`, `for` names where
the film goes. The figures come from the services' own pages, read in December 2026:

| `for` | Limit |
| --- | --- |
| `mail` | 14 MB. Mailboxes that take 20 MB count the message, and a file grows by a third inside it |
| `gmail` | 24 MB |
| `whatsapp` | 16 MB |
| `discord` | 20 MB |
| `x` | 512 MB, 140 s |
| `instagram` | 300 MB, 15 min |
| `tiktok` | 4000 MB, 10 min |
| `facebook` | 4000 MB |

Subscriptions raise some of them, and services change them without notice. `maxMb` always wins. A film that is too long for the place comes back with a warning.

The encoder looks at the film twice and gives the bits to the pictures that need them. Then the engine compares twelve frames with the original:

```json
{ "bytes": 14628000, "takes": 1, "likeness": { "ssim": 0.975, "shapes": 0.991, "worst": 0.957, "worstAt": "9.375s", "verdict": "small losses, in fine detail and fast movement" } }
```

`ssim` is 1 for the same picture. From 0.98 on a film looks like its original, below 0.9 the losses disturb. Grainy footage scores low although it looks fine, because no small
file keeps the grain. `shapes` measures the same at a quarter of the size, where grain averages out, and `verdict` takes both into account. `codec: "hevc"` keeps more in the same size, a lower
`resolution` looks cleaner when there is very little room. If a film cannot get that small, the error `does_not_fit` tells the smallest size. A finished file that
fits already comes back as `"state": "fits"`, without a copy. `export_plan` takes the same `maxMb`, `for` and `file` and answers before anything is made.

## Scenes from code

An assistant can draw a shot itself and mix it with footage. The code lies in `scenes/NAME` inside the project, the film in `media/generated/scenes`.

```json
{
  "scene": "title",
  "files": {
    "scene.js": "import * as THREE from 'three'\nexport default ({ canvas, width, height }) => { /* build once */ return t => { /* draw the moment t */ } }"
  }
}
```

`scene_look` with `"at": ["0s", "1.5s", "3s"]` returns three moments as one picture together with errors and console output.
`scene_render` with a size, a frame rate up to 120 fps, a length and `"place"` makes the film and puts it on the timeline.
Rendering a changed scene again replaces the film in every place where it is used.

| Way | For |
| --- | --- |
| `scene.js` | Three.js 0.188.0 (included, with its addons), WebGL, 2D canvas |
| `index.html` | Titles, charts and motion graphics in HTML, CSS and SVG |
| `takefoundry frames` | Raw pictures from a program in any language through a pipe: C++, Rust, Python, a game engine |
| `frames_import` | Numbered PNG or JPEG files of a 3D program |

Scenes run in a second process, in the web view of the operating system, without a network. The clock of the page follows the film, so every frame is
the same each time. `await footage('a3')` gives a scene the frames of a film in the project. A scene with a transparent background can lie over footage.
`<video>` elements and WebGPU do not work in scenes.

### Rough shots for AI video generators

A generator follows a rough 3D version of a shot better than a paragraph of text: the reference carries the places, the path of the camera and the timing.

1. The assistant builds the shot from plain shapes. The built-in module `previz` has the blocks: boxes, poles, rounded skins, people, cars, trees, lamps, daylight and
   `take`, which moves the camera along a list of keys. `scene_help` prints a complete example of 30 lines.
2. The person leaves a note on a frame. Most notes mean one changed camera key. `scene_render` draws the film again and replaces it on the timeline.
3. `previz_export` writes a folder into `exports`: a reference clip, the first and the last frame, the path of the camera as JSON and a description. The description
   tells the path in parts, with times, wherever the camera turns back, takes a detour or changes its pace. A warning comes when the shot is shorter than 2 or longer
   than 15 seconds, the usual limits of generators. Nothing is sent anywhere.
4. The generated film comes back through `media_import`. `clip.swap` puts it in the place of the rough one. Movement, transitions, sound and notes stay.

```js
import { take } from 'previz'
import { film } from './film.js'                      // the street, the car, the man, and where they are on every frame

const path = {
  fps: 24, fov: 45,
  ride: [[0, [0, 0]], [72, [0, 0]], [144, [0, -30]]], // what the camera rides along with
  keys: [                                             // [frame, [right, up, back, turn, tilt, roll]], metres and degrees
    [0, [3, 1.6, 6, 25, -4, 0]],
    [36, [4, 1.3, 1, 80, -5, 2]],
    [72, [3, 1, -4.5, 145, -2, 3]],
    [144, [0, 2.2, -7, 180, -9, 0]],
  ],
}
export default (stage) => take(stage, { ...film(), path })
```

The path runs through all keys as one curve without a stop. Keys count from the thing the camera rides along with, so a car can take another route without a change
to the camera.

Flights and chases use a few more fields of `path`:

| Field | Meaning |
| --- | --- |
| `aim` | `[[frame, [right, up, back]], …]`, points to look at, in place of turn, tilt and roll |
| `lens` | `[[frame, [roll, fov]], …]`, together with `aim` |
| `mount` | `[[frame, 0 to 1], …]`, how firmly the camera sits on the object given to `take` as `on`. At 1 it tilts and shakes with it, as in a cockpit |
| `ride` | Also takes `[x, y, z]` for things that fly |
| `near`, `far` | How close and how far the camera sees, in metres |

## Operations

`edit_help` returns this list, and complete descriptions for `{"types": ["clip.trim"]}`. A `?` marks optional fields.

```text
clip.insert(assetId, trackId?, start?, sourceIn?, duration?, audio?, audioTrackId?, mode?:place|overwrite|insert)
text.add(text, start, duration, trackId?, style?:TextStyle)
clip.split(clipId, at)
clip.trim(clipId, start?, end?, ripple?:none|tracks|all)
clip.move(clipIds, start?, by?, trackId?, overwrite?)
clip.delete(clipIds, ripple?:none|tracks|all, unlinked?)
clip.set(clipIds, transform?:Transform, crop?:Crop, opacity?, gainDb?, fadeIn?, fadeOut?, pan?, look?:Look, mask?:Mask, key?:ChromaKey, blend?:normal|multiply|screen|
    overlay|add|darken|lighten|softLight|difference, motionBlur?, text?, style?:TextStyle, solid?:Solid)
clip.keys(clipId, property:x|y|scale|rotation|tiltX|tiltY|opacity|cropLeft|cropTop|cropRight|cropBottom|maskX|maskY|maskW|maskH|exposure|contrast|highlights|shadows|
    temperature|tint|saturation|hue|blur|sharpen|glow|vignette|grain|aberration|pixelate|radius|shadow|reveal|gainDb|pan, keys?:[KeyArg], replace?)
clip.animate(clipIds, preset:zoomOut|popIn|popOut|slideOut|spinIn|blurIn|blurOut|zoomIn|pan|focus|kenBurns|orbit|shake|pulse|slideIn|typewriter, start?, duration?,
     amount?, direction?:left|right|up|down, region?:Region, hold?, ease?:Ease)
clip.transition(clipId, duration, kind?:dissolve|spin|pixelate|dip|wipe|slide|push|iris|zoom|whip|blur|flash|glitch, direction?:left|right|up|down, color?, ease?:Ease)
clip.speed(clipId, speed?, duration?, reverse?, ripple?:none|tracks|all)
clip.freeze(clipId, at, duration)
clip.paste(from, clipIds, what?:[transform|crop|look|mask|key|blend|opacity|motion|motionBlur|fades|sound|style])
solid.add(start, duration, trackId?, solid?:Solid)
camera.add(start, duration, trackId?)
clip.link(clipIds, linked)
clip.take(clipId, take, wholeTake?)
clip.swap(clipId, assetId, sourceIn?, whole?)
range.delete(start, end, trackIds?, ripple?:none|tracks|all)
gap.insert(at, duration)
caption.add(start, end, text)
caption.update(id, start?, end?, text?)
caption.delete(ids)
caption.generate(start?, end?, maxChars?)
caption.style(style:TextStyle)
track.add(kind:video|audio, name?)
track.set(trackId, name?, gainDb?, muted?, solo?, hidden?, locked?)
track.delete(trackId)
audio.duck(trackId, by, amountDb, thresholdDb?, attack?, release?)
sequence.add(name, width, height, rate?:Rate, copyOf?, fill?)
sequence.set(sequenceId, name?, width?, height?, rate?:Rate)
sequence.activate(sequenceId)
sequence.delete(sequenceId)
project.rename(title)
asset.delete(assetId)
annotation.add(text, at?, start?, end?, region?:Region, clipId?)
annotation.update(id, text)
annotation.resolve(id, note?)
annotation.reopen(id)
annotation.relink(id, at, clipId?)
annotation.delete(id)

ChromaKey: color?, tolerance?, softness?, spill?
Crop: left?, top?, right?, bottom?
Ease: linear|inOut|elastic|bounce|hold|in|out|back or [x1, y1, x2, y2]
KeyArg: at, value, ease?:Ease
Look: exposure?, contrast?, highlights?, shadows?, temperature?, tint?, saturation?, hue?, blur?, sharpen?, glow?, vignette?, grain?, aberration?, pixelate?, radius?,
     shadow?
Mask: shape?:none|rectangle|ellipse, x?, y?, w?, h?, feather?, invert?
Rate: num, den
Region: x, y, w, h
Solid: color?, to?, angle?, aspect?
TextStyle: font?, size?, bold?, italic?, color?, background?, outline?, outlineWidth?, align?:left|center|right, x?, y?, maxWidth?
Transform: fit?:contain|cover, x?, y?, scale?, rotation?, tiltX?, tiltY?
```

`clip.keys` sets keyframes. `gainDb` and `pan` belong to sound clips, `reveal` is the part of a text that is visible.
`clip.animate` writes such keyframes from a preset, and they can be changed afterwards. `camera.add` adds a clip whose movement applies to everything below it.
A transition without `kind` is a dissolve. `clip.set` with `motionBlur` blurs movement the way a shutter does.

`ripple` says what happens to the space: `none` leaves a gap, `tracks` closes it on the same tracks, `all` moves everything after it, including captions and notes.

## Errors

Errors have a stable `code`, a sentence for people and sometimes `details`.

| Code | Meaning |
| --- | --- |
| `conflict` | The project changed since `expectedRevision` |
| `invalid_argument`, `not_found` | Wrong field, value or id |
| `overlap`, `source_limit`, `no_free_track`, `not_adjacent`, `track_locked` | The edit does not fit |
| `approval_required`, `not_allowed`, `not_yours` | This is up to the person |
| `media_offline`, `unreadable_media`, `decode_failed` | A source file is missing or damaged |
| `no_encoder`, `encode_failed`, `disk_full`, `verification_failed`, `file_exists` | The export did not produce a file |
| `scene_failed`, `busy` | The code of a scene threw an error or stopped answering. The project cannot be switched while a film is being made |
| `unsupported_system` | Reading and writing films is not connected on this operating system yet |
| `no_project`, `not_open`, `project_in_use` | Nothing open, or open elsewhere. The command did nothing |
| `unreachable` | The program that holds the project broke off. Look at the project before you give the command again |

## Without MCP

Every tool is also a command that prints JSON:

```sh
takefoundry project_list
takefoundry selection_get
takefoundry timeline_range '{"start":"10s","end":"40s"}' --project ~/Films/harbour
takefoundry preview_frame '{"at":"1764f"}' --image frame.jpg
```
