/* IndexedDB Offline Queue for RustBooth
 * Stores raw photos, final rendered strip, GIF, and metadata so offline sessions
 * are NEVER lost and can sync + receive a VPS-generated QR when back online.
 */
(function () {
  const DB_NAME = "rustbooth_offline_db";
  const DB_VERSION = 1;
  const STORE_NAME = "pending_sessions";

  function openDB() {
    return new Promise((resolve, reject) => {
      if (!window.indexedDB) {
        return reject(new Error("IndexedDB tidak didukung browser ini."));
      }
      const req = indexedDB.open(DB_NAME, DB_VERSION);
      req.onupgradeneeded = (e) => {
        const db = e.target.result;
        if (!db.objectStoreNames.contains(STORE_NAME)) {
          db.createObjectStore(STORE_NAME, { keyPath: "local_id" });
        }
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => reject(req.error);
    });
  }

  async function savePending(record) {
    const db = await openDB();
    return new Promise((resolve, reject) => {
      const tx = db.transaction(STORE_NAME, "readwrite");
      tx.objectStore(STORE_NAME).put({
        ...record,
        saved_at: record.saved_at || new Date().toISOString(),
        retries: record.retries || 0,
      });
      tx.oncomplete = () => resolve(record.local_id);
      tx.onerror = () => reject(tx.error);
    });
  }

  async function listPending() {
    try {
      const db = await openDB();
      return new Promise((resolve, reject) => {
        const tx = db.transaction(STORE_NAME, "readonly");
        const req = tx.objectStore(STORE_NAME).getAll();
        req.onsuccess = () => resolve(req.result || []);
        req.onerror = () => reject(req.error);
      });
    } catch {
      return [];
    }
  }

  async function deletePending(localId) {
    const db = await openDB();
    return new Promise((resolve, reject) => {
      const tx = db.transaction(STORE_NAME, "readwrite");
      tx.objectStore(STORE_NAME).delete(localId);
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
    });
  }

  async function countPending() {
    const items = await listPending();
    return items.length;
  }

  window.RBOffline = {
    savePending,
    listPending,
    deletePending,
    countPending,
  };
})();
