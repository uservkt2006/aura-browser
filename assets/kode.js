// Mengambil skrip yang didaftarkan sebagai teks (bukan berkas) dari ekstensinya, lalu menjalankannya.
(() => {
  if (globalThis.__auraKode) return;
  Object.defineProperty(globalThis, '__auraKode', { value: true });
  const at = (when, f) => {
    if (when === 'document_start' || document.readyState === 'complete') return f();
    if (when === 'document_end') return document.readyState === 'loading' ? document.addEventListener('DOMContentLoaded', f, { once: true }) : f();
    addEventListener('load', f, { once: true });
  };
  const p = chrome.runtime.connect({ name: 'aura-skrip' });
  p.onMessage.addListener(m => {
    if (!m?.auraSkrip) return;
    p.disconnect();
    for (const s of m.auraSkrip) at(s.runAt, () => s.code.forEach(c => __auraSkrip.run(s.main, c)));
  });
})();
