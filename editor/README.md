<p align="center">
  <img src="apps/desktop/src-tauri/icons/128x128@2x.png" width="82" height="82" alt="">
</p>

<h1 align="center">TakeFoundry Editor</h1>

<p align="center">
  A video editor for your computer that you and your AI assistant use together.<br>
  <a href="#build-it">Build</a> ·
  <a href="#edit-with-an-assistant">Assistants</a> ·
  <a href="docs/ARCHITECTURE.md">Architecture</a> ·
  <a href="#use-the-code">Licence</a>
</p>

![A note on one frame with a rectangle around an orange boat that a title covers](docs/images/note.jpg)

Stop on a frame, press `M`, draw a rectangle around the boat and write "The title covers the orange boat. Move it out of the way." Your assistant gets the exact frame,
clip, source time and marked area. It makes the change in the same project you have open, and you see it on the timeline. Undo works for both of you.

Films, projects and notes stay on your disk, in one folder that you choose. The editor has no account and contacts no server. Your assistant is your choice and talks to the editor through MCP.

> **Early version for macOS.** Tested on one Mac with Apple silicon. On Windows and Linux it cannot open or write films yet. The app is not signed by Apple.
> [Known limits](#known-limits)

## What works today

**Cutting.** Any number of picture and sound tracks. Split, trim, move, ripple, snap, speed from slow motion to time lapse, backwards, freeze frames. Cuts land on exact frames, also in
recordings with a variable frame rate.

**Movement and looks.** Keyframes for 35 properties with easing. A camera clip that zooms, pans and shakes everything below it. Presets for zooms, slow pushes, orbits, shake, focus on a spot and
typed titles. Thirteen transitions: dissolve, dip, wipe, slide, push, iris, zoom, whip, spin, blur, flash, glitch, pixelate. Light and colour, blur, glow, grain, vignette, masks, green screen, nine blend modes, motion blur.

**Pictures from code.** Your assistant writes a scene in Three.js, on a canvas or in HTML and CSS, looks at it, and puts the film on the timeline between your own shots. Programs in any other
language hand over their frames through a pipe. A rough 3D shot can be packed as a reference for an AI video generator, and the finished clip takes its place later.

**Text.** Titles and captions in IBM Plex Sans, SRT and WebVTT in and out.

**Sound.** Waveforms, levels and pan per clip and track, mute, solo, music that steps back while somebody speaks, a limiter on the output.

**Transcript.** Import word times from any speech tool, search the words and delete a sentence from the film by selecting it.

**Notes.** On a frame or a range, with a marked area. A note stays with its picture when you trim or move the clip, and says so clearly when that picture is no longer in the film.

**Several formats.** One project can hold a 16:9 film and copies in 9:16, 1:1, 4:5 or 21:9.

Half a minute that shows most of this, made by a script that talks to the editor the way an assistant does: [wide](docs/example/show-16x9.mp4),
[upright](docs/example/show-9x16.mp4). The [script](examples/show/make.mjs) needed 16 calls and 23 to 24 seconds, without a window or a mouse.

**Export.** 720p to 4K, any size you type, 24 to 120 frames per second. H.264 and HEVC in MP4, HEVC with transparency and ProRes 422 and 4444 in MOV, single frames as PNG.
You see the expected size before the start, and each file is read back and checked before it gets its name.

**A film that fits.** "Make this small enough for mail" is one call for your assistant. The film keeps its resolution and gets the best picture the limit allows: 89 MB became 14.6 MB with
small losses in fine detail. The assistant measures them and tells you.

**Little disk space.** An export writes the film and nothing else. No uncompressed sound, no folders of frames, no second copies of your recordings. The cache holds waveforms and small thumbnails.

**Projects of the first generation.** Import takes, reasons, approvals and notes from the Take Foundry studio in this repository. The old project is only read.

The interface is in English and Polish.

## Build it

You need Rust 1.93 or newer, Node.js 24 or newer and, on macOS, the Xcode command line tools.

```sh
cd editor
npm ci
npm run build:ui
npm run app:build   # target/release/bundle/dmg/TakeFoundry_0.1.0_aarch64.dmg
```

`npm run app` starts a development window. Films are read and written by the codecs of macOS, so there is no media program to install.

To open a downloaded unsigned build on macOS, allow it in System Settings under Privacy & Security after the first attempt.

## First film

1. Choose the folder where TakeFoundry keeps everything: projects, settings and cache. You can move it later in the settings.
2. Choose **New project**. Drop video, sound and pictures on the window and drag them to the timeline.
3. `Space` plays, `S` splits, `Q` and `W` cut away what lies before or after the playhead. `?` shows all shortcuts.
4. `⌘E` opens the export: size, shape, frame rate, format. The film goes to the `exports` folder of the project.

## Edit with an assistant

Open **Agents** in the window, copy the configuration into your MCP client and allow the folders with your footage. Then talk about what you see:
"Take out the false start in the part I marked."

![The answer of the assistant before it is applied: the title sits beside the boat, with Show current, Reject and Apply](docs/images/proposal.jpg)

An assistant reads only the part it works on. In the example it received 26 seconds of a 150-second film as 904 bytes of text instead of the whole project.
Changes arrive as one step or as a proposal that you look at first. Everything the window can do is a tool, so an assistant never clicks and never needs a picture of the window.
Five decisions stay with you, among them which folders it may read and which take is approved.
[Tools, rules and examples](docs/AGENT_TOOLS.md)

Without MCP, every tool is a command: `takefoundry timeline_range '{"start":"10s","end":"40s"}'`.

## Measured

On an Apple M1 Max, with other programs running. "Busy" means that all processor cores and the graphics chip were kept at work by something else.

| | Calm | Busy |
| --- | --- | --- |
| Export of 2 min 24 s at 1080p60 | 25 s | 57 s |
| Export of 20 s in 4K at 60 fps | 12 s | |
| Playback of a 60 fps film | 59.7 frames per second, none skipped | 59.4, 5 of 989 skipped |
| One edit by an assistant | 0.2 ms | 0.8 ms |
| See a frame anywhere in the film | 90 ms | 0.7 s |
| Memory during the 1080p export | 284 MB | 397 MB |
| Disk space besides the finished film | none | none |

Method, conditions and more numbers: [BENCHMARKS.md](docs/BENCHMARKS.md).

## Known limits

- Films open when macOS can read them: MP4, MOV and M4V. MKV and WebM do not.
- HDR recordings are converted to the brightness of ordinary screens.
- `<video>` elements and WebGPU do not work in scenes.
- Films are read and written on macOS only. Windows and Linux each need their own part for that.

## Checks

```sh
cargo test                 # engine: 156 tests, on macOS
npm test && npm run check  # interface logic and types
npm run build:ui && cargo build -p tf-cli && npm run e2e   # 26 scenarios, each in WebKit and Chromium
```

## More

- [Architecture](docs/ARCHITECTURE.md) and [project format](docs/PROJECT_FORMAT.md)
- [Third-party notices](THIRD_PARTY_NOTICES.md)

## Use the code

Take Foundry is open source under the [Apache License 2.0](../LICENSE). You may use it, change it and build products on it, also commercial ones.

When you pass on Take Foundry or something built from its code, the licence requires you to say where it came from: keep the copyright notices, add the licence, mark the files you changed
and include the text of [NOTICE](../NOTICE) in your own notices, your documentation or the "About" view of your program.
