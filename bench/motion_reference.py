"""Wagner's and Kuessner's functions from Theodorsen's, for tests/common/waves.rs."""
import numpy as np
from scipy.integrate import trapezoid
from scipy.special import hankel2

k = np.concatenate([np.linspace(1e-9, 2, 400001), np.linspace(2, 400, 2000001)[1:]])
a, b = hankel2(1, k), hankel2(0, k)
tail = ((a / (a + 1j * b)).real - 0.5) / k
tail[0] = tail[1]


def wagner(s):
    return 0.5 + 2 / np.pi * trapezoid(tail * np.sin(k * s), k)


grid = np.linspace(0, 16, 321)
table = np.array([wagner(s) for s in grid])


# thin airfoil: circulation answers to the part of the chord inside the gust, plus the added mass of that part
def kuessner(s):
    t = np.linspace(0, np.arccos(max(1 - s, -1)), 2001)
    lag = np.interp(s - 1 + np.cos(t), grid, table)
    return trapezoid(lag * (1 - np.cos(t)), t) / np.pi + (np.sqrt(s * (2 - s)) / np.pi if s < 2 else 0)


for chords in (0.25, 0.5, 1, 2, 3, 4, 8):
    print(f"[{chords}, {wagner(2 * chords):.4f}, {kuessner(2 * chords):.4f}],")
