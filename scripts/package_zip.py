"""Packt io.github.captaincooklp.hopkey.sdPlugin in ein ZIP.

Ersetzt Compress-Archive: Windows PowerShell schreibt Backslashes in die
Pfade und keine Unix-Rechte, dann lässt sich das ZIP unter Linux nicht
sauber entpacken und das Linux-Binary ist nicht ausführbar.

Aufruf: python scripts/package_zip.py <ziel.zip>
"""
import pathlib
import sys
import zipfile

root = pathlib.Path(__file__).resolve().parent.parent
plugin = root / "io.github.captaincooklp.hopkey.sdPlugin"
EXECUTABLES = {"shortcuts", "shortcuts.exe"}


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit("Aufruf: package_zip.py <ziel.zip>")
    out = pathlib.Path(sys.argv[1])
    out.parent.mkdir(parents=True, exist_ok=True)
    missing = [n for n in sorted(EXECUTABLES) if not (plugin / n).is_file()]
    if missing:
        sys.exit(f"Fehlt im Plugin-Ordner: {', '.join(missing)}")
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for f in sorted(p for p in plugin.rglob("*") if p.is_file()):
            arc = f"{plugin.name}/{f.relative_to(plugin).as_posix()}"
            info = zipfile.ZipInfo.from_file(f, arc)
            info.create_system = 3  # Unix, damit die Rechte gelten
            mode = 0o755 if f.name in EXECUTABLES else 0o644
            info.external_attr = (0o100000 | mode) << 16
            info.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(info, f.read_bytes())
    print(out)


if __name__ == "__main__":
    main()
