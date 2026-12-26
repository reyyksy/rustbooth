(async function () {
  const parts = window.location.pathname.split("/").filter(Boolean);
  const token = parts[1] || "";
  const title = document.getElementById("g-title");
  const sub = document.getElementById("g-sub");
  const content = document.getElementById("g-content");
  const btnAll = document.getElementById("btn-download-all");
  const hint = document.getElementById("g-hint");

  function esc(str) {
    return String(str ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function labelFor(f) {
    if (f.kind === "final") return "Hasil Bingkai";
    if (f.kind === "print") return "Lembar Cetak + QR";
    if (f.kind === "gif") return "GIF Animasi";
    if (f.kind === "raw") return f.filename;
    return f.filename;
  }

  function triggerDownload(url, filename) {
    const a = document.createElement("a");
    a.href = url;
    a.download = filename || "";
    a.rel = "noopener";
    a.style.display = "none";
    document.body.appendChild(a);
    a.click();
    setTimeout(() => a.remove(), 1200);
  }

  try {
    const res = await fetch(`/p/${encodeURIComponent(token)}/meta`);
    if (!res.ok) {
      const data = await res.json().catch(() => ({}));
      throw new Error(data.error || "Sesi tidak ditemukan atau sudah kedaluwarsa.");
    }
    const meta = await res.json();
    title.textContent = meta.event_name || `Sesi #${meta.gallery_token || token}`;
    const files = meta.files || [];
    sub.textContent = `${meta.template_name || "RustBooth"} · Kode #${meta.gallery_token || token} · ${files.length} file`;

    if (!files.length) {
      content.innerHTML = `<div class="err">Belum ada file foto pada sesi ini.</div>`;
      return;
    }

    btnAll.hidden = false;
    hint.hidden = files.length <= 1;

    btnAll.addEventListener("click", async () => {
      if (btnAll.disabled) return;
      btnAll.disabled = true;
      const original = `Unduh Semua (${files.length} File)`;
      for (let i = 0; i < files.length; i++) {
        const f = files[i];
        const dlUrl = f.download_url || `${f.url}?download=1`;
        btnAll.textContent = `Mengunduh ${i + 1}/${files.length}...`;
        triggerDownload(dlUrl, `rustbooth-${token}-${f.filename}`);
        if (i < files.length - 1) {
          await new Promise((r) => setTimeout(r, 450));
        }
      }
      btnAll.textContent = "Semua Diunduh!";
      setTimeout(() => {
        btnAll.textContent = original;
        btnAll.disabled = false;
      }, 2200);
    });
    btnAll.textContent = `Unduh Semua (${files.length} File)`;

    content.innerHTML = `<div class="grid">${files.map((f) => `
      <article class="card">
        <img src="${esc(f.url)}" alt="${esc(f.filename)}" loading="lazy" />
        <a class="btn btn-ghost" href="${esc(f.download_url || (f.url + "?download=1"))}" download="${esc(`rustbooth-${token}-${f.filename}`)}">Unduh ${esc(labelFor(f))}</a>
      </article>
    `).join("")}</div>`;
  } catch (err) {
    title.textContent = "Galeri Tidak Tersedia";
    sub.textContent = "";
    content.innerHTML = `<div class="err">${esc(err.message)}</div>`;
  }
})();
