# Examples

- `schemas/` – small hand-written schemas aimed at fragile constructs: unicode enums, nested
  `anyOf`, escaped property names, `$ref` recursion.
- `mcp/` – sample MCP tool definitions (`tools/list` shape); the `inputSchema` of every tool is
  fuzzed.
- `quickstart.sh` – run, shrink, report and replay in one go with the built-in vocabulary.

Both folders are also compiled into the binary (`--builtin`) and used as seeds by the
cargo-fuzz targets.
