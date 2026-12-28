#!/usr/bin/env python3
"""Writes THIRD_PARTY_NOTICES.md: everything that is inside the Windows and Mac apps, with licences.

The list comes from what cargo and NuGet really use, so it follows every change of a dependency.
A part without a licence text stops the script; get the text from the project itself, put it in
`licenses/` and add it to TEXTS. The build scripts run this and ship the result with the app.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PACKAGES = Path.home() / ".nuget/packages"
CRATES = ["shared", "windows-devices", "rs-virtual-controller-helper"]
TARGETS = ["x86_64-pc-windows-msvc", "aarch64-apple-darwin"]
LICENCE_FILE = re.compile(r"(?i)(licen[cs]e|copying|notice|unlicense|copyright|third-?party)")

# Texts from the project itself, for packages that come without one. The first match counts.
TEXTS = [
    (r"boltffi", ["boltffi"]),
    (r"crux_", ["crux"]),
    (r"facet-generate", ["facet-generate", "crux"]),  # says Apache-2.0, and has the MIT text
    (r"facet", ["facet"]),
    (r"mutants$", ["mutants"]),
    (r"Avalonia", ["avalonia", "avalonia-notice"]),
    (r"MicroCom", ["microcom"]),
    (r"Tmds\.DBus", ["tmds"]),
]

# What no package manager knows about: name, licence, address, note, texts.
OTHERS = [
    ("SDL", "Zlib", "https://github.com/libsdl-org/SDL",
     "Built by ppy (SDL3-CS). The copy in the Mac app is altered: it loads RsHid (`macos/hid.c` in "
     "the source of this app) in place of IOKit. It contains HIDAPI.",
     ["licenses/sdl.txt", "licenses/sdl3-cs.txt", "licenses/hidapi.txt"]),
    ("SDL_GameControllerDB", "Zlib", "https://github.com/mdqinc/SDL_GameControllerDB", "", ["licenses/gamecontrollerdb.txt"]),
    ("Rust standard library", "MIT OR Apache-2.0", "https://github.com/rust-lang/rust", "", ["licenses/rust.txt"]),
    ("Geist", "OFL-1.1", "https://github.com/vercel/geist-font", "", ["Windows/Assets/Fonts/OFL.txt"]),
    ("Lucide", "ISC", "https://github.com/lucide-icons/lucide", "", ["licenses/lucide.txt"]),
    ("NSIS", "Zlib", "https://nsis.sourceforge.io", "In the Windows installer and uninstaller only.", ["licenses/nsis.txt"]),
]


def run(*command):
    return subprocess.run(command, cwd=ROOT, check=True, capture_output=True, text=True).stdout


def read(path):
    return Path(path).read_text(encoding="utf-8-sig", errors="replace").replace("\r\n", "\n").strip("\n")


def own_texts(folder, licence):
    """The licence files of a package. Where there is a choice, MIT is taken."""
    files = sorted(f for f in folder.iterdir() if f.is_file() and LICENCE_FILE.match(f.name))
    if "MIT" in licence and " OR " in licence.replace("/", " OR "):
        mit = [f for f in files if "mit" in f.name.lower()]
        files = mit + [f for f in files if "notice" in f.name.lower()] if mit else files
    return [read(f) for f in files]


def texts_for(name, folder, licence):
    found = own_texts(folder, licence)
    if not found:
        known = next((texts for pattern, texts in TEXTS if re.match(pattern, name)), None)
        if known is None:
            sys.exit(f"{name} has no licence text. See the top of scripts/notices.py.")
        found = [read(ROOT / f"licenses/{t}.txt") for t in known]
    return found


def crates():
    metadata = json.loads(run("cargo", "metadata", "--format-version", "1", "--locked"))
    packages = {(p["name"], p["version"]): p for p in metadata["packages"]}
    used = set()
    for target in TARGETS:
        for crate in CRATES:
            tree = run("cargo", "tree", "-p", crate, "-e", "normal", "--target", target, "--prefix", "none", "--format", "{p}", "--locked")
            used |= {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    for name, version in sorted(used):
        p = packages[name, version.removeprefix("v")]
        if p["source"] is None:
            continue  # ours
        folder = Path(p["manifest_path"]).parent
        yield p["name"], p["version"], p["license"], p["repository"] or f"https://crates.io/crates/{name}", "", texts_for(name, folder, p["license"])


def nuget():
    found = {}
    for runtime in ["win-x64", "osx-arm64"]:
        run("dotnet", "restore", "Windows", "-r", runtime, "-p:SelfContained=true", "-v", "q", "--nologo")
        assets = json.loads(read(ROOT / "Windows/obj/project.assets.json"))
        target = next(t for name, t in assets["targets"].items() if name.endswith(runtime))
        for key, value in target.items():
            files = [f for kind in ("runtime", "native") for f in value.get(kind, {})]
            if value["type"] == "package" and any(not f.endswith("_._") for f in files):
                found[key] = None
        for framework in assets["project"]["frameworks"].values():
            for d in framework.get("downloadDependencies", []):
                if d["name"].startswith("Microsoft.NETCore.App.Runtime."):
                    found[f"{d['name']}/{d['version'].strip('[]').split(',')[0]}"] = None
    for key in sorted(found, key=str.lower):
        name, version = key.split("/")
        folder = PACKAGES / name.lower() / version
        spec = read(next(folder.glob("*.nuspec")))
        licence = re.search(r'<license type="expression">([^<]+)', spec)
        address = re.search(r"<projectUrl>([^<]+)", spec)
        kind = licence[1] if licence else "see the text"
        yield name, version, kind, address[1].split("?utm")[0] if address else f"https://www.nuget.org/packages/{name}", "", texts_for(name, folder, kind)


def main():
    parts = [(n, "", l, a, note, [read(ROOT / f) for f in files]) for n, l, a, note, files in OTHERS]
    dotnet = list(nuget())
    if not any(p[0].startswith("Microsoft.NETCore.App.Runtime.") for p in dotnet):
        sys.exit("The .NET runtime is missing from the list.")
    parts += dotnet + list(crates())

    # Many parts share the same text word for word, so each is printed once.
    used_by = {}
    for name, version, *_, texts in parts:
        for text in texts:
            key = re.sub(r"\s+", " ", text).strip()
            used_by.setdefault(key, (text, []))[1].append(f"{name} {version}".strip())

    out = [
        "# Third-party notices",
        "",
        "Rs Virtual Controller is open source under the MIT licence (see `LICENSE`). The app contains the",
        "work of others listed here, under their own licences. Thank you to everyone who made it.",
        "",
        "ViGEmBus, HidHide and OpenJoystickDriver are not part of the app. Players install them separately,",
        "from their own authors.",
        "",
        "Made by `scripts/notices.py`. Do not edit.",
        "",
        "## Contents",
        "",
        "| Name | Version | Licence |",
        "|---|---|---|",
    ]
    out += [f"| [{n}]({a}) | {v} | {l} |" for n, v, l, a, _, _ in parts]
    out += ["", *(f"- **{n}**: {note}" for n, _, _, _, note, _ in parts if note), "", "## Licence texts"]
    for text, names in used_by.values():
        fence = "```" if "```" not in text else "~~~~"
        out += ["", f"### {', '.join(dict.fromkeys(names))}", "", fence, text, fence]
    (ROOT / "THIRD_PARTY_NOTICES.md").write_text("\n".join(out) + "\n", encoding="utf-8")
    print(f"{len(parts)} parts, {len(used_by)} texts")


main()
