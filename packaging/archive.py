"""Create a single-root ZIP with explicit UTF-8 names and executable modes."""

import sys
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile


def archive(folder, output):
    if not folder.is_dir():
        raise FileNotFoundError(folder)
    staging = output.with_suffix(".zip.tmp")
    with ZipFile(staging, "w", ZIP_DEFLATED) as bundle:
        for path in sorted(folder.rglob("*")):
            if path.is_file() and path.name != ".DS_Store":
                bundle.write(path, path.relative_to(folder.parent))
    with ZipFile(staging) as bundle:
        if not bundle.namelist() or bundle.testzip() is not None:
            raise ValueError(f"Invalid archive: {staging}")
        for entry in bundle.infolist():
            if not entry.filename.startswith(folder.name + "/"):
                raise ValueError(f"Unexpected archive path: {entry.filename}")
    staging.replace(output)


if __name__ == "__main__":
    archive(Path(sys.argv[1]), Path(sys.argv[2]))
