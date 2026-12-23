"""Polars from XFOIL 6.99, run as a program through its input: xfoil_reference.py path/to/xfoil.exe scratch_dir"""

import json
import subprocess
import sys
from pathlib import Path

exe, work = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
work.mkdir(exist_ok=True)
here = Path(__file__).parent
sections = ["e387", "sd7037", "s1223"]
reynolds = [6e4, 1e5, 2e5, 5e5]


def run(name, re, legs):
    points = {}
    for leg in legs:
        out = work / f"{name}.pol"
        out.unlink(missing_ok=True)
        lines = ["PLOP", "G F", "", f"LOAD {name}.dat", "PANE", "OPER", f"VISC {re:g}", "ITER 200", "PACC", out.name, "", "ASEQ " + leg, "PACC", "", "QUIT"]
        try:
            subprocess.run([exe], input="\n".join(lines) + "\n", text=True, cwd=work, capture_output=True, timeout=90, check=False)
        except subprocess.TimeoutExpired:
            print(name, re, leg, "timed out")
        rows = out.read_text().splitlines()[12:] if out.exists() else []
        for row in rows:
            a, cl, cd, cdp, cm, top, bottom = map(float, row.split()[:7])
            points[a] = [a, cl, cd, cdp, cm, top, bottom]
    return [points[a] for a in sorted(points)]


table = []
for name in sections:
    text = (here / "sections" / f"{name}.dat").read_text()
    (work / f"{name}.dat").write_text(text)
    for re in reynolds:
        table.append({"section": name, "reynolds": re, "points": run(name, re, ["2 12 0.5", "2 -4 -0.5"])})
        print(name, re, len(table[-1]["points"]))
rows = ",\n".join(json.dumps(t) for t in table)
(here / "../tests/xfoil.json").write_text(f"[{rows}]\n", newline="\n")
