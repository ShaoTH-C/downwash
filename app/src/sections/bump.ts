// The curve runs from the upper trailing edge around the nose, so the place counts from the nose:
// a bump at the nose goes over to the other side, any other stays on its own.
export function bump(x: ArrayLike<number>, cp: ArrayLike<number>, at: number, by: number, width = 0.05): number[] {
  const xs = Array.from(x);
  const nose = xs.indexOf(Math.min(...xs));
  const place = (i: number) => (i < nose ? xs[i] - xs[nose] : xs[nose] - xs[i]);
  return Array.from(cp, (v, i) => v + by * Math.exp(-(((place(i) - place(at)) / width) ** 2)));
}
