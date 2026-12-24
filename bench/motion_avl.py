"""Runs the eigenmodes of AVL 3.40 for the glider of crates/model/fixtures and writes motion_avl.json.
Usage: motion_avl.py path/to/avl.exe mass cgx cgz Ixx Iyy Izz Ixz (as printed by the example `motion balance`)"""
import json
import math
import os
import re
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from lift_avl import REF, surface

exe = os.path.abspath(sys.argv[1])
m, cgx, cgz, ixx, iyy, izz, ixz = map(float, sys.argv[2:9])
plane = json.load(open(os.path.join(HERE, "../crates/model/fixtures/glider.json"), encoding="utf8"))["aircraft"][0]
head = f"glider\n0.0\n0 0 0.0\n{REF['S']} {REF['c']} {REF['b']}\n{cgx} 0 {cgz}\n0.0\n"
elevator = 2
LATERAL = "CYb CYp CYr Clb Clp Clr Cnb Cnp Cnr".split()


def modes(speed, pitch=0.0):
    with tempfile.TemporaryDirectory() as d:
        open(os.path.join(d, "g.avl"), "w").write(head + "\n".join(surface(s, 12) for s in plane["surfaces"]) + "\n")
        mass = f"Lunit = 1.0 m\nMunit = 1.0 kg\nTunit = 1.0 s\ng = 9.80665\nrho = 1.225\n{m} {cgx} 0 {cgz} {ixx} {iyy} {izz} 0 {ixz} 0\n"
        open(os.path.join(d, "g.mass"), "w").write(mass)
        cmd = f"LOAD g.avl\nMASS g.mass\nMSET\n0\nOPER\nC1\nV {speed}\n\nD{elevator} PM 0\nX\nST st.txt\nM\nE {pitch}\n\nX\n\nMODE\nN\nW\n\n\nQUIT\n"
        log = subprocess.run([exe], input=cmd, text=True, cwd=d, capture_output=True, timeout=120).stdout
        path = os.path.join(d, "g.eig")
        if not os.path.exists(path):
            sys.exit(log[-4000:])
        rows = [r.split() for r in open(path).read().splitlines() if r.strip() and not r.startswith("#")]
        st = open(os.path.join(d, "st.txt")).read()
        alpha, lift, drag = (float(re.search(rf"{k}\s*=\s*(-?\d+\.\d+)", st)[1]) for k in ("Alpha", "CLtot", "CDtot"))
        lateral = {k: float(re.search(rf"\b{k}\s*=\s*(-?\d+\.\d+)", st)[1]) for k in LATERAL}
        return dict(alpha=alpha, glide=-math.degrees(math.atan2(drag, lift)), lateral=lateral, roots=[[float(r[1]), float(r[2])] for r in rows if float(r[2]) >= 0])


def glide(speed):
    """AVL takes a pitch attitude of zero when nobody says anything else, which makes the flight path -alpha."""
    first = modes(speed)
    second = modes(speed, first["alpha"] + first["glide"])
    return dict(second, unpitched=first["roots"])


with open(os.path.join(HERE, "motion_avl.json"), "w", newline="\n") as f:
    json.dump({str(v): glide(v) for v in (8, 12, 18)}, f, indent=1)
