#!/usr/bin/env python3
"""Setzt die Version in Cargo.toml und manifest.json:  python3 scripts/set_version.py 0.2.0"""
import pathlib, re, sys

if len(sys.argv) != 2 or not re.fullmatch(r"\d+\.\d+\.\d+", sys.argv[1]):
    sys.exit("Aufruf: set_version.py X.Y.Z")
v = sys.argv[1]
root = pathlib.Path(__file__).resolve().parent.parent

cargo = root / "Cargo.toml"
s = cargo.read_text(encoding="utf-8")
s, n = re.subn(r'(?m)^(version\s*=\s*)"[^"]+"', rf'\g<1>"{v}"', s, count=1)
assert n == 1, "version in Cargo.toml nicht gefunden"
cargo.write_text(s, encoding="utf-8")

man = root / "io.github.captaincooklp.hopkey.sdPlugin" / "manifest.json"
s = man.read_text(encoding="utf-8")
s, n = re.subn(r'("Version"\s*:\s*)"[^"]+"', rf'\g<1>"{v}.0"', s, count=1)
assert n == 1, "Version in manifest.json nicht gefunden"
man.write_text(s, encoding="utf-8")
print(f"Version auf {v} gesetzt")
