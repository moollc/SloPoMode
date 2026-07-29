#!/usr/bin/env python3
"""Parse a sectioned prompt file (## Section headers) into the JSON shape
a WaveSpeed MCP call actually needs, routed correctly per target tool:

  --target image  -> image_to_image has NO negative_prompt channel.
                     Errors instead of silently dropping/misrouting a
                     non-empty '## Negative Prompt' section.
  --target video  -> generate_video has a real negative_prompt param.
                     '## Negative Prompt' section content goes there.

'## Extends: <path>' pulls in every prose section (Character, Rifle,
Environment, Camera, etc.) from another prompt file, so a derivative
prompt (e.g. a video prompt built from an approved still-frame prompt)
inherits the full, already-refined detail instead of being hand-retyped
and inevitably compressed. Reference Images and Negative Prompt are
NEVER inherited — those are always specific to the file itself.

Each reference image's pixel dimensions/aspect ratio are printed to
stderr so a mismatch against an intended output size (e.g. an extreme
panoramic contact sheet against a standard landscape request) is visible
before generating, not discovered after.

Output (stdout): {"images": [...], "prompt": "...", "negative_prompt": "..." | null}
"""
import argparse
import json
import os
import re
import subprocess
import sys

HEADER_RE = re.compile(r"^##\s+(.+?)\s*$")
EXTENDS_RE = re.compile(r"^extends\s*:\s*(.+)$", re.IGNORECASE)


def parse_sections(text):
    sections = []
    current = {"title": None, "body": []}
    for line in text.split("\n"):
        m = HEADER_RE.match(line)
        if m:
            if current["title"] is not None or any(l.strip() for l in current["body"]):
                sections.append(current)
            current = {"title": m.group(1), "body": []}
        else:
            current["body"].append(line)
    if current["title"] is not None or any(l.strip() for l in current["body"]):
        sections.append(current)
    return sections


def title_of(s):
    return (s["title"] or "").strip().lower()


def load_sections(path, _seen=None):
    """Parse a prompt file, resolving one or more '## Extends:' chains."""
    _seen = _seen or set()
    path = os.path.abspath(path)
    if path in _seen:
        print(f"ERROR: circular '## Extends' chain detected at {path}", file=sys.stderr)
        sys.exit(1)
    _seen.add(path)

    with open(path) as f:
        text = f.read()
    sections = parse_sections(text)

    extends_section = next((s for s in sections if title_of(s).startswith("extends")), None)
    own_prose = [
        s for s in sections
        if s is not extends_section
        and not title_of(s).startswith("reference images")
        and not title_of(s).startswith("negative prompt")
    ]

    if extends_section is None:
        return sections

    m = EXTENDS_RE.match(title_of(extends_section))
    target = m.group(1).strip() if m else "\n".join(extends_section["body"]).strip()
    if not target:
        print(f"ERROR: '## Extends' section in {path} has no target path", file=sys.stderr)
        sys.exit(1)
    if not os.path.isabs(target):
        target = os.path.join(os.path.dirname(path), target)

    base_sections = load_sections(target, _seen)
    base_prose = [
        s for s in base_sections
        if not title_of(s).startswith("reference images")
        and not title_of(s).startswith("negative prompt")
        and not title_of(s).startswith("extends")
    ]

    merged = list(base_prose)
    own_titles = {title_of(s) for s in own_prose}
    merged = [s for s in merged if title_of(s) not in own_titles]
    merged.extend(own_prose)

    own_ref = next((s for s in sections if title_of(s).startswith("reference images")), None)
    own_neg = next((s for s in sections if title_of(s).startswith("negative prompt")), None)
    result = list(merged)
    if own_ref:
        result.append(own_ref)
    if own_neg:
        result.append(own_neg)
    return result


def image_dims(path):
    try:
        out = subprocess.run(
            ["ffprobe", "-v", "error", "-select_streams", "v:0",
             "-show_entries", "stream=width,height", "-of", "csv=p=0", path],
            capture_output=True, text=True, timeout=10,
        )
        w, h = out.stdout.strip().split(",")
        w, h = int(w), int(h)
        aspect = w / h if h else 0
        return w, h, aspect
    except Exception:
        return None


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("file", help="Path to a sectioned prompt .txt file")
    ap.add_argument("--target", required=True, choices=["image", "video"])
    args = ap.parse_args()

    sections = load_sections(args.file)

    ref_section = next((s for s in sections if title_of(s).startswith("reference images")), None)
    neg_section = next((s for s in sections if title_of(s).startswith("negative prompt")), None)

    images = []
    if ref_section:
        images = [l.strip() for l in ref_section["body"] if l.strip()]

    if images:
        print("Reference image dimensions:", file=sys.stderr)
        for img in images:
            dims = image_dims(img)
            if dims:
                w, h, aspect = dims
                flag = "  <-- extreme/unusual aspect ratio, check size param" if aspect > 3 or aspect < 0.33 else ""
                print(f"  {img}: {w}x{h} (aspect {aspect:.2f}){flag}", file=sys.stderr)
            else:
                print(f"  {img}: could not read dimensions (missing file?)", file=sys.stderr)
        print("", file=sys.stderr)

    prose_sections = [
        s for s in sections
        if s is not ref_section and s is not neg_section
    ]
    prose_parts = []
    for s in prose_sections:
        body = "\n".join(s["body"]).strip()
        if not body:
            continue
        prose_parts.append(body)
    prompt = "\n\n".join(prose_parts).strip()

    neg_text = ""
    if neg_section:
        neg_text = "\n".join(neg_section["body"]).strip()

    if args.target == "image":
        if neg_text:
            print(
                "ERROR: this prompt file has a non-empty '## Negative Prompt' section, "
                "but --target image (image_to_image) has no negative_prompt channel. "
                "Fold these constraints into positive phrasing in the relevant section(s) "
                "instead, then re-run:\n\n" + neg_text,
                file=sys.stderr,
            )
            sys.exit(1)
        result = {"images": images, "prompt": prompt, "negative_prompt": None}
    else:
        result = {"images": images, "prompt": prompt, "negative_prompt": neg_text or None}

    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
