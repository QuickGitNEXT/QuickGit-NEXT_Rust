#!/usr/bin/env python3
"""Fetch MinGit for the Windows MSI and generate its WiX file list.

Writes packaging/vendor/mingit/ and wix/git-files.wxs. Both are generated, not
committed. Run this before `cargo wix`, which compiles every .wxs in wix/.
"""
import hashlib
import shutil
import urllib.request
import zipfile
from pathlib import Path
from xml.sax.saxutils import quoteattr

# Pinned release and checksum: bump both together.
TAG = "v2.56.1.windows.2"
ASSET = "MinGit-2.56.1.2-64-bit.zip"
SHA256 = "e9a9cad9be796c049d2bf709aadb728d85615011675b8e0c67548bda66f30d28"

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "packaging" / "vendor" / "mingit"
WXS = ROOT / "wix" / "git-files.wxs"


def ident(prefix, rel):
    # WiX ids are limited to 72 characters and a small alphabet, so hash the path.
    return prefix + hashlib.sha1(rel.encode()).hexdigest()


def main():
    url = f"https://github.com/git-for-windows/git/releases/download/{TAG}/{ASSET}"
    archive = OUT.parent / ASSET
    archive.parent.mkdir(parents=True, exist_ok=True)
    print(f"Downloading {url}")
    urllib.request.urlretrieve(url, archive)
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    if digest != SHA256:
        raise SystemExit(f"checksum mismatch for {ASSET}: {digest}")

    shutil.rmtree(OUT, ignore_errors=True)
    with zipfile.ZipFile(archive) as z:
        z.extractall(OUT)
    archive.unlink()

    components = []

    def walk(folder, depth):
        pad = "  " * depth
        lines = []
        for entry in sorted(folder.iterdir()):
            rel = entry.relative_to(OUT).as_posix()
            if entry.is_dir():
                lines.append(f"{pad}<Directory Id='{ident('d', rel)}' Name={quoteattr(entry.name)}>")
                lines += walk(entry, depth + 1)
                lines.append(f"{pad}</Directory>")
            else:
                cid = ident("c", rel)
                components.append(cid)
                source = "packaging\\vendor\\mingit\\" + rel.replace("/", "\\")
                lines.append(f"{pad}<Component Id='{cid}' Guid='*' Win64='yes'>")
                lines.append(
                    f"{pad}  <File Id='{ident('f', rel)}' Name={quoteattr(entry.name)} "
                    f"Source={quoteattr(source)} KeyPath='yes' />"
                )
                lines.append(f"{pad}</Component>")
        return lines

    tree = walk(OUT, 4)
    refs = [f"      <ComponentRef Id='{cid}' />" for cid in components]
    WXS.write_text(
        "\n".join(
            [
                "<?xml version='1.0' encoding='utf-8'?>",
                "<Wix xmlns='http://schemas.microsoft.com/wix/2006/wi'>",
                "  <Fragment>",
                "    <DirectoryRef Id='INSTALLDIR'>",
                "      <Directory Id='BundledGitDir' Name='git'>",
                *tree,
                "      </Directory>",
                "    </DirectoryRef>",
                "  </Fragment>",
                "  <Fragment>",
                "    <ComponentGroup Id='GitFiles'>",
                *refs,
                "    </ComponentGroup>",
                "  </Fragment>",
                "</Wix>",
                "",
            ]
        ),
        encoding="utf-8",
    )
    print(f"Wrote {WXS.relative_to(ROOT)} ({len(components)} files)")


if __name__ == "__main__":
    main()
