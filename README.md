<div align="center">

# Downwash

Airfoils, wings, flight dynamics and 3D flow for small aircraft, in the browser.

[Open it](https://shaoth-c.github.io/downwash/) | [How it works](ARCHITECTURE.md)

<img src="docs/img/tunnel.png" width="900" alt="tip vortices behind a two metre glider at 6 degrees, 5.7 million cells">

</div>

One page that goes from a section to a flying aircraft. Edit an airfoil and its polar follows the handle.
Change span, sweep, dihedral or twist and the lift distribution follows. Look at the modes, fly through a
gust, then run the flow around the same aircraft on the graphics card.

<table>
<tr>
<td width="50%"><img src="docs/img/section.png" alt="section editor with polars at three Reynolds numbers"></td>
<td width="50%"><img src="docs/img/wing.png" alt="wing with its lift distribution and station table"></td>
</tr>
<tr>
<td width="50%"><img src="docs/img/modes.png" alt="modes of the glider with root locus"></td>
<td width="50%"><img src="docs/img/flight.png" alt="flight through a gust, replayed in 3D"></td>
</tr>
</table>

## What it does

### Sections

- NACA 4-digit, 5-digit and modified sections, 2150 sections of the UIUC database built in, Selig and Lednicer files by drop or paste
- thickness, camber, nose radius, trailing edge gap, flaps, blends, B-spline control points, inverse design from the pressure curve
- polars from panels coupled with integral boundary layers, the method of XFOIL, and a network estimate that keeps up with a moving handle

### Aircraft

- wings, tails, fins and fuselages from a table of stations: span, chord, sweep, dihedral, twist, section, control surfaces
- vortex lattice with the section polars in every strip, and a source-doublet panel method
- polars at a fixed speed, in level flight and trimmed, glide performance

### Dynamics

- mass, centre of gravity, neutral point and static margin
- trim, stability and control derivatives, modes with their MIL-F-8785C levels, root locus over speed
- flight in six degrees of freedom with control inputs, gusts and turbulence
- an unsteady lattice with a free wake for pitching, plunging and gusts

### Flow

- D3Q19 lattice Boltzmann on WebGPU with nested grids, walls cut from the triangles of the aircraft
- vortices, slices, streamlines, surface pressure and forces while it runs, in the same 3D view as the aircraft
- every result carries checks on grid, wall, domain and averaging, with a verdict

### Files

- XFLR5 plane XML in and out, AVL input, STL, section and polar text files

## Run it

Node, Rust with the `wasm32-unknown-unknown` target, `wasm-bindgen` 0.2.130 and `wasm-opt`:

```bash
npm install
npm run wasm -w app     # the numerics, Rust to WebAssembly
npm run build -w app
npm run serve -w app    # http://127.0.0.1:4173/
```

The same numerics from a terminal:

```bash
cargo run -p cli -- foil 2412 --re 2e5 --alpha -4:12:0.5
cargo run -p cli -- polar crates/model/fixtures/glider.json
cargo run -p cli -- modes crates/model/fixtures/glider.json
```

## How it works

The numerics are Rust, compiled to WebAssembly and run in a pool of workers. The flow solver is WGSL on the
same `GPUDevice` that draws the aircraft, so fields go from the solver to the screen without leaving the card.
[ARCHITECTURE.md](ARCHITECTURE.md) has the methods, axes and units.

## Checks

| | reference | result |
|---|---|---|
| section solver, 43 cases of three sections at Re 2e5 to 3e6 | [mfoil](https://websites.umich.edu/~kfid/codes.html) | cl and cd to 4e-10 |
| E387 and SD7037 from Re 1e5 | XFOIL 6.99 | cl within 0.011, cd within 2 % |
| lift slope of the Warren 12 wing | 2.743 per rad | +0.15 % |
| lift, moment, damping and control derivatives of one geometry | AVL 3.40 | within 1.4 % |
| modes of the Boeing 747 | Etkin and Reid | within 0.4 % |
| short period, phugoid, roll and Dutch roll of the glider | AVL 3.40 | 4.5 %, 0.9 %, 0.1 %, 3.5 % |
| sudden start and harmonic motion of a wing of large aspect ratio | Wagner, Theodorsen | within 2.4 %, 3.1 % |
| sphere at Re 100 and 300, drag and shedding frequency | 1.09; 0.656, 0.137 | 1.106; 0.667, 0.133 |
| flat plate of aspect ratio 2 at Re 300, 10 to 40 degrees | Taira and Colonius (2009) | lift and drag within 10 % |
| flow solver, 6 and 14 million cells, RTX 4060 laptop, Chrome | | 2139 and 2335 million cell updates per second |

`bench/` has the scripts behind these numbers.

- A browser with WebGPU: current Chrome or Edge.
- Trim and modes are those of gliding flight.
- At Reynolds numbers around 1e5 the flow solver gives lift within about 10 %; its drag there is a trend.

## Credits

The section solver is a port of [mfoil](https://websites.umich.edu/~kfid/codes.html) by Krzysztof Fidkowski (MIT). The estimate is the network of
[NeuralFoil](https://github.com/peterdsharpe/NeuralFoil) by Peter Sharpe (MIT). Section coordinates come from the
[UIUC Airfoil Coordinates Database](https://m-selig.ae.illinois.edu/ads/coord_database.html) of Michael Selig.

[MIT](LICENSE)
