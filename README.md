# CxUML

A fast, native UML editor for Windows and Linux. It opens StarUML projects (`.mdj`) directly and draws
diagrams that look like StarUML's, inside a calm, minimal editor in the same design language as Veil.

- **Native Rust**: a single binary rendered with [Slint](https://slint.dev) and Skia, no web view. Runs on old
  school laptops too: the whole diagram is drawn as a handful of batched paths, zoom and pan only move one layer
- **StarUML compatible**: open `.mdj` files, keep working, save back to `.mdj` if you need to
- **Familiar diagrams**: Arial-metric font (Liberation Sans), StarUML's compartments, arrowheads, multiplicities
  and rectilinear routing, so imported diagrams look the way you left them
- **Smooth but snappy**: spring animations on every control, animated zoom, instant drag and draw
- **Modern canvas** (Ctrl M): an optional rendering that matches the editor, with rounded cards and soft lines, light
  or dark. Exports always use classic UML
- **Claude built in**: connect Claude Code or Claude Desktop over MCP and let it build diagrams in the open window

## Diagrams

| Diagram | Elements | Relations |
| --- | --- | --- |
| Class | Class, Interface (box or lollipop), Enumeration, Data Type, Package, Note, Text | Association, Directed Association, Aggregation, Composition, Generalization, Dependency, Interface Realization, Note Link |
| Package | Package, Class, Interface | Dependency, Import, Generalization |
| Object | Object with slots, Class | Link, Dependency |
| Use Case | Actor, Use Case, Subject | Association, Include, Extend, Generalization, Dependency |
| Component | Component, Interface, Artifact, Class, Package | Dependency, Interface Realization, Association, Generalization |
| Deployment | Node, Component, Artifact | Communication Path, Dependency, Deploy |
| Activity | Initial, Final, Flow Final, Action, Object Node, Decision, Merge, Fork, Join, Swimlane | Control Flow, Object Flow |
| State Machine | Initial, State, Final State, Choice, Junction, History, Fork, Join | Transition |
| Sequence | Lifeline | Message, Async Message, Reply, Create Message |
| ER | Table, View, Enumeration | One to One, One to Many, Many to Many, identifying (crow's foot) |
| Flowchart | Terminator, Process, Decision, Input / Output, Document, Predefined Process, Connector | Flow |

Every diagram also has Notes, Text and Note Links.

## Editing

- Pick a tool in the floating toolbox, click to place or drag to size; the name is ready to type right away
- Drag from one element to another with a relation tool to connect them
- Double-click a name, an attribute, an operation or a line label to edit it in place. Members are typed the
  UML way: `-name: Type[0..*] = default {readOnly}` and `+draw(g: Graphics, scale: int = 1): void`
- Drag line segments to reroute rectilinear lines, drag the dots to move bends, double-click a dot to remove it
- Moving a package, subject, node or swimlane moves what is inside it
- The inspector edits everything: stereotype, visibility, abstract, members (static, abstract, PK/FK toggles,
  reorder), association ends (role, multiplicity, navigability, aggregation), line style, colors, font size,
  shown compartments, hidden members
- Lines are routed around classes: when a straight or rectilinear line would cross another element it takes the
  shortest path around it with as few bends as possible. Lines that share a port or run along the same track are
  spread apart, while generalizations to the same parent still merge into one tree
- Drag the inner edge of the model panel or the inspector to resize it
- Align, distribute, same size, fit to content, auto layout, reset routes
- Undo / redo for everything, copy / paste / duplicate across diagrams
- **Delete** removes from the diagram (and from the model when nothing else shows it),
  **Ctrl+Delete** always removes from the model
- The model panel lists diagrams and elements; hover a row to put an element on the current diagram

## Databases

ER diagrams model SQL tables. Columns are typed the SQL way, `email: VARCHAR(255) UNIQUE NULL DEFAULT ''`, with the
flags `PK`, `FK`, `UNIQUE`, `NULL` / `NOT NULL`, `AI` and `DEFAULT x`.

- Drawing a one-to-many or one-to-one relationship adds the foreign key column to the table at the many end, named
  `parent_id`. An identifying relationship makes that column part of the child's primary key
- A many-to-many relationship can be turned into a junction table with two identifying relationships
- **Import SQL…** (File menu) reads `CREATE TABLE`, `ALTER TABLE ... ADD FOREIGN KEY`, `CREATE INDEX` and `CREATE VIEW`
  into a new, auto-laid-out ER diagram. **Export SQL** (Export menu) and **Copy Diagram as SQL** write DDL for
  PostgreSQL, MySQL, SQLite or SQL Server

```bash
cxuml export project.cxuml schema.sql "Diagram name" mysql
cxuml import-sql schema.sql project.cxuml postgres
```

## Files and export

| | |
| --- | --- |
| Open | `.cxuml` (native) and `.mdj` (StarUML) |
| Save | `.cxuml`, or **Save as StarUML** to write `.mdj` |
| Export | PNG and JPEG (2×), SVG, PDF, all diagrams as PNG into a folder, copy diagram to clipboard |
| Mermaid | Current or all diagrams as a Markdown file with a `mermaid` block per diagram, or copy one block to the clipboard |

Exports are also available from the command line:

```bash
cxuml export project.mdj diagram.png "Diagram name"
cxuml export project.mdj diagram.pdf
cxuml export project.mdj project.cxuml
cxuml export project.cxuml diagrams.md               # every diagram as Mermaid in Markdown
cxuml export project.cxuml diagram.mmd "Diagram name"  # one diagram as plain Mermaid
```

Mermaid has no layout positions, so the renderer arranges the diagram itself. Class and object diagrams become
`classDiagram`, ER diagrams `erDiagram`, state machines `stateDiagram-v2` and sequence diagrams `sequenceDiagram`.
Activity, flowchart, use case, component, deployment and package diagrams become a `flowchart`, with packages,
nodes, subjects and swimlanes as subgraphs. SQL types that Mermaid cannot parse, such as `DECIMAL(10, 2)`, are
written as `DECIMAL(10_2)` with the original type kept in the column comment.

## Claude and other AI assistants

CxUML ships an [MCP](https://modelcontextprotocol.io) server, so Claude can read and edit your diagrams.

1. Open **File → Connect Claude / AI Assistant** and turn on **Allow AI to edit this window**
2. Copy the command for your client from the same sheet:

   ```bash
   claude mcp add cxuml -- "/path/to/cxuml" mcp
   ```

   or for Claude Desktop, add this to `claude_desktop_config.json`:

   ```json
   { "mcpServers": { "cxuml": { "command": "/path/to/cxuml", "args": ["mcp"] } } }
   ```

3. Ask Claude something like *"draw a class diagram for a library system with books, members and loans"*

While access is on, every change lands live in the window and can be undone. The connection only listens on
`127.0.0.1` and is protected by a token in your config folder. With access off, or with no window open, the
assistant works on files instead (`open_project`, then `save_project`).

Tools: `get_project`, `get_diagram`, `get_selection`, `open_diagram`, `create_diagram`, `rename_diagram`, `add_element`,
`update_element`, `add_relation`, `move_element`, `delete`, `auto_layout`, `undo`, `redo`, `export_diagram`,
`export_mermaid`, `save_project`, `open_project`, `new_project`, plus `add_columns`, `export_sql` and `import_sql` for
databases.
`add_element` takes an optional `package`, so the classes it creates show up nested in the model tree. For ER
diagrams it takes `columns` (`entity` and `db-view` kinds), and `add_relation` takes `identifying`, `on_delete`,
`on_update`, `foreign_key` and `junction`, and returns the foreign key columns it added.

## Large diagrams

`examples/cxuml-architecture.cxuml` is CxUML drawn by itself through its own MCP tools: 112 classes in
10 packages with 158 relations, 308 attributes, 286 operations and 175 enum literals, plus a package
diagram and an activity diagram. A full rebuild of the architecture diagram takes about 15 ms, about 2 ms
when nothing moved and about 8 ms while dragging its most connected class. Routes are cached and only lines
near a moved element are rerouted. A test keeps every line in it clear of the classes.

## Keyboard

| Action | Shortcut |
| --- | --- |
| Command palette (every command, tool and diagram) | Ctrl K |
| New / Open / Save / Save As | Ctrl N / Ctrl O / Ctrl S / Ctrl Shift S |
| Export PNG / Copy as image | Ctrl E / Ctrl Shift C |
| Undo / Redo | Ctrl Z / Ctrl Shift Z, Ctrl Y |
| Cut / Copy / Paste / Duplicate / Select all | Ctrl X / C / V / D / A |
| Rename | Enter, F2 |
| Add attribute / operation | Ctrl Shift A / Ctrl Shift O |
| Delete from diagram / from model | Delete / Ctrl Delete |
| Nudge | Arrows, Shift for 10 |
| Pan | Space + drag, middle mouse, wheel |
| Zoom / Actual size / Fit | Ctrl wheel, Ctrl + and Ctrl - / Ctrl 0 / Shift 1 |
| Auto layout / Grid / Panels | Ctrl L / Ctrl G / Ctrl B, Ctrl I |
| Modern canvas | Ctrl M |
| Select tool / cancel | V / Esc |

## Download

Every push to the default branch builds Windows and Linux and publishes a release automatically
(`v0.1.<build number>`), see [Releases](https://github.com/anoncx/CxUML/releases). Pushing a `v*` tag
publishes a release with exactly that version.

| Platform | Files |
| --- | --- |
| Windows | `CxUML_*_x64-setup.exe` installer, or `CxUML-*-windows-x64-portable.exe` |
| Linux | `.AppImage`, `.deb`, or `CxUML-*-linux-x64.tar.gz` |

## Build

```bash
cargo run --release
cargo test
cargo install cargo-packager
cargo packager --release
```

Linux needs `libfontconfig1-dev libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev` to build and
`libxkbcommon-x11-0` at runtime. Windows needs the MSVC toolchain. CI (`.github/workflows/build.yml`) lints,
tests and packages on every push and pull request.

## Layout

```
ui/                  Slint UI
  theme.slint        colors (light / dark / system), fonts
  components.slint   buttons, toggles, segmented control, inputs, menus, swatches
  canvas.slint       diagram surface, selection, handles, inline editor
  toolbox.slint      explorer.slint  inspector.slint  palette.slint  welcome.slint  connect.slint
  app.slint          window
src/
  model/             project, elements, diagrams, views, UML text parsing
  render/            font metrics, paths, node shapes, edge routing, obstacle router, batching, classic / modern looks
  editor/            selection, tools, dragging, undo, clipboard, align, auto layout
  io/                .cxuml and StarUML .mdj import / export
  export/            SVG, PNG / JPEG, PDF, Mermaid
  ai/                MCP server, tool definitions, local bridge to the running window
  app/               UI binding, commands, settings
examples/            large sample project used by the tests
```

Fonts: Geist, Geist Mono and Doto (SIL OFL) for the editor, Liberation Sans (SIL OFL) for diagrams.
