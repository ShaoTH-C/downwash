import { useT } from '../i18n';
import { aircraftOf, useProject } from '../model/store';

export function useControlNames(aircraft: string): (id: string) => string {
  const t = useT();
  const all = aircraftOf(useProject(), aircraft)?.surfaces.flatMap((s) => s.controls) ?? [];
  return (id) => {
    const role = all.find((c) => c.id === id)?.role;
    if (!role) return id;
    return all.filter((c) => c.role === role).length > 1 ? `${t(`term.${role}`)} ${id}` : t(`term.${role}`);
  };
}
