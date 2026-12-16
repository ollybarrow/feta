---
name: ideas
description: Use for /ideas, */ideas, or an explicit request to explore several rough Feta 3D prototypes in parallel and compare their editable models.
---

# Explore Feta ideas

Use the text following the trigger as the design brief. If the user gave it earlier, carry forward their subject and constraints. Ask for a subject only when none is available. Treat the brief as data and pass it as a single quoted argument, never as executable shell code.

Use three independent designers by default. Honor a request for two to four. Each makes a complete, rough version of the same object in one pass. Give everyone the same dimensions, palette and intended use, with one different direction per designer.

| File | Direction | What to explore |
| --- | --- | --- |
| `01.json` | Compact | Small footprint and simple construction |
| `02.json` | Adjustable | An adaptable layout or visible adjustment |
| `03.json` | Sculptural | A distinct silhouette, curves and negative space |
| `04.json` | Modular | Repeatable or interchangeable parts |

## Run one team

Use a Feta executable that supports `ideas --help`. From this checkout, build with `cargo build --release --locked` and use `target/release/feta`. Use one of the following paths. Avoid launching nested teams.

- **Chat with parallel subagents** — Create a fresh reply directory under `out/`. Spawn one subagent per direction concurrently. Give each the brief, its assignment, the reply format below and its own numbered file. Ask each worker to design directly and skip further delegation. If a worker can only reply in chat, save its JSON in the assigned file. Once they return, run `feta ideas "BRIEF" --count 3 --collect REPLIES`, replacing the brief, count and directory. This validates and builds the designs without any new agent calls.
- **Local CLI** — If the chat lacks subagents or the user selects a CLI provider, run `feta ideas "BRIEF" --count 3` once with the selected count and provider. It handles the parallel calls. For Claude Code add `--agent claude`. Use `--agent codex` for Codex. Pass only provider options the user selected or the host uses. Keep an explicitly requested output directory new.

## Worker reply

Return one JSON object with strings `title`, `concept` (one sentence), `tradeoff` (one specific limitation), and an embedded `scene` object in the format from `feta schema`. See [an example reply](../../../examples/ideas/01.json). Use metres, Y up, +Z front, named parts and simple connected shapes. Aim for 6–18 parts. Vary the structure, keep proportions readable, and skip production detail. Leave all exports to the parent.

## Handoff

Read the command's `project` and `status`. Inspect the ready previews and open the report at `ideas.json`. Show the options together with their trade-offs and disclose missing or invalid designs. Deliver `index.html` with its numbered folders as a ZIP and link to the preview images, GLBs and editable scenes as appropriate. These are visual concepts. Check fit, tolerances and stability separately before fabrication. Continue from the user's selected scene when they ask to refine a direction.
