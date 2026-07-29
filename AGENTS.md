# SloPoMode — agent notes

## What this is

Local production **kit** (not a hosted app):

- `tools/format_prompt.py` — sectioned prompts → JSON for gen APIs
- `tools/prompt-diff-server` — Rust live prompt watcher + localhost UI

User media stays in `cache/` and `prompts/` (not committed).

## Run checks

```bash
python3 -m py_compile tools/format_prompt.py
cd tools/prompt-diff-server && cargo check
```

## Rules

- Never commit generated video/images, client names, or absolute machine paths.
- Commits: plain English subject only (no `feat:` / `fix:` prefixes).
- Prefer portable relative paths inside the kit.
- Do not vendor multi‑GB MCP trees into this repo unless explicitly requested.

## Done when

- `format_prompt.py` compiles
- `cargo check` clean for prompt-diff-server
- README still accurate after your change
