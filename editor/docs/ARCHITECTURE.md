# Architecture

One engine edits and renders. The window, the command line and assistants all send it the same commands.

```mermaid
flowchart LR
  subgraph process["takefoundry-editor (one process)"]
    ui["Interface<br/>React in the system webview"] -->|call, blob| engine
    engine["tf-engine<br/>projects, sessions, commands, jobs"] --> core["tf-core<br/>model, operations, notes, evaluation"]
    engine --> media["tf-media<br/>decode, compose, mix, export"]
    media --> core
  end
  media --> os["Codecs of the operating system<br/>and the graphics processor"]
  engine -->|only while a scene is drawn| scene["tf-scene<br/>second process, web view without a window"]
  scene --> os
  agent["Assistant"] -->|MCP over stdio| relay["takefoundry mcp<br/>passes lines on"]
  relay --> mcp["its second process<br/>works without a window"]
  shell["Terminal"] --> mcp
  mcp -->|127.0.0.1 with a token| engine
```

## Parts

| Path | Job |
| --- | --- |
| `crates/tf-core` | Project document, time, one `Op` enum with every edit, note placement, diff, validation. No input or output |
| `crates/tf-media` | Reads and writes films with the codecs of the operating system, finds exact frames, draws on the graphics processor, mixes, exports |
| `crates/tf-scene` | Draws scenes written as code, frame by frame, in a second process |
| `crates/tf-engine` | The storage folder, project folders, sessions, undo, proposals, access rules, background jobs, the command table, the loopback server |
| `crates/tf-cli` | `takefoundry`: command line and MCP server |
| `apps/desktop` | Tauri 2 window. `src-tauri/src/main.rs` forwards two commands to the engine and little else |
| `packages/editor-client` | Generated types, state store, transport. No React |
| `packages/editor-ui` | The interface as a React component. Knows nothing about Tauri |

`tf-core` is deterministic: the same document and the same batch give the same result, including new ids.

## Commands

`tf-engine/src/commands.rs` holds one table. A row has a name, a description, argument types and a function.
From it come

- `tools/list` of the MCP server and `takefoundry tools`,
- the calls of the interface,
- the check of who may run what. A row says whether agents may call it. A unit test lists the five that they may not.

Every change ends in `Op` values applied by `tf_core::ops`. `clip_split` from an assistant, the `S` key and an
`edit_batch` with `clip.split` run the same code. TypeScript types come from the same Rust types through
`npm run types`, and `node scripts/types.mjs --check` fails when they differ.

A change names the revision it was made against. If the project has moved on, it fails with `conflict` and says
what happened since. A batch applies completely or not at all.

## Time

All positions are 64-bit integers counting 1/705 600 000 of a second. One frame at 23.976, 24, 25, 29.97, 30, 50,
59.94, 60 and 120 fps and one sample at 44.1 and 48 kHz are whole numbers of ticks, so sums never drift.

Cuts and captions lie on the frame grid of their sequence. A source keeps its own rate. On import the engine reads
the timestamp of every frame into an index. To show a moment it looks up the frame that is on screen at that time,
which also makes variable frame rate recordings exact.

## Preview and export

`tf_core::eval` answers what is visible and audible at an instant, with every keyframe already worked out. `tf_media::render::Renderer` draws it.
Preview, still images for agents and export call this one function. Export passes full size, preview passes a smaller canvas. The test
`the_file_shows_exactly_what_the_preview_showed_with_sound_in_sync` compares both.

**No media program.** Nothing is installed or shipped for reading and writing films, and no helper process runs beside the editor. On macOS
`tf-media/src/os/mac.rs` calls AVFoundation, VideoToolbox and ImageIO. Everything above that file knows only the small interface in `os/mod.rs`: open a source,
give me the frame at this time, give me sound, encode this picture. A file opens when the operating system can read it. Windows and Linux each need their own `os` file, which does not exist yet.

**Decoding.** Films are decoded by the media engine of the chip into memory that the graphics processor reads directly. No copy is made
between the two. An index with the timestamp of every frame says which one is on screen, which also makes variable frame rates exact. A decoder keeps
running while somebody steps or plays, and stops after five seconds without a request.

**Drawing.** `gpu.rs` runs lists of passes written in WGSL (`shader.wgsl`): fit and tilt, crop, mask, colour key, look, blend modes, transitions, motion blur, camera.
Values are half floats, so an overexposed sky survives a look that darkens it. Titles are shaped and rasterised by the engine and uploaded as pictures, which
keeps the preview and the film identical.

**Playback.** The webview plays sound with Web Audio, and its clock drives the picture. The engine draws ahead on its own thread, up to three pictures at once on the graphics
processor, and the interface holds up to three. The audio clock moves in steps of several milliseconds, so the interface smooths it with the
clock of the page. A frame may be shown one frame late. Later than that it is skipped, so picture does not fall behind sound.
Frames travel as raw bytes through Tauri's binary response.

