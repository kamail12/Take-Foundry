<p align="center">
  <img src="client/assets/take-foundry.png" width="82" height="82" alt="">
</p>

<h1 align="center">Take Foundry</h1>

<p align="center">
  Direct a short film one take at a time.<br>
  <a href="#set-up-with-an-agent">Agent setup</a> ·
  <a href="#run-it-yourself">Quick start</a> ·
  <a href="#connect-your-agent">Connect your agent</a> ·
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

Paste this into your agent in the folder where you want the checkout. It needs permission to run local commands. The same prompt works with a native MCP client or a terminal. The checkout includes roughly 185 MiB of example media.

```text
Set up Take Foundry locally for the agent I am using right now.
Clone https://github.com/kamail12/Take-Foundry.git or reuse the matching
checkout. Preserve local changes. Read the README in the repository root.
Check Git, Node.js 24, npm, FFmpeg with libx264 and AAC, and ffprobe.
Ask before installing missing system tools. Run npm ci, then
npx playwright install chromium --only-shell and npm run build.
Start npm start in a separate process unless this checkout is already running.
Verify http://127.0.0.1:4317/api/state. If another project owns that port,
choose an unused local port and use the same STUDIO_PORT for both processes.

Run node scripts/agent.ts config from this checkout. If your client supports
local MCP over stdio, register take_foundry using its own supported settings
or CLI and the generated command, args and env. Follow the relevant README
section. Prefer project scope when supported. Reuse an identical entry.
Preserve unrelated settings and ask before replacing a conflicting entry.
If you cannot register tools here, use node scripts/agent.ts call list_shots
directly. Do not install a different agent.

Verify by calling list_shots with the connected tool or the terminal command.
Report which route worked, the film title, shot count, note count and editor
URL. If a reload or permission is needed, tell me the exact remaining step.
Leave the project intact. Do not approve takes, upload files or push changes.
```

## Run it yourself

Use **Node.js 24** with npm, Git, FFmpeg with libx264 and AAC, and ffprobe on your PATH. Use a recent browser with H.264 and AAC playback. You can use the editor on its own.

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

## Connect your agent

Keep the studio running. Use a second terminal at the repository root. Choose **one** route for your client.

[Local MCP](#any-local-mcp-client) · [Terminal](#agents-with-terminal-access) · [Cursor](#cursor) · [Antigravity](#antigravity) · [Codex](#codex) · [Verify](#verify-the-connection)

### Any local MCP client

```sh
node scripts/agent.ts config
```

This prints ready-to-use JSON with absolute paths for your machine. It makes no changes. For clients with an `mcpServers` object, merge only the `take_foundry` entry into that object. If your client uses a form, TOML or a different schema, map the same values into its local server settings.

| Setting | Value |
| --- | --- |
| Name | `take_foundry` |
| Transport | `stdio` |
| Executable | The generated `command` (Node.js) |
| Arguments | The generated `args` array, with the path to `server/mcp.ts` as a single argument |
| Environment | The generated `env` object, including `STUDIO_PORT` |

Your client launches the bridge and keeps its stdin and stdout open. The editor URL serves the local app and is not an MCP endpoint. An agent limited to remote HTTP connections needs a local client or terminal to reach this studio. Keep the port private. Regenerate the settings if you move the checkout or change Node installations.

### Agents with terminal access

An agent that can run commands on the studio machine can call any [studio tool](docs/guide.md#mcp-tools) through the bundled MCP client. No registration is needed. Try these read-only commands.

```sh
node scripts/agent.ts call list_shots
node scripts/agent.ts call get_audio
node scripts/agent.ts call get_review_frames '{"shotId":"wave","version":5}'
```

Use `node scripts/agent.ts call TOOL` followed by an optional JSON object as a single argument. The quoting above is for POSIX shells. The command returns JSON and exits with a nonzero status on failure. Review frames are listed by filename inside `.studio/media/`. Native MCP clients also receive the images directly.

### Cursor

Open the repository as the workspace and run this from its root.

```sh
node scripts/agent.ts cursor
```

This creates `.cursor/mcp.json` only if it is missing. If you already have different settings, the command leaves them untouched. Run `node scripts/agent.ts config` and merge the entry as described above. Enable the server in Cursor if prompted.

### Antigravity

For the CLI, run `agy mcp list` first. If `take_foundry` is absent, register it once. These commands use the default studio port.

```sh
agy mcp add --type stdio take_foundry "$(command -v node)" "$PWD/server/mcp.ts"
agy mcp list
```

In PowerShell, use `agy mcp add --type stdio take_foundry (Get-Command node).Source (Resolve-Path .\server\mcp.ts).Path`. For the editor, open its MCP server settings and merge the entry from `node scripts/agent.ts config` into its MCP configuration. Check for an existing registration first.

### Codex

Run `codex mcp list` first. If `take_foundry` is absent, register it once.

```sh
codex mcp add take_foundry -- "$(command -v node)" "$PWD/server/mcp.ts"
codex mcp get take_foundry
```

In PowerShell, use `codex mcp add take_foundry -- (Get-Command node).Source (Resolve-Path .\server\mcp.ts).Path`. Open the checkout in a fresh session. The optional `$film-studio` skill gives Codex the same workflow described in the [agent guide](.agents/skills/film-studio/SKILL.md).

### Verify the connection

Reload your client's tools if needed. Paste this into your agent.

```text
Call take_foundry's list_shots with notes set to all. If using the terminal,
run node scripts/agent.ts call list_shots. Summarize the history of the wave
shot and tell me which takes have feedback. Do not change the project.
```

The included project has **5 shots, 14 takes and 4 notes**. Two notes share one frame. A successful tool call confirms the connection. The terminal route verifies the local bridge independently of your client's registration.

## Make your first revision

1. **Explore a note.** On the timeline, click the marker labeled **2**. Choose a note to open the take it refers to. Cancel editing, then select **v5** of *Wave impact* to return to the latest take.
2. **Leave feedback.** Pause, press **M**, type a concrete change and save. Notes are tied to the exact take and local frame. **All** includes history. **Current version** follows the selected takes.
3. **Request another take.** Paste the instruction below into your agent. The original take remains available.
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
