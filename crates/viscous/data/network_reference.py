"""Answers of the Python package for tests/network.json (needs neuralfoil 0.3.3)."""
import json
from pathlib import Path

import aerosandbox as asb
import neuralfoil as nf
import numpy as np

names = ["naca0008", "naca0012", "naca0018", "naca2412", "naca4412", "naca4415", "naca6409", "naca23012", "e387", "sd7037",
         "s1223", "clarky", "ag35", "mh32", "mh60", "dae11", "rg15", "s1210", "goe417a", "fx63137"]
reynolds = [3e4, 2e5, 1e6, 6e6]
alpha = np.array([-10, -4, -1.5, 0, 2, 5, 9, 13, 18.0])
cases = []
for k, name in enumerate(names):
    foil = asb.Airfoil(name)
    points = np.round(foil.coordinates, 6)
    ncrit = [9, 5, 12][k % 3]
    trip = [[1, 1], [0.3, 0.6]][k % 2]
    for re in reynolds:
        a = nf.get_aero_from_coordinates(points, alpha=alpha, Re=re, n_crit=ncrit, xtr_upper=trip[0], xtr_lower=trip[1])
        cases.append(dict(name=name, points=points.tolist() if re == reynolds[0] else None, reynolds=re, ncrit=ncrit, trip=trip, alpha=alpha.tolist(),
                          rows=[[float(f"{a[c][i]:.8g}") for c in ("CL", "CD", "CM", "Top_Xtr", "Bot_Xtr", "analysis_confidence")]
                                for i in range(len(alpha))]))
Path(__file__).parent.joinpath("../tests/network.json").write_text(json.dumps(cases, separators=(",", ":")))
