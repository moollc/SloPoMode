# SloPoMode

Local **kit** for prompt-driven image/video workflows: sectioned prompt parsing, a small **Rust** live prompt-diff server, and empty folders for *your* cache/prompts.

No production media ships in this repository. Bring your own assets.

## What's included

| Path | Role |
|------|------|
| `tools/format_prompt.py` | Parse `## Section` prompt files into JSON for gen tools (image vs video targets) |
| `tools/prompt-diff-server/` | Rust localhost UI that watches a prompt file and live-updates |
| `prompts/examples/` | Put sample prompts here (empty in git) |
| `cache/` | Local gen outputs (empty in git) |

Third-party MCP forks and large binaries are **not** bundled. Add them yourself if you need them.

## Requirements

- **Python 3.9+** for `format_prompt.py`
- **Rust** (stable) + Cargo for `prompt-diff-server`
- Optional: tools that consume the JSON (WaveSpeed MCP, local UIs, etc.)

## format_prompt.py

```bash
python3 tools/format_prompt.py --target image path/to/prompt.md
python3 tools/format_prompt.py --target video path/to/prompt.md
```

Stdout is JSON: `images`, `prompt`, `negative_prompt`.  
`## Extends: relative/path.md` inherits prose sections from another file (not refs / negatives).

## prompt-diff-server (Rust)

```bash
cd tools/prompt-diff-server
cargo run --release
```

Open the URL printed by the server (typically localhost). Point it at a prompt file to get live updates without a full page reload.

```bash
cargo build --release
./target/release/prompt-diff-server
```

`target/` is gitignored.

## Kit layout (suggested)

```text
SloPoMode/
├── tools/
│   ├── format_prompt.py
│   └── prompt-diff-server/
├── prompts/          # your prompts (gitignored patterns OK)
├── cache/            # local outputs only
└── README.md
```

## License

MIT — see [LICENSE](LICENSE).

## Credits

Maintained by **[moollc](https://github.com/moollc)**.
