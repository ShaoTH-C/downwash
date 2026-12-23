import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import './app.css';
import wasmUrl from './engine/pkg/wasm_bg.wasm?url';
import { useSpace } from './model/idb';
import { App } from './shell/App';
import { getGpu } from './view/gpu';

// the adapter takes its time on a cold browser: ask before anything is drawn
void getGpu();
// kept results belong to one build of the engine
void useSpace(wasmUrl);

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
