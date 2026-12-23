"""Ordinates of the wakelab generator with the trailing edge opened as published.

python bench/foil_naca.py WAKELAB > bench/foil_naca.json
"""
import json
import sys

import numpy as np

sys.path.insert(0, sys.argv[1])
from wakelab import geometry as g  # noqa: E402

CODES = "0006 0012 1408 2412 4412 6409 23012 24112 22015 25121".split()
N = 41


def ordinates(code):
    t = int(code[-2:]) / 100
    make = g.naca4 if len(code) == 4 else g.naca5
    p = make(code, N)
    x = g._stations(N)
    upper, lower = p[:N][::-1], p[N - 1:]
    half = np.hypot(*(upper - lower).T) / 2
    # the normal of the mean line does not depend on the thickness
    thin = make(code[:-2] + "50", N)
    n = thin[:N][::-1] - thin[N - 1:]
    n[0] = n[1]
    n /= np.hypot(*n.T)[:, None] + (np.arange(N) == N - 1)[:, None]
    mean = (upper + lower) / 2
    n[-1] = end(code)
    half[-1] = 5 * t * (0.2969 - 0.1260 - 0.3516 + 0.2843 - 0.1036)
    half += 5 * t * 0.0021 * x**4
    u, l = mean + half[:, None] * n, mean - half[:, None] * n
    return np.concatenate([u[::-1], l[1:]])


def end(code):
    if len(code) == 4:
        m, p = int(code[0]) / 100, int(code[1]) / 10
        slope = -2 * m / (1 - p) if m else 0.0
    else:
        p, r, k1 = g._MEAN_LINES[code[:3]]
        slope = -k1 / 6 * r**3
        if code[2] == "1":
            k = (3 * (r - p) ** 2 - r**3) / (1 - r) ** 3
            slope = k1 / 6 * (3 * k * (1 - r) ** 2 - k * (1 - r) ** 3 - r**3)
    a = np.arctan(slope)
    return -np.sin(a), np.cos(a)


json.dump({c: ordinates(c).tolist() for c in CODES}, sys.stdout)
