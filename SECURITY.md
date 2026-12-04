# Security

## Reporting

Please report a vulnerability privately: on this repository's **Security** tab, press **Report a vulnerability**. Do not open a public issue for it.

Send what you can of these: the version or commit, where the fault is (page, bench, MCP server, roll, command line), the steps that show it, and what someone could do with it.

One person maintains this project in spare time. A first reply can take some days. After that you hear whether it is confirmed, and when a fix is out. A fix goes into the newest version only. The advisory names you if you want it to.

Out of scope: an agent or person who can already read your files, and a bench you expose to the internet yourself.

## The surface

- **The page** runs in your browser and loads only its own files. It makes no other request.
- **The bench** (`scripts/bench.py`) is a small local server for development. It binds loopback or one private address you name, never every interface. A live-link post must carry the `X-SG-Link: 1` header and come from the same origin.
- **The MCP server** (`sg mcp`) speaks over stdio to the agent that started it. An agent may run only the reviewed read-only commands and take edits. It cannot change a take's sources, id or origin. While values are hidden in a page it is joined to, it can only list its commands and stop the sound. This is a working rule between our own programs, not a lock: an agent that can read your files can read the data.
- **The roll** is one HTML file with a strict Content-Security-Policy: inline only, nothing fetched, `base-uri` and `form-action` none. Take text in it is escaped so it cannot open a script.
- **Takes and source files** are data. The engine parses them into types that refuse unknown fields, and it refuses non-finite numbers.

## Known advisories

`cargo audit` reports advisories in `ruzstd` and `zip`, and unsoundness warnings in `heapless`. All of them come in through terrio and are in the native command line only: none reach the page. `ruzstd` is reached only when reading Zarr compressed with zstd, and the vulnerable `zip` (8.6.0) sits in `wbraster`'s satellite sensor-bundle reader, which terrio never calls, so Topophone opens no zip archive through it. terrio's own `zip` (9.9.0) is past every fixed version. `CONSTRAINTS.md` (exception E1) has the detail and the date for the next check.
