# Architecture

One program for a small aircraft, from the section to the flight: edit an airfoil, put it on a wing, get the polars,
fly it, then look at the 3D flow. It runs as a static web page. The Windows program is the same page in a WebView2 shell.

```
crates/                 numerics, Rust; serde, and nalgebra for one Schur form
  model/                the project document: foils, aircraft, studies
  num/                  dense LU, eigenvalues, splines, integrators
  foil/                 read, generate, edit sections
  viscous/              section polars: vortex panels + integral boundary layer, network estimate
  lift/                 aircraft geometry, vortex lattice with section polars, source-doublet panels
  motion/               mass, trim, derivatives, modes, rigid-body flight, unsteady lattice with a free wake
  formats/              XFLR5, AVL, STL, STEP, CSV
  wasm/                 the calls the page makes
  cli/                  the same calls from a terminal
tunnel/                 3D lattice Boltzmann on WebGPU, TypeScript and WGSL, no user interface
app/                    the page: React, three.js
desktop/                Tauri shell
bench/                  one script per table, reference data with sources
```

## How the parts talk

- The **project document** (`crates/model`, mirrored in `app/src/model/types.ts`) is plain JSON and the only thing that is saved.
  Everything else is computed from it.
- The page calls the numerics through `app/src/engine`: a pool of web workers, each with its own copy of the WASM module.
  A call is `{fn, args}`, the answer is JSON plus typed arrays, long calls stream partial answers. No shared memory, because
  GitHub Pages does not send the headers for it.
- A result is keyed by a hash of the inputs it depends on. When the geometry changes, results that used it turn stale;
  cheap ones run again by themselves, expensive ones (tunnel, unsteady wake) wait for the button.
- The tunnel and the 3D view share one `GPUDevice`. The tunnel writes velocity, pressure and Q into 3D textures, the view samples
  them, nothing goes through the CPU except forces.

## Section solver

Linear-vorticity panels with a stream function, two-equation integral boundary layers with lag, e^N transition, solved together
by Newton (the method of XFOIL; formulation after Fidkowski 2022, whose `mfoil` is MIT). NeuralFoil's network (MIT) gives an
instant estimate while a shape is dragged and fills the points where the coupled solver finds no solution.

Wing analyses never ask the user for polars first. They collect the Reynolds range and lift range they need, compute the missing
section polars in the worker pool and go on.

## Aircraft solver

- Vortex lattice on the camber surfaces, all surfaces coupled, angular rates and control deflections as extra right-hand sides,
  induced drag from the Trefftz plane.
- Section polars come in strip by strip: the local angle of attack is corrected until the lattice and the polar agree on the lift.
  That gives profile drag and a stall.
- A fuselage is a slender body in the wash of the lattice, with cross-flow drag and friction.
- Source-doublet panels on the real surface, fuselage included, for the pressure on both sides.

## Dynamics

- Mass, centre of gravity and inertia from the mass list and the structure weight.
- Trim, stability and control derivatives, linear modes on both axes with their flying-qualities level.
- Rigid-body flight with the nonlinear lattice: stick inputs, discrete gusts, turbulence.
- Unsteady lattice with a free wake: pitching, plunging, gust entry, start-up, and the free-flying aircraft in its own wake.

## Tunnel

D3Q19 lattice Boltzmann with a Smagorinsky subgrid model, two lattices (read one, write the other), 16-bit populations where the GPU has them.
Walls are cut links with their exact distance to the triangles (interpolated bounce-back), so a trailing edge thinner than a cell still counts,
and the force is the momentum exchanged over the same links. Where the wall layer is thinner than a cell, the cells at the wall follow a power-law
profile (Werner and Wengle) and the momentum that takes is the friction. Nested grids, each twice as fine, around the aircraft and its near wake.
The box stays aligned with the aircraft: angle of attack and sideslip turn the stream, pitching runs in the frame of the body, a gust travels through the box.

Every result carries checks (cells per chord and thickness, relaxation time, lattice Mach number, wall distance, blockage, room ahead and behind,
averaging time, drift) and the verdict is the worst of them.

Measured in Chrome 159 on an RTX 4060 laptop, 16 bit: 2139 million cell updates per second at 6 million cells, 2335 at 14 million.

## Axes, units, signs

- Geometry: x aft, y to the right wing tip, z up, origin at the root leading edge of the main wing. Metres, kilograms, seconds.
- Angles are degrees in the document and in the page, radians inside the numerics.
- alpha nose up, beta wind from the right, both positive.
- Lift and drag in wind axes. Rolling moment right wing down, pitching moment nose up, yawing moment nose right, all positive,
  about the centre of gravity, made dimensionless with span, mean aerodynamic chord and wing area.
- Elevator and flap positive with the trailing edge down, aileron positive rolls right, rudder positive with the trailing edge left.
- Flight dynamics use body axes: x forward, y right, z down.
