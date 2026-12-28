<div align="center">

# Kition Note

**A Markdown editor you can drop into your app, that people and AI agents edit together,
without ever rewriting your file.**

Live preview · Tables · Comments · Math and Mermaid · HTML and PDF export · MCP tools for agents

[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-5645d4)](LICENSE)
[![npm: @kition/sdk](https://img.shields.io/npm/v/@kition/sdk?label=%40kition%2Fsdk&color=5645d4)](https://www.npmjs.com/package/@kition/sdk)
[![KHP 202612](https://img.shields.io/badge/KHP-202612-5645d4)](https://github.com/kitharness/kitharness)
[![Engine: Rust](https://img.shields.io/badge/engine-Rust%20%2B%20WebAssembly-5645d4)](bindings/wasm)

[Use it in Kition](https://kition.ai) · [Embed it](#embed-it-in-your-app) · [Give it to your agent](#give-it-to-your-agent) · [Showcase](https://github.com/KitionAI/kition-showcase/tree/main/note) · [Developer docs](https://developer.kition.ai) · [KHP](https://github.com/kitharness/kitharness)

</div>

Most rich editors turn your Markdown into their own document and write a new file back: tables
get re-padded, line endings change, front matter moves, and every save is a noisy diff. Note
doesn't. **A note is its `.md` file, byte for byte**: Note changes only the characters an edit is
about, and leaves everything else alone.

That is what lets a person and an AI agent work on the same note. The same Rust engine draws the
editor in the browser and serves agents headless, so both see one file, and a write that rests on
something the other has since changed is refused instead of silently lost.

<img src="assets/readme/hero.png" alt="The Note editor on a launch plan: properties, a callout, a task list and a table, drawn as you read them." width="100%" />

## What it does

### Why Note

- **Your file stays yours.** Opening and saving gives back the same bytes, line endings, byte
  order mark and spacing included. Edit one table cell and `diff` finds one line changed.
- **Obsidian-flavoured Markdown.** Properties, wikilinks, callouts, tasks, tables, footnotes,
  math and Mermaid, in plain `.md` files that any other tool still reads.
- **Built for agents.** Agents edit notes through MCP tools that run the same engine and commands
  as the editor, with revision checks so neither side overwrites the other.
- **Embeds in any web page.** The editor runs in a sandboxed frame on your own origin, over your
  storage and your users. No Kition server in the loop.
- **Fast and safe.** The engine is Rust, compiled to WebAssembly and run in a Web Worker, so long
  notes never block your page.
- **Open source.** Apache-2.0, engine and editor.

### See it

<table>
<tr>
<td width="50%">
<img src="assets/readme/live-preview.png" alt="Live preview: the caret inside inline math shows its Markdown, while the display math and a Mermaid flowchart beside it stay drawn." />
<p><b>Live preview editing.</b> Read the note as it looks; the Markdown appears only where the caret is. Math is typeset, Mermaid diagrams are drawn, callouts and tasks look like themselves.</p>
</td>
<td width="50%">
<img src="assets/readme/table.png" alt="A Markdown table with its column menu open: insert, move, align and delete a column." />
<p><b>Tables you can work with.</b> Type in a cell, then insert, move, align or delete rows and columns from the table itself. Each action changes only the lines it is about.</p>
</td>
</tr>
<tr>
<td width="50%">
<img src="assets/readme/comments.png" alt="A comment thread with a reply, beside the phrase it is about, which is highlighted in the note." />
<p><b>Comments beside the file.</b> Threads anchor to the text they discuss and follow it as the note changes. They live beside the note, never inside the <code>.md</code>.</p>
</td>
<td width="50%">
<img src="assets/readme/find-outline.png" alt="Find with its match count, and the outline of the note's headings in a panel." />
<p><b>Find and outline.</b> Find and replace with a match count, an outline of the headings to jump around, and folding for long notes.</p>
</td>
</tr>
</table>

### The file stays byte for byte yours

<table>
<tr>
<td width="50%"><img src="assets/readme/byte-for-byte.png" alt="One table cell edited in the editor: 2,000 testers became 3,500 testers." /></td>
<td width="50%"><img src="assets/readme/byte-for-byte-diff.png" alt="diff -u of the opened and the saved file: one changed line, the table row, with its padding kept." /></td>
</tr>
</table>

A note is the text of its file, not a document rebuilt from a parse. Above, one cell typed in the
editor and saved: `diff` finds one line changed, with the table's padding kept. Reformatting a
whole table or list is always a separate, explicit command.

### Export: HTML, PDF and pictures

<img src="assets/readme/export-pdf.png" alt="The first page of the launch plan exported as a PDF: the paragraph, the callout, the task list and the table." width="70%" />

Export a note as a standalone HTML page, as a PDF on Letter or A4 pages, or as a picture (PNG,
JPEG, WebP, GIF, AVIF or SVG) through the host. Before a PDF is written, the dialog counts the
pages and says what they cannot draw. In a PDF today, display math and Mermaid diagrams appear as
their source.

### Made with Note

<table>
<tr>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/note/lakeside-camping-checklist"><img src="assets/readme/made-1.png" alt="A camping trip packing checklist with tasks nested under each bag and half of them ticked off." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/note/mechanics-revision-formulas"><img src="assets/readme/made-2.png" alt="A revision sheet of mechanics formulas set as display and inline math, with a worked example." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/note/parcel-tracking-api-reference"><img src="assets/readme/made-3.png" alt="Developer documentation for a small REST API, with request and response code blocks and parameter tables." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/note/sourdough-starter-guide"><img src="assets/readme/made-4.png" alt="A sourdough starter guide with wikilinks, tag chips and tip and warning callouts." /></a></td>
</tr>
</table>

Every sample is built with Note's own commands. [See all of them](https://github.com/KitionAI/kition-showcase/tree/main/note).

### Formats

| Opens | Creates | Exports |
| --- | --- | --- |
| `.md`, `.markdown` | `.md` | `.html`, `.pdf` |

## Quick start

- **In Kition**: open a `.md` or `.markdown` file; Kition shows this editor, and its agent edits
  the same file.
- **In your app**: host the kit's package and mount it with `@kition/sdk/embed`, below.
- **From an agent**: serve the headless `kition-note` executable as MCP tools, below.

### Embed it in your app

Note's editor is a static package you host yourself, mounted into your page with the Kition
SDK's [`@kition/sdk/embed`](https://www.npmjs.com/package/@kition/sdk). You keep the files and the
users; the editor reads and writes through the functions you give it.

1. Get the editor package from npm, `@kition/note` (`npm pack @kition/note`), and serve its
   `note-ui/` folder as static files on its own origin, with the headers in the
   [embed reference](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/reference/embed.md).
2. Install the SDK and mount the editor:

```sh
npm install @kition/sdk
```

```ts
import { KitionEmbed } from '@kition/sdk/embed'

const editor = await KitionEmbed.mount(document.getElementById('note')!, {
  kit: { id: 'kit.note', url: 'https://kits.example.com/note-ui/' }, // the package you host
  file: { id: 'plan-2026', name: 'Plan.md' },
  storage: {
    read: async (id) => api.read(id),                    // { bytes, version }
    write: async (id, bytes, { expectedVersion }) =>     // refuse a stale version
      api.write(id, bytes, expectedVersion),             // { version }
  },
  identity,          // optional: who is editing, and edit / comment / view per file
})
```

Every save carries the version it read, so an edit made elsewhere is never written over. Add
co-editing, comments, link handling, theming, and an agent working inside the open editor with
its changes shown for review: the [embed guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/embed.md)
covers each, and [`examples/embed-app`](https://github.com/KitionAI/kition-sdk/tree/main/examples/embed-app)
is a complete page with a file list.

### Give it to your agent

The engine also runs headless, and `kition`, the Kition SDK's command line, serves it as MCP tools
(`note_inspect`, `note_run`, `note_check`, ...) on a folder of notes, for any MCP client. Nothing
is compiled: you need neither Rust nor the Kition app. Install `kition`, then connect your agent
in the folder:

```sh
npm install -g @kition/cli        # Node.js 20 or later; gives the kition command
kition agent add claude           # or codex, cursor: registers kition's MCP server
```

Without installing it:
`claude mcp add kition -- npx -y @kition/cli mcp --workspace "$PWD"`. Without Node.js, install
`kition` with `curl -fsSL https://unpkg.com/@kition/cli/dist/install.sh | sh`
(Windows: `irm https://unpkg.com/@kition/cli/dist/install.ps1 | iex`)
and run the same `kition agent add`.

`kition` holds no kit. The first time the agent opens a `.md` file, through the `kit_inspect`
tool the server offers until Note is installed, `kition` downloads Note's headless executable
into `~/.kition/kits` and the note tools appear. `kition kit install note` downloads it ahead of
time, and `kition kit upgrade` moves it to the newest version. Claude Desktop, Cursor, Codex and
the other commands are in the SDK's
[agent guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/agent.md#connect-your-agent)
and [`kition` guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/cli.md). To run
a build of your own (working on the kit itself), see
[docs/development.md](docs/development.md#run-the-headless-kit-for-an-agent).

A real session on the sample note, abridged:

```text
> note_inspect {"path":"launch.md","preview":false}
Opened `launch.md`: 816 × 1652
{…,"details":{…,"headings":4,…,"tables":[{"columns":3,"id":"table:1","line":24,"rows":4}],
  "tasks":{"done":2,"list":[…,{"checked":false,"id":"task:3","line":19,"text":"Record the demo video"},…],"open":2},
  "words":148},…,"revision":"ajl0",…}

> note_run {"path":"launch.md","basis":"ajl0","steps":[
    {"command":"table.setCell","params":{"id":"table:1","row":1,"column":1,"text":"3,500 testers"}},
    {"command":"task.set","params":{"id":"task:3","checked":true}}]}
Ran 2 commands on `launch.md` (saved): 816 × 1652 Changes: objects 5 changed.
{…,"revision":"ajl1","saved":true}

# Meanwhile the person moves the preview to Nov 18 in their own editor.

> note_run {"path":"launch.md","basis":"ajl1","steps":[
    {"command":"table.setCell","params":{"id":"table:1","row":2,"column":2,"text":"Nov 22"}}]}
Others (outside) changed what this write acts on since your basis: `note` changed […]. Nothing was run. […]
error: {"code":"conflict",…}

> note_run {"path":"launch.md","basis":"ajl1","steps":[
    {"command":"property.set","params":{"key":"status","value":"ready"}}]}
Ran 1 commands on `launch.md` (saved): 816 × 1652 Changes: objects 2 changed.
Others changed 3 object(s) since your basis (by outside): see `others`.
```

Every write names the revision it read (`basis`). A write that rests on something another writer
has since changed is refused, and nothing is lost; a write about something else goes through.
The agent's guide is [agent/guide.md](agent/guide.md).

## Maturity

Version 0.2.2026122821 (`kit.json`, changes in [CHANGELOG.md](CHANGELOG.md)); KHP 202612, conformance level `agent-ready`.

The feature catalogue (`features.yaml`) lists every feature with its status and the cases that
prove it; known gaps are in [docs/gaps.md](docs/gaps.md).

Note is the first kit published from [Kition](https://kition.ai), together with the
[Kition Base](https://github.com/KitionPkg/kition-base) it is built on.

## Build and contribute

Build and test instructions are in [docs/development.md](docs/development.md). Read
[CONTRIBUTING.md](.github/CONTRIBUTING.md) before opening a pull request, and ask questions in
[Discussions](https://github.com/KitionAI/kition/discussions) or on [Discord](https://discord.gg/xKu4UZp3q8).

<!-- kition-family:begin (generated by kition-base from templates/community/repositories.json, its family; edit the data there, not this text) -->
## The Kition family

Kition is the open pro suite for AI: 16 kits, editors that people and AI agents use on the same files, and the products around them ([all repositories](https://github.com/KitionAI)).

| Product | What it is | Links |
| --- | --- | --- |
| Kition Desktop | The open pro suite for AI: 16 editors and an agent in one desktop app | [GitHub](https://github.com/KitionAI/kition) · [kition.ai](https://kition.ai) |
| Kition Showcase | Sample files for every kit | [GitHub](https://github.com/KitionAI/kition-showcase) · [kition.ai/showcase](https://kition.ai/showcase) |
| Kition SDK | Put Kition's editors in your product, and give the same files to your AI agent | [GitHub](https://github.com/KitionAI/kition-sdk) · [developer.kition.ai](https://developer.kition.ai) |
| `kition` command line | Install kits on demand and run them for your agent: `npx @kition/cli` | [developer.kition.ai](https://developer.kition.ai) · [Guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/cli.md) |
| Kition One | A self-hosted team workspace built on Kition's kits, with real-time co-editing; in development | [one.kition.ai](https://one.kition.ai) |
| Kit Harness Protocol (KHP) | The open protocol by which an AI agent uses a kit | [GitHub](https://github.com/kitharness/kitharness) · [kitharness.org](https://kitharness.org) |
| Kition Base | What Kition's kits are built on: the engine contract, the data model, the protocols and the editor | [GitHub](https://github.com/KitionPkg/kition-base) |
| Kition Tessera | The design system for kits | [GitHub](https://github.com/KitionAI/kition-tessera) · [tessera.kition.ai](https://tessera.kition.ai) |
| Kition Universe | A 3D map of the kits and what they make | [GitHub](https://github.com/KitionAI/kition-universe) · [universe.kition.ai](https://universe.kition.ai) |
| Kition Resources | The open fonts and the recordings of instruments the editors use | [GitHub](https://github.com/KitionAI/kition-resources) |

| Product line | Kits |
| --- | --- |
| Office | **Note** · [Table](https://github.com/KitionAI/kition-table) · [Board](https://github.com/KitionAI/kition-board) · [Doc](https://github.com/KitionAI/kition-doc) · [Sheet](https://github.com/KitionAI/kition-sheet) · [Slide](https://github.com/KitionAI/kition-slide) · [PDF](https://github.com/KitionAI/kition-pdf) · [HTML](https://github.com/KitionAI/kition-html) |
| Design | [Photo](https://github.com/KitionAI/kition-photo) · [Vector](https://github.com/KitionAI/kition-vector) · [Layout](https://github.com/KitionAI/kition-layout) · [Design](https://github.com/KitionAI/kition-design) |
| Media | [Film](https://github.com/KitionAI/kition-film) · [Motion](https://github.com/KitionAI/kition-motion) |
| Engineering | [CAD](https://github.com/KitionAI/kition-cad) · [Scene](https://github.com/KitionAI/kition-scene) |
<!-- kition-family:end -->

## License

Apache-2.0 ([LICENSE](LICENSE)). Third-party licenses and notices are listed in [NOTICE](NOTICE)
and [docs/attribution.md](docs/attribution.md).
