# Command line and AI agents

[Documentation](README.md) · [Agent guide](agent-guide.md) · [Developer README](../README.md)

`benchup` reads and edits BenchUp `.bup` projects from a shell or an AI coding agent (Claude Code, Codex, Cursor…), without opening the app. With [`benchup bridge`](#live-editing-in-the-open-app), it also edits the project open in BenchUp, on the desktop and on the web. It reads every project format the app saves, including files with a viewport preview. Lengths are millimetres and Z is up.

## Installation

Desktop releases after 0.8.1 include the command next to the app, so [installing BenchUp](https://github.com/zerobuck3d/benchup/releases/latest) also installs `benchup`:

| System | Where the command is |
|---|---|
| macOS | `/Applications/BenchUp.app/Contents/MacOS/benchup` (under `~/Applications` if you installed BenchUp for your user only) |
| Windows | `%LocalAppData%\io.github.BenchUp3D.BenchUp\current\benchup.exe` |
| Linux | `usr/bin/benchup` inside the AppImage |

On macOS and Windows that path stays the same when the app updates, and **Settings → Agent connection** writes it into the setup snippets, so [connecting an agent to the open app](#live-editing-in-the-open-app) needs nothing else. On Windows, an update stops a `benchup` that is still running from the app's folder, such as a bridge an agent started; reconnect the agent afterwards.

The examples on this page type `benchup` on its own, which needs the command on your `PATH`:

```sh
# macOS: link the command that ships with the app
sudo mkdir -p /usr/local/bin
sudo ln -sf /Applications/BenchUp.app/Contents/MacOS/benchup /usr/local/bin/benchup

# Linux: an AppImage mounts somewhere new on every launch, so copy the command
# out of it, and repeat this after the app updates
./io.github.BenchUp3D.BenchUp-linux-x64.AppImage --appimage-extract usr/bin/benchup
install -Dm755 squashfs-root/usr/bin/benchup ~/.local/bin/benchup
rm -r squashfs-root
```

On Windows, add `%LocalAppData%\io.github.BenchUp3D.BenchUp\current` to your user `PATH` in the system's environment variable settings, then open a new terminal.

### Building from source

To use a development version, build the command from this repository with Rust 1.95 or newer:

```sh
cargo install --locked --path crates/benchup-cli   # installs `benchup` in ~/.cargo/bin
```

Make sure `~/.cargo/bin` is on your `PATH`. This copy does not update itself: run the same command again after pulling changes. It does not include the desktop app.

## Commands

```sh
benchup guide                               # conventions, workflow and woodworking recipes
benchup new shelf.bup --name "Shelf"        # create an empty project
benchup tools                               # list the tools
benchup tools create_board                  # one tool's JSON schema
benchup scene shelf.bup                     # scene summary: objects, sizes, grain, stock, joints
benchup scene shelf.bup '{"depth":0,"fields":["name","size_mm"]}'   # a filtered summary (get_scene's arguments)
benchup get shelf.bup 79                    # one entity in detail, with its faces, profiles and finish
benchup render shelf.bup --view front       # a PNG of the model: shelf.front.png (-o OUT.png, --size 1200x900)

benchup call shelf.bup create_board '{"name":"Side","origin_mm":[0,0,0],"size_mm":[18,300,900],"grain_axis":"z"}'
echo '{"ids":[79],"delta_mm":[0,0,10]}' | benchup call shelf.bup move -

benchup call shelf.bup --batch ops.jsonl    # several calls as ONE undo step, all-or-nothing
benchup call shelf.bup --batch ops.jsonl --dry-run --brief   # try it without saving, compact output
benchup call shelf.bup check_model          # overlaps without joints, joints that cannot be cut, ...
benchup call shelf.bup get_cut_list         # boards by material and size
benchup call shelf.bup get_estimate         # finishing, joinery and router time; wood by material
benchup undo shelf.bup
benchup redo shelf.bup

benchup mcp shelf.bup                       # the same tools over MCP (stdio), plus run_batch, undo and render_view

benchup open shelf.bup                      # open it in the BenchUp desktop app
benchup open shelf.bup --app target/debug/benchup-app   # or in a specific executable

benchup bridge                              # MCP (stdio) for the project open in BenchUp
benchup scene --live                        # --live: the same commands on the open project
benchup call --live create_board '{"name":"Side","origin_mm":[0,0,0],"size_mm":[18,300,900]}'
benchup call --live --batch ops.jsonl       # one undo step in BenchUp, all-or-nothing
```

A batch file has one call per line. Blank lines and lines starting with `#` are skipped:

```jsonl
{"tool": "create_board", "arguments": {"name": "Left",  "origin_mm": [0, 0, 0],    "size_mm": [18, 300, 900]}}
{"tool": "create_board", "arguments": {"name": "Right", "origin_mm": [782, 0, 0],  "size_mm": [18, 300, 900]}}
{"tool": "create_board", "arguments": {"name": "Shelf", "origin_mm": [18, 0, 400], "size_mm": [764, 300, 18]}}
```

In a batch, `"$N.field"` is a value from the result of call N (counting from 1): `"$1.created[0]"`, `"$3.joint_id"`, `"$2.face_id"`. A reference to a list of ids inside a list is spliced in, so `"ids": ["$1.created", "$2.created"]` joins both; other lists, such as a point, stay one item. Text that is not exactly a reference, such as `"$12.50 hardware"`, is kept as written, and a single call never resolves references:

```jsonl
{"tool": "create_board", "arguments": {"name": "Side",  "origin_mm": [0, 0, 0],   "size_mm": [18, 300, 900]}}
{"tool": "create_board", "arguments": {"name": "Shelf", "origin_mm": [9, 0, 400], "size_mm": [500, 300, 18]}}
{"tool": "add_joint", "arguments": {"a": "$2.created[0]", "b": "$1.created[0]", "kind": "tongue_groove"}}
```

## Behaviour

- **Output:** JSON on stdout. Exit status is `0` on success, `1` when a tool reported an error (`{"ok": false, "error", "hint"}`, file unchanged), and `2` for a usage or I/O error (message on stderr).
- **MCP:** each tool call is applied and saved on its own. `run_batch {calls, dry_run}` runs several calls as one undo step with `"$N.field"` references, like `--batch` (with `dry_run: true`, like `--dry-run`); `undo` (`redo: true`) steps through the project history; `render_view` returns an image.
- **Previews:** `benchup render` draws the model from a standard view (`iso`, `front`, `back`, `left`, `right`, `top`, `bottom`) with joints and router profiles cut, edges, and dimensions with their values, without a display or GPU. Its JSON output lists dimensions whose labels overlap and dimensions that point along the view. Over MCP, the `render_view` tool returns the same image.
- **History:** each `call` is one entry in the project history, labelled “Agent edit” (in the app's language); a batch is one entry. You can undo it in BenchUp or with `benchup undo`.
- **Atomic saves:** the file is written through a temporary file and a rename. If the file changed on disk since it was read (for example, BenchUp saved it), the command refuses to overwrite it. `benchup mcp` reads the file again before each call, so it carries on from what BenchUp saved.
- **Views and cameras:** the CLI keeps the camera of each view saved in the file, so editing a project does not move the user's views. It cannot list or change saved views yet, and `benchup render` draws the standard views (iso, front, back, left, right, top, bottom), not saved cameras; use BenchUp's [views](controls.md#views-and-cameras) and Tools → Screenshot for those.
- **Shared projects:** local copies of shared projects are refused unless you pass `--allow-shared`, because edits would diverge from the server.
- **Opening in the app:** `benchup open` hands the file to the installed desktop app (by bundle id on macOS, through the `.bup` file association on Linux and Windows). On macOS, when BenchUp is not running yet, it starts the app with the file as a launch argument. `--app <executable>`, or the `BENCHUP_APP` environment variable, starts that executable instead, which is handy for a development build. A command built from source needs the app installed separately: [download it](https://github.com/zerobuck3d/benchup/releases/latest).
- **Files and reloading:** without `--live`, the CLI edits the file, not a running BenchUp window. BenchUp versions after 0.7.1 that have the project open reload it about a second after the CLI saves, keeping the camera. If the project has unsaved changes in the app, BenchUp asks whether to keep them or reload from disk; keeping them and saving overwrites the CLI's edits. With BenchUp 0.7.1 or older, run `benchup open` again after a change to reload it, and save or discard your app edits before editing with the CLI. To edit the open project directly, use [live editing](#live-editing-in-the-open-app).

## Live editing in the open app

`benchup bridge` lets an agent edit the project open in BenchUp, on the desktop or in the browser, while you watch. There is no server: the bridge runs on your computer and listens on `127.0.0.1` only, and BenchUp connects out to it (a browser tab cannot listen on a port).

```
agent ──MCP (stdio) or benchup … --live──▶ benchup bridge (127.0.0.1:47615) ◀──WebSocket── BenchUp
```

1. In BenchUp, open **Settings → Agent connection** and turn on **Allow agent connection**. It is off by default; the setting is remembered.
2. Copy the pairing token shown there (or one of the setup snippets) and give it to the agent as `BENCHUP_AGENT_TOKEN`. In the installed app on macOS and Windows, the snippets name the `benchup` that ships with the app by its full path; elsewhere they name `benchup`, which must be on your `PATH`. The token stays on that device; **Refresh token** asks for confirmation before replacing it and disconnecting agents that use the old one.
3. Connect the agent:

   ```sh
   # MCP clients such as Claude Code
   claude mcp add benchup -e BENCHUP_AGENT_TOKEN=<token> -- benchup bridge

   # agents that run commands
   export BENCHUP_AGENT_TOKEN=<token>
   benchup scene --live
   ```

   `scene`, `get`, `call` (with `--batch` and `--dry-run`), `undo`, `redo` and `render` take `--live` instead of a file. When no bridge is running, the first `--live` command starts one in the background, which exits after 30 minutes without calls. A `benchup bridge` that finds another bridge on its port forwards MCP calls through it, and listens on the port itself once that bridge exits. `BENCHUP_BRIDGE_PORT`, or `benchup bridge --port`, changes the port; set the same port in BenchUp.

Use these commands to frame the viewport in Design, Joinery or Shaping:

```sh
benchup call --live fit_view
benchup call --live fit_selection_view
benchup call --live center_view_on_origin
```

The same tool names are available over live MCP. Call each tool on its own with no arguments. These commands leave the model, selection and undo history unchanged. `fit_selection_view` uses the designer's current selection and returns `framed: false` if it finds nothing to frame. `center_view_on_origin` keeps the current zoom and orientation.

### Purchasing catalog and costs

```sh
benchup call --live list_stock_catalog
benchup call --live set_stock_price '{"name":"Oak rail","thickness_mm":18,"width_mm":40,"length_mm":2500,"price_per_piece":5.60,"currency":"EUR"}'
benchup call --live set_finish_product '{"name":"Clear varnish","finish_type":"Varnish","container_size":0.75,"price_per_container":18,"coverage_m2_per_container":8}'
benchup call --live get_estimate
```

Pass the returned `material_id` to `set_material` and the `product_id` to a stage in `set_finish`. To link a file recipe to the catalog across rebuilds, pass that material UUID as `create_stock_material.id` and keep the finishing UUID in the recipe. The live estimate's `costs` field includes currency, quantities, and subtotals. A partial subtotal covers the entries that could be priced. File-mode estimates report price availability as false.

### Cutting plan and estimate settings

```sh
benchup call --live get_cutting_plan
benchup call --live get_cutting_plan '{"ids":[79],"placements":true}'
benchup call --live set_cutting_options '{"kerf_mm":3.2,"edge_trim_mm":5,"strategy":"rip_first","allow_rotation":false}'
benchup call --live get_estimate_settings
benchup call --live set_estimate_settings '{"pricing":{"hourly_rate":45,"markup_percent":20,"vat_percent":21,"rounding":5}}'
benchup call --live set_estimate_settings '{"joinery_minutes":{"mortise_tenon":25},"cutting":{"sheet_goods":{"minutes_per_part":2,"supplies_per_part":0.5}},"quote":{"client":"Ana Ruiz","reference":"Q-17","validity":"30 days"}}'
benchup call --live get_estimate
```

`get_cutting_plan` returns what the Cut list stage shows: the marked parts of each material, the stock pieces to buy, waste and cost, and with `placements` the position of every piece on its stock piece. `set_cutting_options` changes the stage's layout options. `get_estimate_settings` and `set_estimate_settings` read and change the Estimate stage's pricing, time allowances, supplies and quote details; only the values you pass change, and `"hourly_rate": null` clears the labour rate. With these settings, a live `get_estimate` without `ids` adds `breakdown`, the stage's report with operations, waste and the cost, net and gross totals.

The cutting options, pricing, allowances and supplies are saved in BenchUp's device settings, so they apply to every project and survive a restart. The quote texts are saved in the open project. None of them is part of project undo, and a dry run or a failed batch leaves them as they were. These tools are live only because BenchUp computes the layout and the breakdown with those settings; in a file, `get_cut_list` and `get_estimate` report sizes and default allowances.

### Drawings and plan

```sh
benchup call --live get_drawings
benchup call --live add_drawing_sheet '{"kind":"all_missing"}'
benchup call --live add_drawing_sheet '{"kind":"part","id":79}'
benchup call --live set_drawing_sheet '{"sheet":3,"title":"Shelves","views":["front","top"],"scale":5,"shaping":false}'
benchup call --live remove_drawing_sheet '{"sheet":2}'
benchup call --live set_drawing_options '{"paper":"a4","orientation":"portrait","units":"inches","length_format":"fractional","designer":"Ana Ruiz","revision":"B"}'
benchup call --live get_plan
benchup call --live set_plan_options '{"plan_with":"shop_tools","tools":{"track_saw":true,"clamps":true},"current_step":"cut"}'
benchup call --live set_plan_progress '{"step":"cut","done":true}'
```

`get_drawings` returns the Drawings stage's sheet set: every sheet with its number, kind (`assembly`, `exploded`, `part` or `joint`), title, views, scale and page in the PDF, the title block, the paper options, and in `missing` the sheets that could still be added. Sheets are numbered as the stage's Sheets list shows them. `add_drawing_sheet` follows the stage's Add menu: a set has one assembly sheet and one exploded view, identical parts share one part sheet titled with their cut-list mark, and `all_missing` adds everything that is missing. `set_drawing_sheet` changes one sheet and `remove_drawing_sheet` removes it, which renumbers the sheets after it. `set_drawing_options` changes the paper, orientation, units and part indicators, the sheet shown in the app, and the title block's designer, client and revision.

`get_plan` returns the Plan stage's workshop sequence: the steps that apply to the project (`stock`, `cut`, `rout`, `join`, `assemble`, `finish`), each with its instruction, the tools it needs, its lines as the stage and its PDF show them, and whether it is done, together with the hands-on and waiting time and the workshop's tools. `set_plan_options` chooses between planning with the workshop's own tools and with ideal tools, marks tools as available and selects the step shown in the app. `set_plan_progress` marks a step done or not done.

The paper options and the workshop's tools are saved in BenchUp's device settings. The drawing sheets and the title block are saved in the open project, outside its undo history, as when the designer edits them in the Drawings stage; a removed sheet can be added again, but its own settings are lost. Plan progress is the exception: it is a project edit, so `set_plan_progress` adds one undo step and `benchup tools` lists it with `changes_model`. A dry run or a failed batch leaves all of it as it was, and a view-only shared project keeps its sheets, title block and progress. Exporting the drawings, the plan or the labels as a PDF is done in the app.

For **Codex CLI**, also connect its turn-completion notification to BenchUp.
This clears the robot and activity text when Codex replies, even if the model
omits `agent_activity {"phase":"finished"}`. With Node 22+ and Python 3.11+:

```sh
mkdir -p ~/.codex/hooks
cp scripts/codex_benchup_notify.mjs ~/.codex/hooks/benchup-notify.mjs
```

Add this top-level setting to `~/.codex/config.toml` (use the actual absolute
path, or the equivalent path under `CODEX_HOME`), then restart Codex CLI:

```toml
notify = ["node", "/absolute/path/to/.codex/hooks/benchup-notify.mjs"]
```

Preserve or chain an existing `notify` handler instead of replacing it. The
hook reads the token and port from the existing BenchUp MCP configuration;
no token belongs in the notification command. It only sends activity-completion
reports to an already running bridge, and does not open an app or edit a model.
Calls from clients that do not declare a task show a short activity indicator;
declared tasks stay visible between calls until completion.

How it behaves:

- **Undo:** each changing call is one step in BenchUp's history, labelled `Agent: <tool>`; a batch (`--batch` or MCP `run_batch`) is one step. The designer can undo it as usual, and `benchup undo --live` steps through the same history. Catalog, cutting, estimate, drawing and plan options are not project edits, so they add no step, and neither do the drawing sheets; `set_plan_progress` adds one.
- **One BenchUp at a time:** the bridge serves the first BenchUp window or tab that connects. Another one with the same token is refused (its Agent connection shows the reason and keeps retrying) until the first closes or turns the connection off.
- **Who is in control:** reading calls always run, even while changes queued before them wait, and BenchUp answers calls while its window is minimized or its tab is in the background. A changing call, or one that changes the selection or the settings, runs at once unless the designer is in the middle of an operation (drawing, pushing, typing a value…) or has taken control. Then BenchUp asks them to **Grant access**, which cancels their operation and lets the agent continue, or **Deny access**, which refuses the waiting changes with an error the agent can read. While the agent is editing, the status bar shows **Take control**: after that, its changes wait for a grant until the designer chooses **Let the agent edit**.
- **Shared projects:** the agent is treated like the designer. View-only projects stay read-only, edits need the same edit lease, and its steps are attributed to the designer. An edit made while the server is still confirming a new selection waits for the confirmation instead of failing.
- **Scope and selection:** every call starts in the scope the designer is in, so put `enter_object` and the calls that need it in one batch. The agent sees the designer's selection (`get_selection`), so the designer can say "change this".
- **Project switches:** every result names the open project. A call that was waiting when another project was opened is refused, so the agent can look again with `get_scene`. A collaborator's new revision of the same shared project does not refuse waiting calls.
- **Timeouts and size:** a call waits up to 15 seconds for BenchUp to connect and up to 120 seconds for its answer, then fails with a hint. A call larger than 16 MB is refused by the bridge; split it into smaller batches. An answer larger than 32 MB comes back as an error (with `applied: true` when the call still changed the model); filter `get_scene` or render a smaller view.
- **Security:** only programs that know the token can use the bridge, and the token is never sent: both sides prove they know it with a challenge-response (HMAC-SHA256 over fresh nonces). Browsers must come from the published web app (`https://zerobuck3d.github.io`, which redirects to `https://benchup.io`) or a local development server (`--allow-origin` adds another), so other web pages cannot reach it. Pass the token in the environment, never as a command-line argument, which other users on the computer can see.
- **Web browsers:** Chrome and Safari may ask whether the site may connect to devices on your local network the first time BenchUp connects to the bridge; allow it.

## Using it from an agent

Agents should read `benchup guide` first (over MCP, the `get_guide` tool); it is the [agent guide](agent-guide.md). It explains the conventions (the front faces -Y), which board is `a` in a joint, the batch workflow, woodworking recipes and current limitations.

To make Claude Code reach for the CLI on its own, install the skill:

```sh
cp -r crates/benchup-cli/skill/benchup ~/.claude/skills/
```

With Claude Code, either let it call the CLI directly ("use `benchup` to add a shelf to shelf.bup"), or register the MCP server:

```sh
claude mcp add benchup -- benchup mcp /path/to/shelf.bup
```

To work on the project open in BenchUp instead, register the bridge with the token from Settings → Agent connection (see [Live editing](#live-editing-in-the-open-app)):

```sh
claude mcp add benchup -e BENCHUP_AGENT_TOKEN=<token> -- benchup bridge
```