**Sound.** Decoded in pieces when somebody listens and never written to disk. One mixer applies clip gain, pan, fades, keyframes, track gain, ducking and a limiter,
and gives the same samples for any chunk size.

**Export.** One thread decodes and draws, a second one hands finished pictures to the hardware encoder. Up to eight are on their way at 1080p, fewer at 4K, so
memory does not grow with the length of the film. Sound is mixed along the way. The result is written under a temporary name, read back (size, frame count,
sound length) and only then renamed. Cancelling or failing leaves no file. Nothing else is written: an export needs the space of the finished film and no more.
`export_plan` compares that with the free space before the start.

**A size limit.** `fit` in `export.rs` turns the limit into a bit rate after taking off the sound and the tables of the file, and the encoder makes two passes over the film. In the second one
the same frames are drawn again where it asks for them. It lands within a few percent. A film that misses the limit is made again with a corrected rate, and one that stops getting smaller fails
with `does_not_fit`. With plenty of room it is encoded once to the finest quality. Meanwhile the encoder keeps notes in a hidden folder next to the film, up to three times the limit.
`likeness` in `film.rs` compares the result with what it was made from. A finished film goes the same way: `as_project` turns it into a project with one clip.

**When the assistant leaves.** Clients end their servers within a second or two, often by force. `takefoundry mcp` therefore only passes lines on to a second process
in a process group of its own, which holds the project. When its input ends, that process finishes exports and scenes and closes the project. If a window opens the
project meanwhile, exports go on from their snapshot. `exports/index.jsonl` tells the next session how they ended.

**A busy computer.** The threads that answer a person or an assistant run at the priority of the interface, exports one level below. When every hardware encoder is
taken, macOS refuses some of the settings by throwing an exception from its own code. `guarded` in `os/mac.rs` turns such exceptions into errors, and the encoder starts again
with settings that are accepted. The test `many_films_at_once_all_succeed` writes 24 films at the same time.

**Memory.** Pictures of the interface live in memory mapped from the system (`pixels.rs`) and go back to it when they are dropped. The usual allocator keeps such blocks.

## Scenes from code

`scene_render` starts the same program again with other arguments. That process opens a web view without a window, loads the scene from a private address
scheme and draws one frame after the other. Each picture goes from the web view straight to the encoder.

- The page has no network. Its content policy allows files of the scene folder and the bundled Three.js.
- `Date`, `performance.now`, timers, `requestAnimationFrame`, CSS animations and `Math.random` follow the film, so the same code gives the same film.
- `footage()` asks the engine for exact frames of a film in the project, with the colours it has on the timeline.
- A scene that hangs, crashes or fills the memory ends its own process. The editor reports it and keeps running.

Other programs do not need the web view. `takefoundry frames` reads raw pictures from standard input and encodes them the same way.

## Files and safety

| Rule | How |
| --- | --- |
| Source files are never changed | They are opened for reading |
| Everything in one place | Projects, settings and cache lie in the storage folder that the person chose. Outside it the program keeps one line of text with the path of that folder. The web view keeps nothing (`incognito`) |
| Agents read only what a person allowed | Project folder plus folders from "Agents". Links are resolved before the check |
| Project files grant nothing | Permissions live in the settings of the computer, not in the project |
| Agents cannot approve takes, allow folders, change the storage folder or choose an export path | The command table refuses |
| Exports do not overwrite | `file_exists` unless a person confirms |
| No shell for the interface | Two engine commands, one "show in folder" for files exported here, file dialogs. See `capabilities/main.json` |
| Nothing listens on the network | Loopback only, random port, separate tokens for person and agent, `Host` and `Origin` checked. The token file has mode 600 |
| A local program cannot exhaust the server | `tf-engine/src/http.rs` limits headers to 32 KB, bodies to 16 MB and connections to 128 |
| Media cannot smuggle in other files | Only listed file types are opened, and only as local files. References to other files inside a film are not followed |
| Code of a scene stays inside its scene | Second process, no network, only files of its folder. Paths that lead out are refused |
| No upload and no telemetry | There is no code that contacts a server |

## Using the interface elsewhere

`TakeFoundryEditor` from `@takefoundry/editor-ui` takes a transport and a small platform object for dialogs and menus. The desktop app
passes one that calls Tauri. `httpTransport` talks to `takefoundry serve`, with a bearer token on the loopback address. An Electron app can start
`takefoundry serve` as a child process and mount the same component. This path is used by all browser tests.

## Adding things

- **An edit:** a variant in `Op` with its case in `ops.rs`. Agents have it in `edit_batch` at once, types follow from `npm run types`.
- **A tool:** a row in `commands.rs`.
- **A speech model:** produce words with times and send them to `transcript_import`.
- **Another operating system:** a file next to `tf-media/src/os/mac.rs` with the same functions. `os/none.rs` shows them all.
- **A look or a transition:** a value in `tf-core/src/motion.rs` and a branch in `tf-media/src/shader.wgsl`.
