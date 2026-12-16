"""Build the Windows distribution from a locked Cargo build (Python 3.11+)."""
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import tarfile
import tempfile
import time
from urllib.request import urlopen
from zipfile import ZipFile, ZIP_DEFLATED

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "target/package"
STABLE = "FlowClean-windows-x64.zip"
SOURCE = "ffmpeg-7.1.tar.xz"
WHEEL_URL = (
    "https://files.pythonhosted.org/packages/2c/c6/fa760e12a2483469e2bf5058c5faff664acf66cadb4df2ad6205b016a73d/"
    "imageio_ffmpeg-0.6.0-py3-none-win_amd64.whl"
)
WHEEL_HASH = "02fa47c83703c37df6bfe4896aab339013f62bf02c5ebf2dce6da56af04ffc0a"
EXE_HASH = "2ce797a0f88d7f067180338fb227f7b1928ea727bd9a4d7a1d022f7c52af71a3"
SOURCE_HASH = "40973d44970dbc83ef302b0609f2e74982be2d85916dd2ee7472d30678a7abe6"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def fetch(url, expected):
    for attempt in range(3):
        try:
            with urlopen(url, timeout=100) as response:
                data = response.read()
            break
        except OSError:
            if attempt == 2:
                raise
            time.sleep(5)
    if sha(data) != expected:
        raise ValueError(f"Unexpected SHA-256 for {url}")
    return data


def notices():
    metadata = subprocess.check_output([
        "cargo", "metadata", "--format-version", "1", "--locked",
        "--filter-platform", "x86_64-pc-windows-msvc",
    ], cwd=ROOT)
    names = []
    texts = {}
    for pkg in json.loads(metadata)["packages"]:
        if not pkg["source"]:
            continue
        name = f"{pkg['name']} {pkg['version']}"
        names.append(f"{name} - {pkg['license']}")
        root = Path(pkg["manifest_path"]).parent
        files = [p for p in root.iterdir() if re.match(
            r"^(licen[cs]e|copyright|notice|copying|ofl)", p.name, re.I)]
        if pkg["name"] == "epaint_default_fonts":
            files.extend((root / "fonts").glob("*.txt"))
        for path in sorted(files):
            if path.is_file():
                text = path.read_text(encoding="utf-8", errors="replace").strip()
                texts.setdefault(text, []).append(name)
    return "\n".join(names) + "\n\n" + "\n\n".join(
        ", ".join(pkgs) + "\n\n" + text for text, pkgs in texts.items())


def package(tag):
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._+-]{0,99}", tag):
        raise ValueError("Use a filename-safe release tag such as v1.2.3")
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    if f"/releases/latest/download/{STABLE}" not in readme:
        raise ValueError("README download link and stable ZIP name differ")
    OUTPUT.mkdir(parents=True, exist_ok=True)
    source = fetch("https://ffmpeg.org/releases/" + SOURCE, SOURCE_HASH)
    with ZipFile(io.BytesIO(fetch(WHEEL_URL, WHEEL_HASH))) as wheel:
        member, = [n for n in wheel.namelist() if n.endswith(".exe")]
        ffmpeg = wheel.read(member)
    if sha(ffmpeg) != EXE_HASH:
        raise ValueError("Unexpected FFmpeg executable")
    app = (ROOT / "target/release/flowclean.exe").read_bytes()
    if not app.startswith(b"MZ") or b"vcruntime140.dll" in app.lower():
        raise ValueError("Expected Windows executable with static MSVC runtime")
    with tempfile.TemporaryDirectory() as directory:
        exe = Path(directory) / "ffmpeg.exe"
        exe.write_bytes(ffmpeg)
        version = subprocess.check_output([exe, "-version"])
    with ZipFile(OUTPUT / STABLE, "w", ZIP_DEFLATED, compresslevel=3) as archive:
        archive.writestr("FlowClean/FlowClean.exe", app)
        archive.writestr("FlowClean/ffmpeg.exe", ffmpeg)
        archive.writestr("FlowClean/FFmpeg-build.txt", version)
        archive.writestr("FlowClean/Third-party-notices.txt", notices())
        for name in ("README.md", "LICENSE"):
            archive.write(ROOT / name, "FlowClean/" + name)
        with tarfile.open(fileobj=io.BytesIO(source), mode="r:xz") as tar:
            for name in ("COPYING.GPLv3", "LICENSE.md"):
                archive.writestr("FlowClean/FFmpeg-" + name,
                                 tar.extractfile("ffmpeg-7.1/" + name).read())
        archive.writestr("FlowClean/START HERE.txt", f"""FlowClean {tag} for Windows x64

Extract the whole ZIP. Double-click FlowClean.exe and keep ffmpeg.exe beside it.
Open a photo or video, check the highlighted area and export a copy.
For broad playback support, leave Lossless archive off.
The application is unsigned. See README.md for hardware and format limits.

FlowClean is MIT licensed. FFmpeg 7.1 is a separate GPLv3+ executable from
Gyan's essentials build via imageio-ffmpeg 0.6.0. See FFmpeg-COPYING.GPLv3.
Source: https://github.com/likheetshetty/FlowClean/releases/download/{tag}/{SOURCE}
Build: https://github.com/GyanD/codexffmpeg/releases/tag/7.1
""")
    with ZipFile(OUTPUT / STABLE) as archive:
        if (archive.testzip() or archive.read("FlowClean/FlowClean.exe") != app
                or archive.read("FlowClean/ffmpeg.exe") != ffmpeg):
            raise ValueError("Archive verification failed")
    versioned = f"FlowClean-{tag}-windows-x64.zip"
    (OUTPUT / versioned).write_bytes((OUTPUT / STABLE).read_bytes())
    (OUTPUT / SOURCE).write_bytes(source)
    hashes = "".join(f"{sha((OUTPUT / f).read_bytes())}  {f}\n"
                     for f in (STABLE, versioned, SOURCE))
    (OUTPUT / "SHA256SUMS.txt").write_text(hashes, encoding="ascii", newline="\n")
    print(hashes)


if __name__ == "__main__":
    package(os.environ.get("TAG", "preview"))
