<p align="center">
  <img src="client/assets/take-foundry.png" width="82" height="82" alt="">
</p>

<h1 align="center">Take Foundry</h1>

<p align="center">
  Direct a short film one take at a time.<br>
  <a href="#set-up-with-an-agent">Agent setup</a> ·
  <a href="#run-it-yourself">Quick start</a> ·
  <a href="#connect-codex">Codex MCP</a> ·
  <a href="docs/guide.md">Studio guide</a>
</p>

<p align="center">
  <img src="demo/template/media/approach-v2-18.jpg" width="32%" alt="A tug heads toward two buoys at sunset">
  <img src="demo/template/media/wave-v5-60.jpg" width="32%" alt="A side wave hits the tug">
  <img src="demo/template/media/farewell-v2-144.jpg" width="32%" alt="Two captains meet on the pier">
</p>

Pause on a frame and leave a note like *“Let the second boat stay alongside us through the buoys.”* Your agent reads the shot, take and frame through MCP. It can render a new take of just that shot. Compare it with the original, then choose which take belongs in the final cut.

Take Foundry runs a local editor, a render queue and a small MCP server. The browser and the agent share one project. Scenes are written in TypeScript with Three.js. FFmpeg assembles the shots and mixes the audio.

**[Watch the 29-second film](demo/template/media/draft-j15.mp4)** · [Explore the editable project](demo/template/project.json) · [Early frame study](demo/frames.jpg) · [First 10-second cut](demo/miedzy-bojami-540p.mp4)

## Set up with an agent

Paste this into Codex in a folder where you want to keep the project. It includes the clone command. The first checkout includes roughly 185 MiB of example media.

```text
Set up Take Foundry locally. Clone https://github.com/kamail12/Take-Foundry.git
with git clone, or reuse the matching checkout without overwriting local work.
Read its README and work from the repository root. Check for Node 24, npm,
FFmpeg with libx264 and AAC, ffprobe and the Codex CLI. If a system tool is
missing, explain what you need before installing it. Run npm ci, then
npx playwright install chromium --only-shell and npm run build.
Start npm start in a separate process and verify http://127.0.0.1:4317/api/state.
Register the local stdio server as take_foundry using the README's Codex command
and absolute paths. Reuse an identical entry and ask before replacing a different one.
Verify codex mcp get take_foundry. If the tool is available, call list_shots
and report the film, shots and notes. Otherwise tell me how to reopen Codex and
verify the connection. Give me the editor URL. Leave the sample intact.
Do not approve takes, upload files, start paid services or push changes.
```

## Run it yourself

Use **Node.js 24** with npm, Git, FFmpeg with libx264 and AAC, and ffprobe on your PATH. The commands below use a POSIX shell. Use a recent browser with H.264 and AAC playback. Codex is optional for the editor.

```sh
git clone https://github.com/kamail12/Take-Foundry.git
cd Take-Foundry
npm ci
npx playwright install chromium --only-shell
npm run dev
```

Open **[127.0.0.1:4317](http://127.0.0.1:4317)**. Choose **EN** in the top bar for English. The original film, dialogue and review notes are in Polish. The interface remembers your language.

- **First run** copies the sample into `.studio/`. Play it immediately, including the two recorded dialogue tracks. No model download or API key is needed to watch it.
- **Next run** uses `npm start`. After code changes, `npm run dev` rebuilds the editor and scene before starting. Stop the process with Ctrl+C.
- **Start from a plan** in a separate fresh checkout with `npm run build` followed by `npm start -- --plan` instead of `npm run dev`. An existing project always takes precedence. [Render the three-shot exercise](docs/guide.md#start-with-three-shots).

## Connect Codex

Keep the studio running. From the repository root in another terminal, check `codex mcp list` first. If `take_foundry` is absent, register it once.

```sh
codex mcp add take_foundry -- "$(command -v node)" "$PWD/server/mcp.ts"
codex mcp get take_foundry
```

On Windows, run these two commands in PowerShell instead.

```powershell
codex mcp add take_foundry -- (Get-Command node).Source (Resolve-Path .\server\mcp.ts).Path
codex mcp get take_foundry
```

Codex launches the stdio process. The process talks to the running studio on the loopback interface. The registration stores local paths in your Codex settings. If you move the checkout, remove the old registration with `codex mcp remove take_foundry` and register again.

Open the checkout in a fresh Codex session to discover the [film-studio skill](.agents/skills/film-studio/SKILL.md) and server. Try a read-only check.

```text
Use $film-studio and the take_foundry MCP server. Call list_shots with notes
set to all. Summarize the history of the wave shot and tell me which takes
have feedback. Do not change the project.
```

The included project has **5 shots, 14 takes and 4 notes**. Two notes share one frame. A successful `codex mcp get` confirms registration. A successful `list_shots` confirms the full connection.

## Make your first revision

1. **Explore a note.** On the timeline, click the marker labeled **2**. Choose a note to open the take it refers to. Cancel editing, then select **v5** of *Wave impact* to return to the latest take.
2. **Leave feedback.** Pause, press **M**, type a concrete change and save. Notes are tied to the exact take and local frame. **All** includes history. **Current version** follows the selected takes.
3. **Request another take.** Paste the instruction below into Codex. The original take remains available.
4. **Review and select.** Pick the version you want for each shot with **Select v… for export**. A rough cut uses the latest takes. The final export uses your selections, even if a newer take exists.

```text
Read my latest note on the wave shot. Tell me the take and local frame.
Apply it to that shot only, render a preview, inspect the review frames
and build a rough cut with sound. Leave my export choices unchanged.
```

**Music, effects, two speakers and narration** have independent controls. You can remix without re-rendering the picture. The sample uses continuous camera motion. Changing a duration through MCP retimes the movement within that shot. [See the tools, audio settings and timing rules](docs/guide.md).

## Project boundaries

| Location | What lives there |
| --- | --- |
| `film/` | Scene code, animation, camera and synthesized sound |
| `server/` | Project model, queue, renderer, media assembly, HTTP and MCP |
| `client/` | React editor, timeline, mixer and review controls |
| `demo/template/` | The distributed starting project and its media |
| `.studio/` | Your working copy, private notes, renders and queue, ignored by Git |
| `audio/` | [Optional local WAV sources](audio/README.md) |

Keep the server on localhost. Use one running backend per working copy. Back up `.studio/` together with the source revision and your local recordings. A take saves its parameters and render, while Git preserves the scene code.

Rendering runs locally. MCP can return note text, filenames and review images to your agent. Its handling of that information depends on the client and model you connect. The tools accept known shot and audio IDs. Approval is reserved for the editor.

The included renderer supports code-defined scenes. Creating a different world or shot type requires editing the scene code. The built-in export is 960 × 540 at 24 fps. See [testing, troubleshooting and export verification](docs/guide.md#verify-the-build).

## License

Take Foundry code is licensed under [Apache License 2.0](LICENSE). Keep the applicable [NOTICE](NOTICE) when redistributing. Separate licenses cover the [interface font](client/assets/ibmplexsans-OFL.txt) and [display font](client/assets/barlowcondensed-OFL.txt). The optional speech model is installed separately and has its own terms.
