# Agent interfaces

Build the [current executable](first-model.md#build-the-current-cli) for MCP and JSON Lines. For multiple connections working on the same model, use the [history tool](model-history.md#use-a-shared-project-from-mcp-or-json-lines).

## MCP

In MCP and JSON Lines, `{"format":"glb"}` returns Packed bytes. Request `{"format":"glb","standard":true}` for the uncompressed copy. The same option works with a server-side GLB path. Omit it for JSON exports.

Launch `feta mcp` as a stdio server through your MCP host. Substitute the absolute path of the built executable.

```json
{"mcpServers":{"feta":{"command":"/absolute/path/to/feta","args":["mcp"]}}}
```

Each connection starts with an empty scene. Keep it open while you model. Call `schema` to discover the scene format. Use `put` for one named part or `load` for a complete scene object. `edit` applies a sparse JSON merge patch, `remove` deletes a part, and `inspect` returns measurements. `preview` returns an MCP image block for iso, front, side and top views at 64–768 pixels.

**Return the file to the caller.** Call `export` with `{"format":"glb"}` in the same session. The tool returns an embedded MCP resource with MIME type `model/gltf-binary` and the complete file bytes encoded as base64. An MCP host can decode the blob and attach the file using its own download or artifact interface. Use `{"format":"json"}` to return the editable source too. The client and server can have separate filesystems.

This Node.js example uses a connected MCP SDK `client` with a scene already loaded.

```js
import { writeFile } from "node:fs/promises";

const result = await client.callTool({ name: "export", arguments: { format: "glb" } });
if (result.isError) throw new Error(JSON.stringify(result.content));
const file = result.content.find(item => item.type === "resource" && item.resource.mimeType === "model/gltf-binary");
if (!file?.resource.blob) throw new Error("Missing GLB resource");
await writeFile("lamp.glb", Buffer.from(file.resource.blob, "base64"));
```

**Write to a shared filesystem.** Call `export` with `{"path":"lamp.glb"}` to write on the server and receive the path and byte count. Relative paths resolve from the server's working directory. Supply exactly one of `format` and `path`.

## JSON Lines

Run `feta serve` for one persistent modeling session. Send one request per line. This sequence creates a part, revises it and returns the GLB bytes.

```jsonl
{"id":1,"op":"put","args":{"part":{"name":"dome","color":"#F3AF42","shape":{"type":"ellipsoid","radii":[1,0.5,1]}}}}
{"id":2,"op":"edit","args":{"name":"dome","changes":{"shape":{"radii":[1,0.7,1]}},"ifRevision":1}}
{"id":3,"op":"inspect","args":{"name":"dome"}}
{"id":4,"op":"export","args":{"format":"glb","ifRevision":2}}
```

Check `ok` on each response. Decode `result.dataBase64` from the final response to recover the GLB in the caller. A rejected change preserves the most recent successful revision. An optional `ifRevision` rejects stale changes with a `revision_conflict` code. Edits rebuild only the affected part. A color-only edit on a part without a material reuses its geometry. GLB export serializes the cached meshes. In JSON Lines, decode `result.pngBase64` from a `preview` response to save the PNG on the client.
