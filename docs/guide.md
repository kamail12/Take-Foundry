# Take Foundry studio guide

[Install](../README.md#run-it-yourself) · [Connect an agent](../README.md#connect-your-agent) · [MCP tools](#mcp-tools) · [Sound](#sound) · [Verify the build](#verify-the-build)

## Read the timeline

The sample opens on the wave shot. Each shot has its own take numbers. *Wave impact* can be on v5 while *Approach* is on v2. A **cut** is an ordered list of those choices. With a custom selection, the viewer can fall back to individual previews.

| Shot ID | Screen time | Latest take | Action |
| --- | --- | --- | --- |
| `approach` | 0–3 s | v2 | Follow the tug from behind |
| `wave` | 3–13 s | v5 | Sweep around the bow as the second tug joins |
| `exit` | 13–16 s | v3 | Follow both boats through the buoys |
| `pier` | 16–21 s | v2 | Rise over the harbor and settle at the dock |
| `farewell` | 21–29 s | v2 | Move in as the captains walk ashore |

The clock reads `mm:ss:ff`. At 24 fps, `00:05:06` is 5.25 seconds into the film. The wave starts at 3 seconds, so the corresponding local frame is 54. Frame numbering starts at zero.

**M** pins a note to the displayed frame. Click a saved note or marker to open its take. A numbered marker groups several notes. **Save changes** edits the text while keeping the original frame and version. The template initially shows **All**. **Current version** follows each selected take. A note beyond the end of a shorter take remains in the history.

## MCP tools

Examples below are tool arguments. Read returned IDs and version numbers before making subsequent calls. The tools share the same local queue as the UI.

| Tool | Example arguments | Result |
| --- | --- | --- |
| `list_shots` | `{"notes":"current"}` | Latest-take feedback, plan, versions, jobs, mix and approvals. Use `{}` for all notes. |
| `update_shot` | `{"shotId":"wave","roll":18,"reason":"Keep the cabin above the spray"}` | A new unapproved take derived from the latest version |
| `queue_preview` | `{"shotId":"wave","version":6}` | One preview job. Use `{}` to assemble the latest takes once each has a preview. |
| `get_render_status` | `{"jobId":"j16"}` | Status, progress, selection, files and any error |
| `get_review_frames` | `{"shotId":"wave","version":6}` | Five JPEGs and local frame indices after rendering |
| `show_in_studio` | `{"shotId":"wave","localFrame":54,"notes":"all"}` | Pauses connected views on a frame. Optional `version` and `panel`. |
| `cancel_render` | `{"jobId":"j16"}` | Stops a queued or running job |
| `get_audio` | `{}` | Source IDs, voices, mix and most recent full-length tracks |
| `update_audio` | `{"music":{"volume":0.3},"render":true}` | Changes just the requested channels and optionally queues a remix |
| `queue_export` | `{}` | Renders the human-selected cut with the current audio mix |

**A typical revision** starts with `list_shots`. Match the note by ID, `shotId` and `version`. Use `localFrame` for the change. The stored global time describes the cut when the note was written. It can shift after an earlier shot changes length.

Call `update_shot` once, then use its `number` in `queue_preview`. Poll `get_render_status` with the job's `id` until `done`, `failed` or `cancelled`. Check the five review frames. For a rough cut, call `queue_preview({})` and monitor that separate job. Compare the returned `selection` with the previous cut. The queue lists downloadable files under `.studio/media/`.

Omitting a take number selects the latest version. Requesting the same completed preview reuses its job. A new version leaves any earlier export choice in place. Only a person in the editor can select a take for export. Choose one per shot, then use **Export → Export MP4** or `queue_export`.

## Camera and scene code

- `duration` accepts 1–20 whole seconds per shot. `camera: "continuous"` follows a shared route. It preserves the camera position and velocity at shot boundaries while adapting the middle of the move. Very short shots travel faster.
- `roll` accepts 0–38 degrees. `wave` is a height multiplier from 0.2 to 1.6. `camera: "cut"` enables separate framing with `zoom` from 0.75 to 1.3. That mode also supports `escort` on the wave shot and `convoy` on wave and exit.
- For a dissolve across the whole cut, call `queue_preview({"transitionFrames":10})`. Use an even number from 0 to 24. Zero is the default for continuous travel. The dissolve stays centered on the edit and preserves the total duration.
- For a new setting, edit the scene, geometry and action in [film/](../film/). Map the shot's frame to the shared path with [timing.ts](../film/timing.ts). Update the project plan and shot controls for any new shot types. The [renderer interface](../server/renderer.ts) takes explicit frame indices, FPS and settings.
- Run `npm run scene` after a visual code change. Create a new take with a reason before previewing it. Rebuild and restart after server changes. Existing previews are preserved.

## Sound

The mixer separates `music`, `effects`, the two captains (`red`, `blue`) and optional `narration`. Each channel has `volume` from 0 to 1, `muted` and a catalog `source`. A value of 0.3 means 30%. The sample includes a full stereo mix and separate aligned WAVs. Find them in **Queue → WAV tracks**.

Use `get_audio` for valid source IDs. Pass only the channels that need editing. Live level changes affect playback immediately. For a new MP4, set `render:true` and monitor `job.id`. A mix change can reuse the existing picture. See [local WAV files](../audio/README.md) to replace a recording without speech synthesis.

For **new synthetic dialogue**, install the optional Supertonic CLI and provision the Supertonic 3 model locally first. The studio expects `supertonic` on PATH and a model in the default cache or `SUPERTONIC_CACHE_DIR`. It runs synthesis offline. The supplied lines are cached. Check the model's terms before using it. The model weights are not bundled.

```json
{
  "red": { "source": "supertonic", "voice": "M3", "lang": "en", "text": "Thanks for the crossing!" },
  "narration": { "lang": "en", "text": "The swell is building.", "start": 0.5 },
  "render": true
}
```

Voice IDs are M1–M5 and F1–F5. Speech supports `pl` and `en`, speed 0.7–2. Clear the narration text to disable synthesis. At the original eight-second farewell, the speakers start at 2.7 and 5.55 seconds. Their starts follow the animation when you retime a shot. The speech rate stays fixed, so short takes can clip a line or cause overlap.

## Start with three shots

Use a fresh checkout after installing dependencies and the headless browser. This mode is for learning the full preview workflow. It never resets an existing project.

```sh
npm run build
npm start -- --plan
```

From another terminal at the same root, run `npm run demo`. The client previews the wave, approach and exit, then assembles a ten-second draft. Review it before running `npm run demo -- revise` once. The second pass revises only the wave. After a human selects every take, `npm run demo -- export` requests the export.

To extend that starter exercise, call `update_shot({"shotId":"pier","append":true})` followed by `update_shot({"shotId":"farewell","append":true})`. Preview both before assembling. The default five-shot template already contains them.

## Verify the build

```sh
npm test
```

The suite builds both bundles and exercises Chromium, the live HTTP backend, a real MCP client, rendering, audio, queue persistence, camera joins and export. Tests use temporary workspaces. The optional speech test needs a local model and CLI.

To inspect the included cut, run the following from the root. For your own export, set `film` to the MP4 listed by its completed job.

```sh
film=demo/template/media/draft-j15.mp4
ffprobe -v error -show_entries stream=codec_name,width,height,r_frame_rate,nb_frames,duration,sample_rate,channels -of json "$film"
ffmpeg -v error -xerror -i "$film" -f null -
```

Expect 696 frames, 24 fps, 960 × 540 H.264 and 29 seconds of stereo AAC at 48 kHz. Review frames on both sides of the cuts at 3, 13, 16 and 21 seconds. Listen for wave impact, dialogue starts and the end of the last line.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| Registered server, no shots | Check the studio process, port and client permissions. Reload the tools and [retry the native call](../README.md#verify-the-connection). If it still fails, report **MCP unverified** and the blocker. |
| Port in use | Managed setup selects a free port. Check `npm run studio:status` for the URL. |
| Studio stopped | Run `npm run studio:up` and check `.studio/server.log`. Use `npm run studio:stop` to pause automatic recovery between sessions. |
| Existing MCP entry | Review the entry before replacing it. The managed launcher uses `server/managed.ts`. If you want to migrate a legacy registration, remove only that entry in your client and rerun setup. |
| Permission dialog unavailable | Use an interactive client. The setup prompt can open a fresh verification window. A CLI exit status alone is not proof of a native call. |
| Browser executable missing | Run `npx playwright install chromium --only-shell`. On Linux, install the browser's system dependencies if prompted. |
| New code, old picture | Rebuild the scene and preview a new take. Existing jobs reuse their files. |
| Export disabled | Render and select one take for every shot. A completed preview alone does not count as a selection. |
| Missing speech | Check the local model and executable, or select a local WAV source. |
| Need to move the project | Stop the server. Copy the source, `.studio/` and local audio together. Register the new MCP path. |
