# Architecture map

An interactive HLD → module → implementation map of Modcursor. It is a static page generated from
the JSON model in `model/` and the current source. It needs Node 20 or newer and no packages.

```sh
node docs/architecture-map/tools/cli.mjs build     # writes out/index.html; open it in a browser
node docs/architecture-map/tools/cli.mjs validate  # exits nonzero if the map is stale
node --test docs/architecture-map/test/*.test.mjs
```

`out/` is not committed. Rebuild after changing code or the model.

## Layout

| Path | Contents |
|---|---|
| `model/nodes-*.json` | Components at every level (`parent: null` is the system overview) |
| `model/edges.json` | Relationships |
| `model/flows.json` | Call sequences shown as sequence diagrams |
| `model/citations.json` | Every code reference, by id |
| `model/citations.lock.json` | Hash of each cited block as last reviewed (written by `accept`) |
| `model/meta.json` | Legends, review notes and the directories that must be covered |
| `tools/` | Loader, validator, report and page generator |
| `ui/` | Page template, styles, navigation logic and rendering |
| `VALIDATION.md` | Generated list of components, citations and relationships |

Line numbers are never typed by hand, and nothing architectural lives in `ui/`.

## Facts, inference and rationale

- A **fact** is `{"text": "...", "cite": "id"}` (or a list of ids). The validator rejects a fact
  without a citation.
- Anything the code does not show goes in a node's `inferred` list. The page marks it as inferred.
- **Design rationale** that code cannot show goes in `rationale`, citing the document that states it.

The validator checks that citations exist and have not changed. It cannot check that the sentence
describing them is true: that is what re-reading before `accept` is for.

## Updating after a code change

1. **See what broke.** Run `validate`. It reports missing or ambiguous anchors, changed cited code,
   source files nothing cites, and an outdated report.
2. **Inspect the source.** Start with `REPO_MAP.md`. By change:

   | Changed | Re-read | Update |
   |---|---|---|
   | `crates/modcursor-core/` | `brain.rs`, `draw.rs`, `sound.rs` | `core*` nodes |
   | Frame loop or startup | `overlay.rs`, `main.rs` | `overlay*` nodes and edges, flows |
   | CLI or socket protocol | `cli.rs`, `ipc.rs` | `cli`, `ipc*` |
   | Backends or D-Bus | `platform/`, both `extension.js` | `platform*`, `gnome-ext*`, `gnome-dbus` edge |
   | 3D renderer | `model/`, `assets/models/*/manifest.json` | `model*` |
   | Hooks, packaging, install | `share/`, `packaging/`, `install.sh` | `shell-hooks`, `packaging` |
   | Dependencies | the `Cargo.toml` files | `libraries`, `dependencies` |
   | Tests | `tests/e2e/`, `#[test]` functions | `tests` |

3. **Edit the model** (below).
4. **Accept** the citations you re-read, then refresh the report:

   ```sh
   node docs/architecture-map/tools/cli.mjs accept overlay.run linux.open
   node docs/architecture-map/tools/cli.mjs report
   node docs/architecture-map/tools/cli.mjs validate
   ```

   `accept --all` records everything. Use it only after reviewing every reported citation.
   Code that only moved needs no `accept`, just a new report.

## Adding or renaming a module

Add an object to a `model/nodes-*.json` file:

```json
{
  "id": "core.example", "name": "example", "kind": "component", "parent": "core",
  "crate": "modcursor-core", "boundary": "daemon", "platforms": ["linux"], "linuxOnly": false,
  "summary": {"text": "What it does.", "cite": "example.main"},
  "tests": []
}
```

- `kind` and `boundary` must be keys in `meta.json`; `crate` is `null` outside the Rust workspace.
- A top-level node (`"parent": null`) also needs a unique integer `col` and `row` for its position.
- Optional fact lists: `responsibility`, `scope`, `inputs`, `outputs`, `api`, `state`, `internals`,
  `execution`, `flow`, `dependencies` (each with a `name`), `failures`, `tests`, `rationale`.
- To rename what users see, change `name`. To change an `id`, also update `parent`, `edges.json`
  and `flows.json`; `validate` lists anything left behind.

## Adding evidence

Add an entry to `citations.json` and refer to its id:

```json
"example.main": {"path": "crates/modcursor/src/example.rs", "symbol": "run()", "from": "pub fn run("}
```

| Field | Meaning |
|---|---|
| `from` | Text on the first cited line. Must be unique in the file unless `after` is given |
| `after` | Unique text that precedes the wanted match, such as `impl Platform for X11Backend` |
| `to` | Text on the last cited line, when the range is not one block |
| `line` | `true` to cite only the matched line |
| `file` | `true` to cite the whole file |

Without `to`, `line` or `file`, the range is the block that opens on the matched line.

## Adding a relationship

Add to `edges.json`. `from` and `to` may be nodes at any level; the page lifts them to whatever is
visible. All of `data`, `direction`, `protocol`, `trigger` and `failure` are required facts, and
`tests` is a list of citation ids. `kind` must be a key of `edgeKinds` in `meta.json`.

```json
{"id": "a-b", "from": "a", "to": "b", "kind": "call", "label": "run",
 "data": {"text": "...", "cite": "example.main"},
 "direction": {"text": "...", "cite": "example.main"},
 "protocol": {"text": "...", "cite": "example.main"},
 "trigger": {"text": "...", "cite": "example.main"},
 "failure": {"text": "...", "cite": "example.main"},
 "tests": []}
```

## What is and is not automatic

Line ranges, snippets, staleness, coverage of new source files and the report are generated.
Components, relationships and their descriptions are written by hand. A new function inside an
already cited file is not detected.
