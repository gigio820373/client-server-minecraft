#!/usr/bin/env python3
"""Packs Termux's OpenJDK 25 and the libraries it needs into assets/jre.zip, one per processor.
The versions and their SHA-256 are in jre.lock.json, so every build packs the same files.

  fetch-jre.py [device|x64 ...]   packs what the lock names
  fetch-jre.py --update           writes a new lock from today's versions, then packs it"""
import hashlib, io, json, lzma, os, posixpath, shutil, subprocess, sys, tarfile, tempfile, urllib.error, urllib.request, zipfile

REPO = "https://packages.termux.dev/apt/termux-main/"
# flavor -> (Android's name of the processor, Termux's)
ARCHES = {"device": [("arm64-v8a", "aarch64"), ("armeabi-v7a", "arm")], "x64": [("x86_64", "x86_64")]}
ROOT = "jdk-25"
# Desktop-only parts: printing, sound, fonts and windows.
SKIP = {"alsa-plugins", "alsa-lib", "cups", "libjpeg-turbo-static"}
HERE = os.path.dirname(os.path.abspath(__file__))
LOCK = os.path.join(HERE, "jre.lock.json")
PLAYIT = "https://api.github.com/repos/playit-cloud/playit-minecraft-plugin/releases/latest"


def get(url):
    headers = {"User-Agent": "cairn-android-build"}
    # Anonymous questions to GitHub run out quickly on shared build machines.
    if url.startswith("https://api.github.com/") and os.environ.get("GITHUB_TOKEN"):
        headers["Authorization"] = "Bearer " + os.environ["GITHUB_TOKEN"]
    with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=300) as r:
        return r.read()


def locked(url, sha256, what):
    try:
        body = get(url)
    except urllib.error.HTTPError as e:
        if e.code == 404:
            # Termux keeps only the current version of each package.
            raise SystemExit(f"{what} is no longer published: run fetch-jre.py --update and test the app again")
        raise
    found = hashlib.sha256(body).hexdigest()
    if found != sha256:
        raise SystemExit(f"checksum of {what}: expected {sha256}, got {found}")
    return body


def update():
    """Today's versions, taken from the publishers' own indexes."""
    lock = {"java": {}, "playit": {}}
    for pairs in ARCHES.values():
        for _, arch in pairs:
            packages = index(arch)
            if "openjdk-25" not in packages:
                raise SystemExit(f"no openjdk-25 for {arch}")
            lock["java"][arch] = {
                name: {"version": p["Version"], "file": p["Filename"], "sha256": p["SHA256"]}
                for name, p in sorted(closure(packages, "openjdk-25").items())
            }
    release = json.loads(get(PLAYIT))
    asset = next(a for a in release["assets"] if a["name"].endswith(".jar"))
    lock["playit"] = {"version": release["tag_name"], "url": asset["browser_download_url"],
                      "sha256": asset["digest"].removeprefix("sha256:")}
    with open(LOCK, "w", encoding="utf-8", newline="\n") as f:
        json.dump(lock, f, indent=2)
        f.write("\n")


def index(arch):
    found = {}
    for block in get(f"{REPO}dists/stable/main/binary-{arch}/Packages").decode().split("\n\n"):
        fields = dict(l.split(": ", 1) for l in block.splitlines() if ": " in l and not l.startswith(" "))
        if "Package" in fields:
            found[fields["Package"]] = fields
    return found


def closure(packages, start):
    # libc++ is part of every Termux install, so packages do not list it.
    todo, done = [start, "libc++"], {}
    while todo:
        name = todo.pop()
        if name in done or name in SKIP:
            continue
        done[name] = packages[name]
        for dep in packages[name].get("Depends", "").split(","):
            dep = dep.split("|")[0].split("(")[0].strip()
            if dep:
                todo.append(dep)
    return done


def data_tar(deb):
    assert deb[:8] == b"!<arch>\n"
    at = 8
    while at < len(deb):
        name, size = deb[at:at + 16].decode().strip(), int(deb[at + 48:at + 58])
        body = deb[at + 60:at + 60 + size]
        if name.startswith("data.tar"):
            return tarfile.open(fileobj=io.BytesIO(body), mode="r:*")
        at += 60 + size + size % 2
    raise SystemExit("deb without data")


# What Android itself provides to any app.
ANDROID = {"libc.so", "libm.so", "libdl.so", "liblog.so", "libandroid.so", "libz.so"}


