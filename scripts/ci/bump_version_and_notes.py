#!/usr/bin/env python3
"""
Automatic SemVer version bumper & Conventional Commits release notes generator for Keyling CI.
- Computes next version from commits since the latest `vX.Y.Z` tag (or uses Cargo.toml on first release).
- Updates Cargo.toml, macos/Resources/Info.plist, and macos/Resources/PreferencesInfo.plist.
- Writes structured Markdown release notes from commit history.
"""

import argparse
import os
import plistlib
import re
import subprocess
import sys
from pathlib import Path

SEMVER_RE = re.compile(r"^v?(\d+)\.(\d+)\.(\d+)$")
CONVENTIONAL_RE = re.compile(r"^([a-zA-Z]+)(?:\(([^)]+)\))?(!)?:\s*(.+)$")


def run_git(*args: str) -> str:
    res = subprocess.run(
        ["git", *args],
        capture_output=True,
        text=True,
        check=False,
    )
    if res.returncode != 0:
        return ""
    return res.stdout.strip()


def read_cargo_version(cargo_toml: Path) -> str:
    text = cargo_toml.read_text(encoding="utf-8")
    in_pkg = False
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith("["):
            in_pkg = stripped == "[workspace.package]"
            continue
        if in_pkg:
            m = re.match(r'^version\s*=\s*"(\d+\.\d+\.\d+)"', stripped)
            if m:
                return m.group(1)
    return "0.1.0"


def update_cargo_version(cargo_toml: Path, new_version: str) -> None:
    lines = cargo_toml.read_text(encoding="utf-8").splitlines(keepends=True)
    out = []
    in_pkg = False
    replaced = False
    for line in lines:
        stripped = line.strip()
        if stripped.startswith("["):
            in_pkg = stripped == "[workspace.package]"
        elif in_pkg and not replaced and re.match(r'^version\s*=\s*"\d+\.\d+\.\d+"', stripped):
            line = re.sub(r'"\d+\.\d+\.\d+"', f'"{new_version}"', line, count=1)
            replaced = True
        out.append(line)
    if not replaced:
        raise RuntimeError(f"Could not locate [workspace.package] version in {cargo_toml}")
    cargo_toml.write_text("".join(out), encoding="utf-8")


def update_plist_version(plist_path: Path, new_version: str) -> None:
    with plist_path.open("rb") as f:
        data = plistlib.load(f)
    data["CFBundleShortVersionString"] = new_version
    try:
        cur_build = int(str(data.get("CFBundleVersion", "1")))
    except ValueError:
        cur_build = 1
    data["CFBundleVersion"] = str(cur_build + 1)
    with plist_path.open("wb") as f:
        plistlib.dump(data, f, fmt=plistlib.FMT_XML, sort_keys=False)


def parse_semver(v: str) -> tuple[int, int, int]:
    m = SEMVER_RE.match(v.strip())
    if not m:
        raise ValueError(f"Invalid SemVer: {v}")
    return int(m.group(1)), int(m.group(2)), int(m.group(3))


def get_commits_since(prev_tag: str) -> list[dict]:
    rev_range = f"{prev_tag}..HEAD" if prev_tag else "HEAD"
    raw = run_git("log", rev_range, "--no-merges", "--format=%H%x1f%h%x1f%s%x1f%b%x1e")
    commits = []
    for rec in raw.split("\x1e"):
        rec = rec.strip()
        if not rec:
            continue
        parts = rec.split("\x1f")
        if len(parts) < 3:
            continue
        full_sha, short_sha, subject = parts[0], parts[1], parts[2].strip()
        body = parts[3].strip() if len(parts) > 3 else ""
        if subject.startswith("chore(release):"):
            continue
        commits.append(
            {
                "sha": full_sha,
                "short": short_sha,
                "subject": subject,
                "body": body,
            }
        )
    return commits


def detect_bump(commits: list[dict]) -> str:
    bump = "patch"
    for c in commits:
        subj = c["subject"]
        body = c["body"]
        if "BREAKING CHANGE" in body or "BREAKING-CHANGE" in body:
            return "major"
        m = CONVENTIONAL_RE.match(subj)
        if m:
            ctype, _scope, bang, _desc = m.groups()
            if bang == "!":
                return "major"
            if ctype.lower() == "feat":
                bump = "minor"
    return bump


def apply_bump(base_version: str, bump: str) -> str:
    major, minor, patch = parse_semver(base_version)
    if bump == "major":
        return f"{major + 1}.0.0"
    if bump == "minor":
        return f"{major}.{minor + 1}.0"
    return f"{major}.{minor}.{patch + 1}"


