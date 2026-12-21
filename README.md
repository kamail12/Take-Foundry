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

Start in an empty folder in your signed-in interactive agent. Paste the entire block once. Allow the requested local setup and MCP permissions. If the client loads new tools only at startup, the setup can open the same CLI in another terminal with the check already filled in. The result appears there.

```text
Set up Take Foundry for this agent on this computer. Use a matching checkout
or git clone https://github.com/kamail12/Take-Foundry.git and enter it.
Preserve existing work. Check Git, Node.js 24+, npm, FFmpeg and ffprobe.
Ask before installing missing system tools. Read the README in the checkout.

Run ONE matching command from the root, requesting normal permissions for
downloads, background startup and registration in my client as needed.
Codex: npm run setup -- codex
Antigravity CLI: npm run setup -- antigravity
Cursor: npm run setup -- cursor
Other MCP clients: npm run setup -- generic and merge the generated entry
into this client's supported settings. Do not overwrite conflicting entries.
The setup command handles install, build and server startup. Do not run npm
start. Report the URL printed by npm run studio:status.

Enable and refresh take_foundry. Use this client's native list_shots tool
on take_foundry with {"notes":"all"}. If the new tool is not loaded in this
session, automatically open ONE fresh interactive verification session of
this same client. For Codex run npm run verify -- codex --window and for
Antigravity CLI run npm run verify -- antigravity --window. I authorize that
window with the prefilled read-only check. Request approvals normally.
Do not ask me to paste a second prompt. Never bypass a denied permission.

Only report "MCP verified" after native success with the live title, shot
count and note count. A new window alone means verification is pending.
If blocked, report "MCP unverified", the blocker and exact next step.
Never substitute HTTP, terminal tools or a standalone MCP client for native
verification. Only if this agent has no MCP support, run both commands below
and report "Terminal only".
npm run setup -- terminal
node scripts/agent.ts call list_shots
Keep the film unchanged. Do not approve takes, upload files or push changes.
```

The first checkout includes about 185 MiB of example media. Native CLI verification uses your current account and its usual limits. Terminal handoff supports tmux, macOS Terminal and Linux desktops with `x-terminal-emulator`. Headless sessions and clients without a supported window launcher may require opening a terminal yourself. If a client asks to trust the checkout or allow `list_shots`, review that request.

### Background studio

| Command | Effect |
| --- | --- |
| `npm run studio:status` | Print this checkout’s current URL, port and process ID |
| `npm run studio:up` | Start or resume the built studio, or reuse its existing process |
| `npm run studio:stop` | Pause the studio and prevent automatic restart until you resume it |

The setup command installs dependencies on a fresh checkout, downloads the headless browser, builds the project and starts a detached loopback server. A busy default port triggers automatic selection of a free port. Each checkout stores its runtime information in `.studio/`. Logs are in `.studio/server.log`. Run setup again to resume an interrupted registration.

The managed MCP bridge reconnects to this checkout and starts the backend if a client cleaned up its processes. This requires a working build and permission to launch local processes. It does not install a system service. Stop the studio before moving the project. After changes to dependencies or source, stop it, run `npm ci` and `npm run build`, then `npm run studio:up`.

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

The prompt handles registration. For manual setup run the appropriate command from the repository root. Existing conflicting registrations need your review. If your client supports MCP, register the server in that client and [verify it natively](#verify-the-connection). Shell commands can install and configure the server. They cannot prove that your agent can invoke it.

[Local MCP](#any-local-mcp-client) · [Cursor](#cursor) · [Antigravity](#antigravity) · [Codex](#codex) · [Verify](#verify-the-connection) · [No MCP support](#agents-without-mcp-support)

### Any local MCP client

```sh
node scripts/register.ts generic
```

This prints ready-to-use JSON with absolute paths for your machine. It makes no changes. For clients with an `mcpServers` object, merge only the `take_foundry` entry into that object. If your client uses a form, TOML or a different schema, map the same values into its local server settings.

| Setting | Value |
| --- | --- |
| Name | `take_foundry` |
| Transport | `stdio` |
| Executable | The generated `command` (Node.js) |
| Arguments | The generated `args` array, with the path to `server/managed.ts` as a single argument |
| Environment | The generated `env` object, including `STUDIO_PORT` |

Your client launches the bridge and keeps its stdin and stdout open. The editor URL serves the local app and is not an MCP endpoint. A client that supports only remote MCP cannot launch this local stdio server. Report the connection as unverified. Keep the port private. Regenerate the settings if you move the checkout or change Node installations.

### Cursor

Open the repository as the workspace and run `npm run setup -- cursor`. This creates `.cursor/mcp.json` only if missing. If the file contains other settings, merge the entry printed by `node scripts/register.ts generic`. Enable the server in Cursor if prompted.

### Antigravity

Run `npm run setup -- antigravity` with `agy` on PATH. The installer uses `agy mcp add` for the current CLI profile. Check the entry with `agy mcp list`. In the editor without the CLI, use the generic settings above.

### Codex

Run `npm run setup -- codex` with `codex` on PATH. The installer registers a stdio server in the current CLI profile. Check it with `codex mcp get take_foundry`. The optional `$film-studio` skill describes the [review workflow](.agents/skills/film-studio/SKILL.md).

### Verify the connection

If your interactive client needs a fresh session, run `npm run verify -- codex` or `npm run verify -- antigravity` in a terminal. The launcher supplies the prompt, leaving tool approval to you. Add `--window` to request a new terminal. It does not change your approval policy.

For a manual check in an existing session, use this prompt.

```text
Use your native MCP tool interface to call list_shots on take_foundry with
{"notes":"all"}. Report "MCP verified" only when this native call succeeds
for the intended project. Give the title, shot count and note count from the
response. Do not substitute shell commands, a separate client or HTTP checks.

If the tool is missing or fails, check registration, permission and port,
reload the tools and retry natively. If still blocked, report "MCP unverified"
and the exact next step. Unknown support or unavailable stdio is a blocker.

Only if this client has no MCP support, run node scripts/agent.ts call list_shots.
Report "Terminal only" on success, or the error on failure. Do not change the film.
```

The unmodified sample has **5 shots, 14 takes and 4 notes**. These numbers are a reference for checking the live response. Your own project may differ.

### Agents without MCP support

Use this fallback **only when the agent has no MCP support** and can run local commands. The bundled client exposes the [studio tools](docs/guide.md#mcp-tools) to the shell. These examples are read-only.

```sh
node scripts/agent.ts call list_shots
node scripts/agent.ts call get_audio
node scripts/agent.ts call get_review_frames '{"shotId":"wave","version":5}'
```

Use `node scripts/agent.ts call TOOL` followed by an optional JSON object as a single argument. The quoting above is for POSIX shells. The command returns JSON and exits with a nonzero status on failure. Review frames are listed by filename inside `.studio/media/`. Native MCP clients also receive the images directly.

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
