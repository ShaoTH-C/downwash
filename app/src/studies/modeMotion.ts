import type { ModeAnswer } from './modes';

// largest angle of the picture and largest way, in spans
const SWING = (12 * Math.PI) / 180;
const REACH = 0.07;
const LOOP = 8;

// Motion of a linear mode: angles in flight axes, the way in geometry axes (x aft, z up).
// States u v w p q r phi theta: speeds over the flight speed, radians; the way follows from the speeds: sideways v + V psi, down w - V theta.
export function modeMotion(mode: Pick<ModeAnswer, 're' | 'im' | 'shape'>, speed: number, span: number) {
  const c = (k: number) => new Complex(mode.shape[2 * k], mode.shape[2 * k + 1]);
  const root = new Complex(mode.re, mode.im);
  const [u, v, w] = [0, 1, 2].map((k) => c(k).times(speed));
  const [r, phi, theta] = [5, 6, 7].map(c);
  const psi = r.over(root);
  const ways = [u.over(root), v.plus(psi.times(speed)).over(root), w.minus(theta.times(speed)).over(root)];
  const angles = [phi, theta, psi];
  const turn = Math.max(...angles.map((a) => a.abs()));
  const scale = turn > 1e-9 ? SWING / turn : 1;
  const way = Math.max(...ways.map((a) => a.abs())) * scale;
  const shrink = way > REACH * span ? (REACH * span) / way : 1;
  // what is shown of the motion: three periods, or until it has died to a thirtieth, or grown e-fold
  const fades = mode.re < 0 ? 3.5 / -mode.re : mode.re > 0 ? 1 / mode.re : Infinity;
  const whole = Math.min(mode.im ? (3 * 2 * Math.PI) / Math.abs(mode.im) : Infinity, fades, 600);
  // played in 2.5 to 8 seconds: a roll mode of a tenth of a second in slow motion, a spiral of minutes fast
  const loop = Math.min(LOOP, Math.max(2.5, whole));
  const rate = whole / loop;
  return {
    length: loop,
    at(time: number) {
      const wall = time % loop;
      const t = wall * rate;
      // it starts from rest, so the end of one loop and the start of the next meet
      const ease = Math.min(1, wall / 0.3);
      const grow = Math.exp(Math.max(-6, Math.min(1.5, mode.re * t))) * ease * ease * (3 - 2 * ease);
      const turned = new Complex(Math.cos(mode.im * t), Math.sin(mode.im * t));
      const now = (a: Complex, k: number) => a.times(turned).re * grow * k;
      const [roll, pitch, yaw] = angles.map((a) => now(a, scale));
      const [ahead, right, down] = ways.map((a) => now(a, scale * shrink));
      return { roll, pitch, yaw, way: [-ahead, right, -down] as [number, number, number] };
    },
  };
}

class Complex {
  constructor(public re: number, public im: number) {}

  abs() {
    return Math.hypot(this.re, this.im);
  }

  plus(o: Complex) {
    return new Complex(this.re + o.re, this.im + o.im);
  }

  minus(o: Complex) {
    return new Complex(this.re - o.re, this.im - o.im);
  }

  times(o: Complex | number) {
    return typeof o === 'number' ? new Complex(this.re * o, this.im * o) : new Complex(this.re * o.re - this.im * o.im, this.re * o.im + this.im * o.re);
  }

  over(o: Complex) {
    const n = o.re * o.re + o.im * o.im || 1e-12;
    return new Complex((this.re * o.re + this.im * o.im) / n, (this.im * o.re - this.re * o.im) / n);
  }
}
