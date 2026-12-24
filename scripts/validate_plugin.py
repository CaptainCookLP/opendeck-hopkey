#!/usr/bin/env python3
"""Prueft den Plugin-Ordner: manifest.json gueltig, Dateien vorhanden, Versionen konsistent."""
import json, pathlib, re, sys

root = pathlib.Path(__file__).resolve().parent.parent
plugin = root / "io.github.captaincooklp.hopkey.sdPlugin"
m = json.loads((plugin / "manifest.json").read_text(encoding="utf-8"))
errors = []

def need(rel, what):
    if not any((plugin / (rel + ext)).exists() for ext in ("", ".png", ".svg")):
        errors.append(f"{what}: {rel} fehlt")

for key in ("Name", "Version", "UUID", "CodePath", "Actions", "SDKVersion"):
    if key not in m:
        errors.append(f"manifest: Feld {key} fehlt")
need(m.get("Icon", ""), "Plugin-Icon")
# Ohne Category zeigt OpenDeck die Aktionen unter "Custom" an.
if m.get("Category") != m.get("Name"):
    errors.append(f"manifest: Category ({m.get('Category')}) sollte wie Name ({m.get('Name')}) heissen")
if "CategoryIcon" in m:
    need(m["CategoryIcon"], "Kategorie-Icon")
platforms = {o.get("Platform") for o in m.get("OS", [])}
for plat, key in (("windows", "CodePathWin"), ("linux", "CodePathLin")):
    if plat not in platforms:
        errors.append(f"manifest: Plattform {plat} fehlt in OS")
    if not m.get(key):
        errors.append(f"manifest: {key} fehlt")
uuids = set()
for a in m.get("Actions", []):
    if not a["UUID"].startswith(m["UUID"] + "."):
        errors.append(f"Action-UUID {a['UUID']} beginnt nicht mit {m['UUID']}.")
    if a["UUID"] in uuids:
        errors.append(f"doppelte Action-UUID {a['UUID']}")
    uuids.add(a["UUID"])
    need(a["Icon"], "Action-Icon")
    if "PropertyInspectorPath" in a and not (plugin / a["PropertyInspectorPath"]).is_file():
        errors.append("Property Inspector fehlt: " + a["PropertyInspectorPath"])
    layout = a.get("Encoder", {}).get("layout", "$")
    if not layout.startswith("$"):
        try:
            json.loads((plugin / layout).read_text(encoding="utf-8"))
        except Exception as e:
            errors.append(f"Layout {layout}: {e}")
    for s in a.get("States", []):
        need(s["Image"], "State-Image")

for lf in ("en", "de", "ko", "pt_BR", "sv", "uk"):
    f = plugin / f"{lf}.json"
    try:
        loc = json.loads(f.read_text(encoding="utf-8"))
        for u in uuids:
            if not loc.get(u, {}).get("Name"):
                errors.append(f"{lf}.json: Name für {u} fehlt")
    except Exception as e:
        errors.append(f"{lf}.json: {e}")

cargo = re.search(r'^version\s*=\s*"([^"]+)"', (root / "Cargo.toml").read_text(), re.M).group(1)
if m["Version"] != cargo + ".0":
    errors.append(f"Version: manifest {m['Version']} != Cargo {cargo}.0")

# Aktions-UUID im Rust-Code muss zum Manifest passen
src = (root / "src" / "main.rs").read_text(encoding="utf-8")
for u in uuids:
    if u not in src:
        errors.append(f"Action-UUID {u} kommt in src/main.rs nicht vor")

if errors:
    print("\n".join("FEHLER: " + e for e in errors)); sys.exit(1)
print(f"OK: {m['Name']} {m['Version']}, {len(uuids)} Aktion(en)")