def check(out):
    """Every library one of the files needs must be in the pack or in Android."""
    if not shutil.which("readelf"):
        print("readelf is not installed: the libraries are not checked")
        return
    have = {posixpath.basename(p) for p in out} | ANDROID
    for path, body in out.items():
        if body[:4] != b"\x7fELF" or "libawt" in path or "splashscreen" in path or "lcms" in path:
            continue
        with tempfile.TemporaryDirectory() as folder:
            elf = os.path.join(folder, "elf")
            with open(elf, "wb") as f:
                f.write(body)
            shown = subprocess.run(["readelf", "-d", elf], capture_output=True, text=True).stdout
        for line in shown.splitlines():
            if "(NEEDED)" in line:
                lib = line.split("[")[1].split("]")[0]
                if lib not in have:
                    print(f"WARNING {path} needs {lib}")


def build(flavor, abi, arch, lock):
    files, links = {}, {}
    for name, info in lock["java"][arch].items():
        deb = locked(REPO + info["file"], info["sha256"], f"{name} {info['version']}")
        print(flavor, name, info["version"])
        tar = data_tar(deb)
        for m in tar.getmembers():
            path = m.name.lstrip("./")
            path = path.split("com.termux/files/usr/", 1)[-1]
            if m.isfile():
                files[path] = tar.extractfile(m).read()
            elif m.issym() or m.islnk():
                target = m.linkname
                if "com.termux/files/usr/" in target:
                    links[path] = target.split("com.termux/files/usr/", 1)[1]
                elif m.islnk():
                    links[path] = target.lstrip("./").split("com.termux/files/usr/", 1)[-1]
                else:
                    links[path] = posixpath.normpath(posixpath.join(posixpath.dirname(path), target))
    for _ in range(6):
        for path, target in links.items():
            if target in files:
                files[path] = files[target]

    jdk = next(p.split("/bin/java")[0] for p in files if p.startswith("lib/jvm/") and p.endswith("/bin/java"))
    out = {}
    for path, body in files.items():
        if path.startswith(jdk + "/"):
            rel = path[len(jdk) + 1:]
            if rel.split("/")[0] in ("bin", "lib", "conf", "release", "legal"):
                if not rel.startswith(("bin/j", "bin/")) or rel == "bin/java":
                    out[rel] = body
        elif path.startswith("lib/") and path.count("/") == 1 and ".so" in path:
            out["termux-lib/" + posixpath.basename(path)] = body
        elif "/legal/" in path or path.startswith("share/doc/") and "copyright" in path.lower():
            out["legal/termux/" + path.replace("/", "_")] = body
    certs = [b for p, b in files.items() if p.endswith(("/cacerts", "/jssecacerts"))]
    assert certs, "no certificate store"
    out["lib/security/cacerts"] = max(certs, key=len)
    # Compiler data, desktop windows and sound: a server needs none of it.
    for rel in list(out):
        if rel.endswith(("/src.zip", "/ct.sym", "/libjsound.so", "/libawt_xawt.so", "/libsplashscreen.so")) or rel.startswith("lib/jmods/"):
            del out[rel]

    check(out)
    assets = os.path.join(HERE, "app", "src", flavor, "assets")
    os.makedirs(assets, exist_ok=True)
    # Files are stored as they are and the whole zip goes through xz, which is far smaller.
    raw = io.BytesIO()
    with zipfile.ZipFile(raw, "w", zipfile.ZIP_STORED) as z:
        for rel in sorted(out):
            # A fixed date: the same files make the same zip.
            z.writestr(zipfile.ZipInfo(rel, (2020, 1, 1, 0, 0, 0)), out[rel])
    with open(os.path.join(assets, f"jre-{abi}.zip.xz"), "wb") as f:
        f.write(lzma.compress(raw.getvalue(), preset=9))
    print(flavor, abi, len(out), "files", os.path.getsize(f.name) // 1_000_000, "MB packed", len(raw.getvalue()) // 1_000_000, "MB unpacked")


if __name__ == "__main__":
    flavors = [a for a in sys.argv[1:] if a != "--update"]
    if "--update" in sys.argv:
        update()
    with open(LOCK, encoding="utf-8") as f:
        lock = json.load(f)
    for flavor in flavors or ARCHES:
        for abi, arch in ARCHES[flavor]:
            build(flavor, abi, arch, lock)
    bridge = os.path.join(HERE, "..", "..", "crates", "daemon", "bridge", "CairnBridge.jar")
    main = os.path.join(HERE, "app", "src", "main", "assets")
    os.makedirs(main, exist_ok=True)
    shutil.copy(bridge, main)
    # playit.gg's plugin (MIT).
    playit = lock["playit"]
    with open(os.path.join(main, "playit.jar"), "wb") as f:
        f.write(locked(playit["url"], playit["sha256"], f"playit {playit['version']}"))
    print("playit", playit["version"])
