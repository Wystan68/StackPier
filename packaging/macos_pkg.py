"""Build a macOS Installer package without installing or moving a user's app."""

import plistlib
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET


def run(*args):
    subprocess.run(args, check=True)


def build(app):
    with (app / "Contents/Info.plist").open("rb") as src:
        info = plistlib.load(src)
    version = info["CFBundleShortVersionString"]
    executable = app / "Contents/MacOS" / info["CFBundleExecutable"]
    arch = subprocess.check_output(["lipo", "-archs", executable], text=True).strip()
    if arch not in ("arm64", "x86_64"):
        raise ValueError(f"Unexpected target architecture: {arch}")
    run("codesign", "--verify", "--strict", app)
    native = info["CFBundleIdentifier"] == "local.stackpier.native"
    name = "StackPier-Native" if native else "StackPier"
    identifier = "com.github.Wystan68.StackPier" + (".native" if native else "") + ".pkg"
    destination = app.parent / f"{name}-macOS-{arch}.pkg"
    with TemporaryDirectory(dir=app.parent) as directory:
        work = Path(directory)
        root = work / "payload"
        root.mkdir()
        run("ditto", "--norsrc", app, root / app.name)
        # Do not let Installer relocate an upgrade to a copy in Downloads.
        components = work / "components.plist"
        run("pkgbuild", "--analyze", "--root", root, components)
        bundles = plistlib.loads(components.read_bytes())
        if len(bundles) != 1 or bundles[0]["RootRelativeBundlePath"] != app.name:
            raise ValueError("Unexpected app bundle in installer payload")
        bundles[0]["BundleIsRelocatable"] = False
        components.write_bytes(plistlib.dumps(bundles))
        package = work / "StackPier.pkg"
        run("pkgbuild", "--root", root, "--component-plist", components,
            "--identifier", identifier, "--version", version,
            "--install-location", "/Applications", "--ownership", "recommended", package)
        requirements = work / "requirements.plist"
        requirements.write_bytes(plistlib.dumps({
            "arch": [arch], "os": [info["LSMinimumSystemVersion"]],
        }))
        distribution = work / "Distribution"
        run("productbuild", "--synthesize", "--product", requirements,
            "--package", package, distribution)
        xml = ET.parse(distribution)
        ET.SubElement(xml.getroot(), "title").text = info["CFBundleDisplayName"]
        xml.write(distribution, encoding="utf-8", xml_declaration=True)
        stage = work / destination.name
        run("productbuild", "--distribution", distribution, "--package-path", work, stage)
        stage.replace(destination)
    print(f"Built {destination}")


if __name__ == "__main__":
    build(Path(sys.argv[1]).resolve(strict=True))
