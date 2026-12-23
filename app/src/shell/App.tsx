import { useEffect, type CSSProperties } from 'react';
import { redo, undo } from '../model/store';
import { SectionDialogs } from '../sections/SectionDialogs';
import { clamp } from '../ui/format';
import { MenuHost, openMenu } from '../ui/Menu';
import { Splitter } from '../ui/Splitter';
import { prefs, usePref } from '../ui/theme';
import { Dock } from './Dock';
import { exportItems } from './exports';
import { openFiles, openProject, saveProject } from './files';
import { Inspector } from './Inspector';
import { Outline } from './Outline';
import { StatusBar } from './StatusBar';
import { Toolbar } from './Toolbar';
import { Viewport } from './Viewport';

function nudge(key: 'left' | 'right' | 'dock', by: number, lo: number, hi: number) {
  prefs.set((p) => ({ ...p, [key]: clamp(p[key] + by, lo, hi) }));
}

function typing(e: KeyboardEvent) {
  const el = e.target as HTMLElement;
  return el.tagName === 'INPUT' && !(el as HTMLInputElement).readOnly;
}

export function App() {
  const left = usePref('left');
  const right = usePref('right');
  const dock = usePref('dock');

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || typing(e)) return;
      const k = e.key.toLowerCase();
      if (k === 'z' && !e.shiftKey) undo();
      else if (k === 'y' || (k === 'z' && e.shiftKey)) redo();
      else if (k === 's') void saveProject();
      else if (k === 'o') void openProject();
      else return;
      e.preventDefault();
    };
    addEventListener('keydown', key);
    return () => removeEventListener('keydown', key);
  }, []);

  return (
    <div
      className="app"
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault();
        void openFiles([...e.dataTransfer.files]);
      }}
    >
      <Toolbar onExport={(at) => openMenu(exportItems(), at)} />
      <div className="work" style={{ '--left': `${left}px`, '--right': `${right}px`, '--dock': `${dock}px` } as CSSProperties}>
        <Outline />
        <Splitter dir="col" onMove={(d) => nudge('left', d, 150, 440)} />
        <div className="centre">
          <Viewport />
          <Splitter dir="row" onMove={(d) => nudge('dock', -d, 90, innerHeight - 220)} />
          <Dock />
        </div>
        <Splitter dir="col" onMove={(d) => nudge('right', -d, 230, 560)} />
        <Inspector />
      </div>
      <StatusBar />
      <SectionDialogs />
      <MenuHost />
    </div>
  );
}
