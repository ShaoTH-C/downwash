"""Answers of mfoil for the tests. python mfoil_reference.py path/to/mfoil_ref.py stages|closures|NACA [out dir]"""
import json
import sys
import types
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import numpy as np

source = Path(sys.argv[1]).read_text(encoding="utf-8")
# two slopes that change the way to the solution but not the solution: half of d exp(-20 h) in get_damp, a misspelt name in get_cteq
for wrong, right in [("+9*Hmi**2-1*np.exp", "+9*Hmi**2-2*np.exp"), ("Hk, HK_U = 1.05", "Hk, Hk_U = 1.05")]:
    assert wrong in source
    source = source.replace(wrong, right)
mf = types.ModuleType("mfoil_ref")
exec(source, mf.__dict__)
out = Path(sys.argv[3]) if len(sys.argv) > 3 else Path(__file__).parent / "../tests"


def plain(v):
    if isinstance(v, dict):
        return {k: plain(x) for k, x in v.items()}
    if isinstance(v, (list, tuple)):
        return [plain(x) for x in v]
    if isinstance(v, np.ndarray):
        return plain(v.tolist())
    if isinstance(v, (float, np.floating)):
        return float(f"{v:.16g}")
    if isinstance(v, (np.integer, np.bool_)):
        return int(v)
    return v


def write(name, v):
    (out / name).write_text(json.dumps(plain(v), separators=(",", ":")))


def make(naca, npanel, alpha, re, ma):
    m = mf.mfoil(naca=naca, npanel=npanel)
    m.param.doplot = False
    m.param.verb = 0
    m.setoper(alpha=alpha, Re=re, Ma=ma)
    return m


def stage(naca, alpha, re, ma, matrix):
    m = make(naca, 59, alpha, re, ma)
    d = dict(naca=naca, alpha=alpha, reynolds=re, mach=ma, nodes=m.foil.x.T, s=m.foil.s)
    mf.solve_inviscid(m)
    d["inviscid"] = dict(gamma=m.isol.gamref, cl=m.post.cl, cm=m.post.cm)
    m.oper.viscous = True
    mf.init_thermo(m)
    mf.build_wake(m)
    mf.stagpoint_find(m)
    mf.identify_surfaces(m)
    mf.set_wake_gap(m)
    mf.calc_ue_m(m)
    d["wake"] = dict(x=m.wake.x.T, t=m.wake.t.T, s=m.wake.s, ue=m.isol.uewiref, gap=m.vsol.wgap)
    if matrix:
        d["ue_sigma"] = m.vsol.ue_sigma
    mf.init_boundary_layer(m)
    d["start"] = dict(u=m.glob.U.T.copy(), turb=m.vsol.turb.copy())
    mf.stagpoint_move(m)
    d["moved"] = dict(u=m.glob.U.T.copy(), istag=list(m.isol.Istag), xi=m.isol.xi.copy(), sstag_ue=m.isol.sstag_ue.copy())
    m.glob.realloc = True
    mf.build_glob_sys(m)
    n = m.glob.Nsys
    probe = np.sin(1.0 + 0.7 * np.arange(4 * n))
    d["residual"] = dict(r=m.glob.R.reshape(-1, 3).copy(), slope=(m.glob.R_U @ probe).reshape(-1, 3))
    mf.calc_force(m)
    mf.solve_glob(m)
    d["step"] = m.glob.dU.T.copy()
    mf.update_state(m)
    m.glob.realloc = False
    mf.stagpoint_move(m)
    mf.update_transition(m)
    d["next"] = dict(u=m.glob.U.T.copy(), turb=m.vsol.turb.copy(), istag=list(m.isol.Istag))
    mf.solve_coupled(m)
    mf.calc_force(m)
    p = m.post
    d["end"] = dict(converged=m.glob.conv, u=m.glob.U.T, cl=p.cl, cd=p.cd, cm=p.cm, cdf=p.cdf, xtr=m.vsol.Xt[:, 1], cp=p.cp)
    return d


def closures():
    rng = np.random.default_rng(4)
    names = ["get_Hk", "get_Hs", "get_Hss", "get_de", "get_Us", "get_cteq", "get_cttr", "get_cf", "get_cDi", "get_damp", "get_Ret", "get_Mach2"]
    rows = []
    for ma in (0.0, 0.4):
        m = make("0012", 19, 0, 5e5, ma)
        mf.init_thermo(m)
        for k in range(45):
            p = mf.copy.deepcopy(m.param)
            p.turb, p.wake = [(False, False), (True, False), (True, True)][k % 3]
            h = rng.uniform(1.01, 1.6) if p.wake else rng.uniform(1.2, 7.0)
            th = 10 ** rng.uniform(-4.3, -2.3)
            u = np.array([th, h * th, rng.uniform(0.01, 0.2) if p.turb else rng.uniform(0, 9.5), rng.uniform(0.3, 1.5)])
            row = dict(mach=ma, turb=p.turb, wake=p.wake, u=u, f={})
            for name in names:
                if p.wake and name in ("get_damp", "get_cttr"):
                    continue
                v, v_u = getattr(mf, name)(u.copy(), mf.copy.deepcopy(p))
                row["f"][name[4:]] = [v, *np.asarray(v_u, float)]
            u2 = u * rng.uniform(0.85, 1.2, 4)
            x = np.array([0.3, 0.31])
            r, r_u, r_x = mf.residual_station(p, x, np.stack((u, u2), axis=-1), np.array([0.1, 0.05]) * th * p.wake)
            row.update(u2=u2, r=r, r_u=r_u, r_x=r_x)
            rows.append(row)
    return rows


def polar(naca):
    m = make(naca, 199, 0, 1e6, 0)
    nodes, s = m.foil.x.T.copy(), m.foil.s.copy()
    points = []
    for re in (2e5, 1e6, 3e6):
        for alpha in (-3, 0, 2, 5, 8):
            m = make(naca, 199, alpha, re, 0.0)
            try:
                m.solve()
                p = m.post
                points.append(dict(alpha=alpha, reynolds=re, converged=m.glob.conv, cl=p.cl, cd=p.cd, cm=p.cm, cdf=p.cdf, xtr=m.vsol.Xt[:, 1]))
            except Exception as e:
                points.append(dict(alpha=alpha, reynolds=re, converged=False, error=repr(e)))
            print(naca, plain(points[-1]), flush=True)
            write(f"mfoil_{naca}.json", dict(naca=naca, nodes=nodes, s=s, points=points))


what = sys.argv[2]
if what == "stages":
    write("stages.json", [stage("2412", 2.0, 1e6, 0.0, True), stage("4412", 4.0, 2e5, 0.3, False), stage("0012", 7.0, 5e5, 0.0, False)])
elif what == "closures":
    write("closures.json", closures())
elif what == "arc":
    for path in out.glob("mfoil_*.json"):
        table = json.loads(path.read_text())
        table["s"] = make(table["naca"], 199, 0, 1e6, 0).foil.s
        write(path.name, table)
else:
    polar(what)
