const STORE = 'results';
let space = '';
let db: Promise<IDBDatabase> | null = null;

function open(): Promise<IDBDatabase> {
  db ??= new Promise((resolve, reject) => {
    const req = indexedDB.open('downwash', 1);
    req.onupgradeneeded = () => req.result.createObjectStore(STORE);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
  return db;
}

// results of another build of the engine are dropped
export async function useSpace(name: string) {
  space = `${name}:`;
  if (typeof indexedDB === 'undefined') return;
  const store = (await open()).transaction(STORE, 'readwrite').objectStore(STORE);
  const req = store.openKeyCursor();
  req.onsuccess = () => {
    const c = req.result;
    if (!c) return;
    if (!String(c.key).startsWith(space)) store.delete(c.key);
    c.continue();
  };
}

export async function get(key: string): Promise<unknown> {
  if (typeof indexedDB === 'undefined') return undefined;
  const store = (await open()).transaction(STORE).objectStore(STORE);
  return new Promise((resolve) => {
    const req = store.get(space + key);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => resolve(undefined);
  });
}

export async function put(key: string, value: unknown) {
  if (typeof indexedDB === 'undefined') return;
  (await open()).transaction(STORE, 'readwrite').objectStore(STORE).put(value, space + key);
}
