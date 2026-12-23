# tunnel

Air around a triangle mesh on the graphics card: a D3Q19 lattice Boltzmann solver in WGSL, driven from TypeScript.

```ts
import { createTunnel, verdict } from 'tunnel';

const tunnel = await createTunnel(device, {
  parts: [{ positions, normals, indices }], speed: 12, viscosity: 1.46e-5, density: 1.225, alpha: 4, beta: 0,
  reference: { area: 0.24, span: 1.2, mac: 0.2, at: [0.05, 0, 0] }, cells: 6e6, half: true,
});
while (tunnel.t < 0.3) await tunnel.advance(12);
const { mean, drift } = await tunnel.forces();
console.log(mean.CL, mean.CD, verdict(await tunnel.checks()));
```

x points aft, y to the right, z up, in metres. Parts are closed, triangles counter-clockwise from outside.

- nested grids, up to five, each twice as fine as the one around it
- walls on cut links with interpolated bounce-back, forces by momentum exchange
- power-law wall function above a Reynolds number of 5000, `walls: 'resolved'` turns it off
- half models, endless sections (`slab`), pitching (`pitch`) and one-minus-cosine gusts (`wind`)
- velocity, pressure and Q as 3D textures, mean pressure per vertex, lines of smoke
- 16 bit populations where the card has `shader-f16`
- `checks()` says what the grid does not support, each with its value and limits

`node test/run.mjs vortex` runs one check in headless Chrome, `node ../bench/tunnel.mjs bodies` a set of them.

Limits: Mach number 0.12 in the lattice, so no compressibility. The layer at the wall is turbulent from the nose. The body does not deform.
