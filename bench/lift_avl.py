"""Runs AVL 3.40 on the glider of crates/model/fixtures and writes lift_avl.json. Usage: lift_avl.py path/to/avl.exe"""
import json
import math
import os
import re
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
REF = dict(S=0.3434196935389963, c=0.17592178264513966, b=1.9962247508963116, at=(0.051801481010813326, 0.0, 0.0174673472400793))
NACA = {"root": "2412", "tip": "2410", "tail": "0009"}
SPAN = {"wing": 32, "tail": 16, "fin": 16}


def surface(s, chordwise):
    inc = math.radians(s["incidence"])
    st = s["stations"]
    rows, y, z = [], 0.0, 0.0
    for i, q in enumerate(st):
        if i:
            d, g = q["y"] - st[i - 1]["y"], math.radians(st[i - 1]["dihedral"])
            y, z = y + d * math.cos(g), z + d * math.sin(g)
        rows.append(dict(s=q["y"], x=q["offset"], y=y, z=z, c=q["chord"], twist=q["twist"], foil=q["foil"]))
    for c in s["controls"]:
        for e in (c["from"], c["to"]):
            if any(abs(r["s"] - e) < 1e-9 for r in rows):
                continue
            k = next(i for i in range(len(rows)) if rows[i]["s"] > e)
            a, b = rows[k - 1], rows[k]
            t = (e - a["s"]) / (b["s"] - a["s"])
            mix = {n: a[n] + (b[n] - a[n]) * t for n in ("s", "x", "y", "z", "c", "twist")}
            rows.insert(k, dict(mix, foil=a["foil"]))
    out = [f"SURFACE\n{s['id']}\n{chordwise} 1.0 {SPAN[s['id']]} {-2.0 if s['mirrored'] else 1.0}"]
    if s["mirrored"]:
        out.append("YDUPLICATE\n0.0")
    px, py, pz = s["position"]
    for r in rows:
        x = px + r["x"] * math.cos(inc) + r["z"] * math.sin(inc)
        zz = pz + r["z"] * math.cos(inc) - r["x"] * math.sin(inc)
        out.append(f"SECTION\n{x:.8f} {py + r['y']:.8f} {zz:.8f} {r['c']:.8f} {r['twist'] + s['incidence']:.6f}\nNACA\n{NACA[r['foil']]}")
        for c in s["controls"]:
            if c["from"] - 1e-9 <= r["s"] <= c["to"] + 1e-9:
                out.append(f"CONTROL\n{c['id']} 1.0 {c['hinge']} 0 0 0 {-1.0 if c['role'] == 'aileron' else 1.0}")
    return "\n".join(out)


def run(avl, plane, chordwise):
    at = " ".join(f"{v:.8f}" for v in REF["at"])
    text = f"glider\n0.0\n0 0 0.0\n{REF['S']} {REF['c']} {REF['b']}\n{at}\n0.0\n" + "\n".join(surface(s, chordwise) for s in plane["surfaces"]) + "\n"
    out = {}
    with tempfile.TemporaryDirectory() as d:
        open(os.path.join(d, "g.avl"), "w").write(text)
        for alpha in (0, 5):
            cmd = f"LOAD g.avl\nOPER\nA A {alpha}\nX\nST s{alpha}.txt\n" + "".join(f"D1 D1 {v}\nX\nFT {v}.txt\n" for v in (10, -10)) + "\nQUIT\n"
            log = subprocess.run([avl], input=cmd, text=True, cwd=d, capture_output=True, timeout=120).stdout
            path = os.path.join(d, f"s{alpha}.txt")
            if not os.path.exists(path):
                sys.exit(log[-3000:])
            t = open(path).read()
            names = {m[0]: float(m[1]) for m in reversed(re.findall(r"([A-Za-z][\w']*)\s*=\s*(-?\d+\.\d+(?:E[-+]\d+)?)", t))}
            yaw = [float(re.search(r"Cntot\s*=\s*(-?[\d.]+)", open(os.path.join(d, f"{v}.txt")).read())[1]) for v in (10, -10)]
            for v in (10, -10):
                os.remove(os.path.join(d, f"{v}.txt"))
            # with lift on the wing the aileron column of ST is not the slope of Cntot
            names["Cnd01"] = (yaw[0] - yaw[1]) / 20
            names.pop("Cnd1", None)
            keep = "CLtot CDind CDff Cmtot e CLa Cma CYb Clb Cnb CLq Cmq Clp Cnp Clr Cnr CYp CYr".split()
            keep += [f"{k}d{i:02d}" if f"{k}d{i:02d}" in names else f"{k}d{i}" for k in ("CL", "CY", "Cl", "Cm", "Cn", "CDff") for i in (1, 2, 3)]
            out[str(alpha)] = {k: names[k] for k in keep if k in names}
    return out


def converged(avl, plane):
    """The lift of a flap comes in with the first power of the panel length, so the controls are extrapolated from two meshes."""
    a, b = run(avl, plane, 12), run(avl, plane, 24)
    return {k: {n: 2 * v - a[k][n] if re.search(r"d0\d$", n) else v for n, v in b[k].items()} for k in b}


def flat(plane):
    """AVL turns the normals about the span for incidence, twist and camber and leaves the vortices where they are. Without them both programs have the same geometry."""
    plane = json.loads(json.dumps(plane))
    for s in plane["surfaces"]:
        s["incidence"] = 0
        for q in s["stations"]:
            q["twist"], q["foil"] = 0, "tail"
    return plane


if __name__ == "__main__":
    glider = json.load(open(os.path.join(HERE, "../crates/model/fixtures/glider.json"), encoding="utf8"))["aircraft"][0]
    exe = os.path.abspath(sys.argv[1])
    with open(os.path.join(HERE, "lift_avl.json"), "w", newline="\n") as f:
        json.dump(dict(glider=converged(exe, glider), flat=converged(exe, flat(glider))), f, indent=1)
