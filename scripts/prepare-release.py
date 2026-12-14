#!/usr/bin/env python3
"""Bump Dedupp workspace version, docs, CI defaults, Cargo.lock, and CHANGELOG.md."""

from __future__ import annotations

import argparse
import datetime as dt
import json
import pathlib
import re
import subprocess
import sys

SEMVER_RE = re.compile(r"^(\d+)\.(\d+)\.(\d+)$")
WORKSPACE_PKG_NAMES = ("dedupp-cli", "dedupp-core", "dedupp-gui", "dj-libraries")


def read_current_version(cargo_toml: pathlib.Path) -> str:
    text = cargo_toml.read_text(encoding="utf-8")
    m = re.search(r'(?ms)^\[workspace\.package\]\s+version\s*=\s*"([^"]+)"', text)
    if not m:
        raise RuntimeError(f"Could not find [workspace.package] version in {cargo_toml}")
    return m.group(1).strip()


def resolve_target_version(current: str, spec: str) -> str:
    m_cur = SEMVER_RE.match(current)
    if not m_cur:
        raise ValueError(f"Current version '{current}' is not valid X.Y.Z semver")
    major, minor, patch = (int(x) for x in m_cur.groups())

    clean = spec.strip().lstrip("vV")
    if clean == "patch":
        return f"{major}.{minor}.{patch + 1}"
    if clean == "minor":
        return f"{major}.{minor + 1}.0"
    if clean == "major":
        return f"{major + 1}.0.0"

    if not SEMVER_RE.match(clean):
        raise ValueError(f"Invalid version or bump kind '{spec}'. Use patch|minor|major|X.Y.Z")
    return clean


def update_text_file(path: pathlib.Path, transform, dry_run: bool) -> bool:
    if not path.exists():
        return False
    original = path.read_text(encoding="utf-8")
    updated = transform(original)
    if updated == original:
        return False
    if not dry_run:
        path.write_text(updated, encoding="utf-8")
    return True


def update_cargo_lock(text: str, new_ver: str) -> str:
    for pkg in WORKSPACE_PKG_NAMES:
        pattern = re.compile(
            rf'(\[\[package\]\]\s+name\s*=\s*"{re.escape(pkg)}"\s+version\s*=\s*")([^"]+)(")',
            re.MULTILINE,
        )
        text = pattern.sub(rf"\g<1>{new_ver}\g<3>", text, count=1)
    return text


def collect_changelog_bullets(root: pathlib.Path, custom_notes: str | None) -> str:
    if custom_notes and custom_notes.strip():
        lines = []
        for raw in custom_notes.strip().splitlines():
            line = raw.strip()
            if not line:
                continue
            lines.append(line if line.startswith("-") else f"- {line}")
        if lines:
            return "\n".join(lines)

    try:
        last_tag = subprocess.check_output(
            ["git", "describe", "--tags", "--abbrev=0", "--match", "v*"],
            cwd=root,
            stderr=subprocess.DEVNULL,
            text=True,
        ).strip()
        rev_range = f"{last_tag}..HEAD"
    except subprocess.CalledProcessError:
        rev_range = "-n 15"

    cmd = ["git", "log", rev_range, "--no-merges", "--pretty=format:%s"]
    out = subprocess.check_output(cmd, cwd=root, text=True).strip()
    bullets = []
    for subj in out.splitlines():
        subj = subj.strip()
        if not subj or subj.startswith("release: ") or "[skip ci]" in subj:
            continue
        bullets.append(f"- {subj}")

    return "\n".join(bullets) if bullets else "- Mantenimiento general y mejoras de estabilidad."


def update_changelog(text: str, new_ver: str, today: str, bullets: str) -> str:
    header = f"## [{new_ver}] - {today}"
    if header in text:
        return text
    section = f"---\n\n{header}\n### Cambios\n{bullets}\n\n---"
    idx = text.find("---")
    if idx == -1:
        return f"{text.rstrip()}\n\n{section}\n"
    return text[:idx] + section + text[idx + 3 :]


def main() -> int:
    parser = argparse.ArgumentParser(description="Prepare Dedupp release version & changelog.")
    parser.add_argument("target", help="patch | minor | major | X.Y.Z")
    parser.add_argument("--notes", default="", help="Optional multiline changelog bullets")
    parser.add_argument("--dry-run", action="store_true", help="Print resolved version without writing")
    args = parser.parse_args()

    root = pathlib.Path(__file__).resolve().parent.parent
    old_ver = read_current_version(root / "Cargo.toml")
    new_ver = resolve_target_version(old_ver, args.target)
    if new_ver == old_ver:
        raise SystemExit(f"Target version matches current version ({old_ver}); nothing to bump.")

    today = dt.date.today().isoformat()
    bullets = collect_changelog_bullets(root, args.notes)

    changed: list[str] = []

    if update_text_file(
        root / "Cargo.toml",
        lambda s: re.sub(
            r'(?ms)(^\[workspace\.package\]\s+version\s*=\s*")[^"]+(")',
            rf"\g<1>{new_ver}\g<2>",
            s,
            count=1,
        ),
        args.dry_run,
    ):
        changed.append("Cargo.toml")

    if update_text_file(
        root / "gui/src-tauri/Cargo.toml",
        lambda s: re.sub(
            r'(?ms)(^name\s*=\s*"dedupp-gui"\s+version\s*=\s*")[^"]+(")',
            rf"\g<1>{new_ver}\g<2>",
            s,
            count=1,
        ),
        args.dry_run,
    ):
        changed.append("gui/src-tauri/Cargo.toml")

    def update_json_version(s: str) -> str:
        data = json.loads(s)
        data["version"] = new_ver
        return json.dumps(data, indent=2, ensure_ascii=False) + "\n"

    for json_rel in ("gui/src-tauri/tauri.conf.json", "gui/package.json"):
        if update_text_file(root / json_rel, update_json_version, args.dry_run):
            changed.append(json_rel)

    if update_text_file(
        root / "Cargo.lock",
        lambda s: update_cargo_lock(s, new_ver),
        args.dry_run,
    ):
        changed.append("Cargo.lock")

    if update_text_file(
        root / "gui/ui/index.html",
        lambda s: re.sub(
            r'(<code\s+id="setting-current-version"[^>]*>)v?[^<]+(</code>)',
            rf"\g<1>v{new_ver}\g<2>",
            s,
            count=1,
        ),
        args.dry_run,
    ):
        changed.append("gui/ui/index.html")

    for doc_rel in (
        "README.md",
        "docs/MACOS.md",
        "docs/WINDOWS.md",
        "docs/LINUX.md",
        ".github/workflows/ci.yml",
    ):
        if update_text_file(
            root / doc_rel,
            lambda s: s.replace(f"v{old_ver}", f"v{new_ver}").replace(f"_{old_ver}_", f"_{new_ver}_"),
            args.dry_run,
        ):
            changed.append(doc_rel)

    if update_text_file(
        root / "CHANGELOG.md",
        lambda s: update_changelog(s, new_ver, today, bullets),
        args.dry_run,
    ):
        changed.append("CHANGELOG.md")

    print(f"OLD_VERSION={old_ver}")
    print(f"NEW_VERSION={new_ver}")
    print(f"RELEASE_TAG=v{new_ver}")
    print(f"CHANGED_FILES={','.join(changed)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