def format_commit_line(c: dict) -> tuple[str, str]:
    subj = c["subject"]
    short = c["short"]
    m = CONVENTIONAL_RE.match(subj)
    if m:
        ctype, scope, _bang, desc = m.groups()
        ctype = ctype.lower()
        prefix = f"**{scope}**: " if scope else ""
        entry = f"- {prefix}{desc} (`{short}`)"
        return ctype, entry
    return "other", f"- {subj} (`{short}`)"


def build_release_notes(
    new_version: str,
    prev_tag: str,
    commits: list[dict],
    repo_slug: str,
) -> str:
    buckets: dict[str, list[str]] = {
        "feat": [],
        "fix": [],
        "perf": [],
        "docs": [],
        "ci": [],
        "other": [],
    }
    for c in commits:
        ctype, line = format_commit_line(c)
        if ctype == "feat":
            buckets["feat"].append(line)
        elif ctype == "fix":
            buckets["fix"].append(line)
        elif ctype == "perf":
            buckets["perf"].append(line)
        elif ctype == "docs":
            buckets["docs"].append(line)
        elif ctype in ("ci", "build"):
            buckets["ci"].append(line)
        else:
            buckets["other"].append(line)

    sections = [
        ("Features", buckets["feat"]),
        ("Bug Fixes", buckets["fix"]),
        ("Performance", buckets["perf"]),
        ("Documentation", buckets["docs"]),
        ("Build & CI", buckets["ci"]),
        ("Other Changes", buckets["other"]),
    ]

    lines = [f"## Keyling v{new_version}", ""]
    any_commit = False
    for title, items in sections:
        if items:
            any_commit = True
            lines.append(f"### {title}")
            lines.extend(items)
            lines.append("")
    if not any_commit:
        lines.append("- Maintenance release.")
        lines.append("")

    lines.extend(
        [
            "### Downloads",
            "",
            "| Architecture | Installer (`.pkg`, recommended) | Disk Image (`.dmg`) |",
            "| --- | --- | --- |",
            f"| Apple Silicon (`arm64`, M1/M2/M3/M4) | `Keyling-{new_version}-arm64.pkg` | `Keyling-{new_version}-arm64.dmg` |",
            f"| Intel (`x86_64`) | `Keyling-{new_version}-x86_64.pkg` | `Keyling-{new_version}-x86_64.dmg` |",
            "",
            "Checksums are provided in `SHA256SUMS.txt`.",
        ]
    )

    if prev_tag and repo_slug:
        lines.append("")
        lines.append(
            f"**Full Changelog**: https://github.com/{repo_slug}/compare/{prev_tag}...v{new_version}"
        )

    return "\n".join(lines).rstrip() + "\n"


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--bump", choices=["auto", "patch", "minor", "major"], default="auto")
    parser.add_argument("--notes-out", default="RELEASE_NOTES.md")
    parser.add_argument("--repo", default=os.environ.get("GITHUB_REPOSITORY", ""))
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()

    root = Path.cwd()
    cargo_toml = root / "Cargo.toml"
    info_plist = root / "macos/Resources/Info.plist"
    prefs_plist = root / "macos/Resources/PreferencesInfo.plist"

    prev_tag = run_git("describe", "--tags", "--abbrev=0", "--match", "v[0-9]*.[0-9]*.[0-9]*")
    commits = get_commits_since(prev_tag)

    if prev_tag:
        base_version = prev_tag.lstrip("v")
        bump_kind = detect_bump(commits) if args.bump == "auto" else args.bump
        new_version = apply_bump(base_version, bump_kind)
    else:
        base_version = read_cargo_version(cargo_toml)
        if args.bump == "auto":
            new_version = base_version
            bump_kind = "initial"
        else:
            new_version = apply_bump(base_version, args.bump)
            bump_kind = args.bump

    notes = build_release_notes(new_version, prev_tag, commits, args.repo)

    if not args.dry_run:
        update_cargo_version(cargo_toml, new_version)
        update_plist_version(info_plist, new_version)
        update_plist_version(prefs_plist, new_version)
        Path(args.notes_out).write_text(notes, encoding="utf-8")

    # Emit GitHub Actions outputs if running in CI
    gh_out = os.environ.get("GITHUB_OUTPUT")
    if gh_out and not args.dry_run:
        with open(gh_out, "a", encoding="utf-8") as f:
            f.write(f"version={new_version}\n")
            f.write(f"tag=v{new_version}\n")
            f.write(f"prev_tag={prev_tag}\n")
            f.write(f"bump={bump_kind}\n")

    print(f"prev_tag={prev_tag or '(none)'} bump={bump_kind} new_version={new_version} commits={len(commits)}")
    if args.dry_run:
        print("\n--- RELEASE NOTES PREVIEW ---\n")
        print(notes)
    return 0


if __name__ == "__main__":
    sys.exit(main())
