# Take Foundry

`editor/` holds the product: a video editor with one engine in Rust, a window and an MCP server. The other folders are its first generation, which stays as it is.

## Adding a function

- Start with the tool: one row in the table of `editor/crates/tf-engine/src/commands.rs`. The window, the command line and the MCP server share it.
- Work that takes over a second returns an id at once and reports through a status tool with `wait`.
- Test it through the tools. `editor/crates/tf-cli/tests` talks to the real MCP server, `editor/crates/tf-engine/tests` to the same table.
- Describe it in `editor/docs/AGENT_TOOLS.md`. Decisions that stay with the person are listed there under Rules.
- A new code file starts with the same three lines as its neighbours: project, copyright, licence.

## Using the editor yourself

Work through the `takefoundry` MCP server. The command line has the same tools for the case that your client cannot load it.

## Where things are

- `editor/README.md`: building and checks.
- `editor/docs/ARCHITECTURE.md`: read it before you change the engine, the renderer or the way processes share a project.
- `editor/docs/PROJECT_FORMAT.md`: read it before you change what is saved.
