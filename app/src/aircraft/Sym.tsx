export function Sym({ text }: { text: string }) {
  const [base, sub] = text.split('_');
  return <span className="sym">{base}{sub && <sub>{sub}</sub>}</span>;
}
