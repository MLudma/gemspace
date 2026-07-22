# gemspace

My Gemini capsule. Live at gemini://i-am.love/

Two Rust binaries in one workspace:

- `wyrm`: the TLS Gemini server. Terminates TLS on port 1965, caches responses, and execs `whelp` once per request.
- `whelp`: the content engine. Holds every page. `whelp serve <url>` prints a response for wyrm to parse and serve.

## Pages

Content lives under `pages/`, one directory per page:

- `page.gmi` for static gemtext
- `page.rs` for a dynamic handler

The URL comes from the path: `pages/foo/bar/page.gmi` serves `/foo/bar`.

## Deploy

- `./push.sh` syncs the code to the box
- `./republish.sh` pushes, rebuilds whelp, and reinstalls it
- `./install.sh` does first-time setup

SSH host defaults to `pulao`; override with `WYRM_HOST`.
