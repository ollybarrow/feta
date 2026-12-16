# Compare design ideas

Ask for several rough 3D versions of the same object before choosing a direction. Each designer gets the full brief and a different focus. Feta builds an editable model and a transparent preview for each successful reply.

![The same reading lamp brief produced a compact cantilever, an adjustable arm and a fixed dome. Each has its own preview, trade-off and download links.](images/ideas.png)

## In chat

Open this checkout in a host that supports project commands or skills. Include the subject, key dimensions and any constraints that every concept should share.

```text
/ideas A cordless reading lamp for a narrow bedside table in deep green, brass and ivory
```

Claude Code and Gemini CLI have project commands named `/ideas`. In Codex, invoke the [Ideas skill](../.agents/skills/ideas/SKILL.md) with `$ideas`. The [project instructions](../AGENTS.md) also recognize the literal `*/ideas` in a normal chat message. Hosts with parallel agents can delegate the concepts in the current chat, then use `--collect` to build the replies locally.

## From a terminal

Build the CLI and sign in to your chosen [agent](studio.md#choose-an-agent). The default command uses Codex and starts three separate workers. Each receives one design assignment and returns one JSON response.

```sh
cargo build --release --locked
target/release/feta ideas "A small desk stand for headphones" -o out/stands
target/release/feta ideas "A folding book rest" --agent claude --count 4 -o out/rests
```

`feta /ideas` and `feta '*/ideas'` are aliases. Quote the star in a shell. Omit `-o` for a fresh directory under `out/`. An existing output directory is never overwritten.

| Option | Effect |
| --- | --- |
| `--count 2`, `3` or `4` | Use the first two, three or four directions below. Default 3. |
| `--agent codex` or `--agent claude` | Select the provider. The default follows `FETA_AGENT`, then Codex. |
| `--model NAME` | Pass a model name to each worker. |
| `--max-seconds N` | Shared deadline for agent calls, default 180 seconds. Local builds may finish afterward. |
| `--agent-command PATH` | Run a trusted local executable for each idea. Use this in place of `--agent`. |
| `--collect DIR` | Build replies already on disk. Omit provider, model and deadline flags. |

| ID | Direction | Design question |
| --- | --- | --- |
| 01 | Compact | How small and simple could the object be? |
| 02 | Adjustable | Which feature could adapt to the user? |
| 03 | Sculptural | What changes with a different silhouette? |
| 04 | Modular | Which pieces could repeat or swap? |

## Try the lamp example offline

After building Feta, replay the [three saved agent replies](../examples/ideas/) without a login.

```sh
target/release/feta ideas "A cordless reading lamp for a narrow bedside table in deep green, brass and ivory" \
  --collect examples/ideas -o out/lamps
```

Open `out/lamps/index.html`. The three lamp concepts show the trade-offs between a compact cantilever, a folding arm and a fixed dome. Each view fits its own model. Compare dimensions in the scenes when scale matters.

Each numbered folder contains `preview.png` (512 × 512), `model.glb` (Packed) and `scene.json` (editable). Keep these folders alongside the gallery for its download links. To refine the second lamp, copy its scene to a new file, edit the named parts and rebuild.

```sh
cp out/lamps/02/scene.json out/my-lamp.json
target/release/feta inspect out/my-lamp.json
target/release/feta build out/my-lamp.json -o out/my-lamp.glb
target/release/feta render out/my-lamp.glb --4k -o out/my-lamp.png
```

These are static design drafts. Feta checks that it can build and render the geometry. Check dimensions, joint motion, stability and manufacturing constraints separately. Use [Studio](studio.md) for visual review and repair.

## Worker replies and failures

Custom executables receive one [Studio request](studio.md#choose-an-agent) on standard input with `role` set to `idea`, `access` set to `read-only` and an empty `images` array. The `task` includes the brief, two-digit ID, count, direction, guidance and scene schema. Feta starts workers in separate temporary directories. Custom executables run with your local permissions.

Write a single JSON object up to 1 MiB to standard output. Include a short `title`, one-sentence `concept`, a specific `tradeoff` and a complete version 1 `scene`. Use metres and Y up. See [the compact lamp reply](../examples/ideas/01.json). For `--collect`, use the same format in `01.json`, `02.json` and so on.

The command prints a JSON summary with the project directory. The portable `ideas.json` report lists successes and errors in assignment order. A `partial` run keeps the usable prototypes and exits successfully. If every design fails, Feta exits with an error and leaves the report and gallery for inspection. CLI worker logs and responses live under `agents/` and can be omitted when sharing the gallery.
