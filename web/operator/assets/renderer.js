/* Shared Canvas Renderer for RustBooth Capture Studio & Template Editor
 * Pure client-side HTML5 Canvas rendering — keeps VPS CPU free!
 */
(function () {
  const FILTERS = {
    none: { label: "Asli", css: "none" },
    bw: { label: "Hitam Putih", css: "grayscale(1) contrast(1.08)" },
    warm: { label: "Warm Film", css: "sepia(0.22) saturate(1.14) contrast(1.04) brightness(1.02)" },
    vintage: { label: "Vintage", css: "sepia(0.38) contrast(0.94) brightness(1.04) saturate(0.88)" },
    crisp: { label: "Crisp Studio", css: "contrast(1.12) saturate(1.06) brightness(1.03)" },
    cool: { label: "Cool Minimal", css: "hue-rotate(-8deg) saturate(0.92) contrast(1.06) brightness(1.02)" },
  };

  function getFilterCss(name) {
    return (FILTERS[name] && FILTERS[name].css) || "none";
  }

  function roundedRectPath(ctx, x, y, w, h, r) {
    const radius = Math.max(0, Math.min(r || 0, Math.min(w, h) / 2));
    ctx.beginPath();
    ctx.moveTo(x + radius, y);
    ctx.arcTo(x + w, y, x + w, y + h, radius);
    ctx.arcTo(x + w, y + h, x, y + h, radius);
    ctx.arcTo(x, y + h, x, y, radius);
    ctx.arcTo(x, y, x + w, y, radius);
    ctx.closePath();
  }

  function drawImageFitted(ctx, img, x, y, w, h, fit = "cover") {
    const iw = img.naturalWidth || img.videoWidth || img.width;
    const ih = img.naturalHeight || img.videoHeight || img.height;
    if (!iw || !ih) return;
    if (fit === "fill") {
      ctx.drawImage(img, x, y, w, h);
      return;
    }
    const scale = fit === "contain"
      ? Math.min(w / iw, h / ih)
      : Math.max(w / iw, h / ih);
    const dw = iw * scale;
    const dh = ih * scale;
    const dx = x + (w - dw) / 2;
    const dy = y + (h - dh) / 2;
    ctx.drawImage(img, dx, dy, dw, dh);
  }

  function loadImage(url) {
    return new Promise((resolve) => {
      if (!url) return resolve(null);
      const img = new Image();
      img.crossOrigin = "anonymous";
      img.onload = () => resolve(img);
      img.onerror = () => resolve(null);
      img.src = url;
    });
  }

  function formatTokens(text, opts = {}) {
    const today = new Date().toLocaleDateString("id-ID", {
      day: "2-digit",
      month: "short",
      year: "numeric",
    });
    return String(text || "")
      .replaceAll("{event}", opts.eventName || "RustBooth Session")
      .replaceAll("{date}", opts.dateText || today)
      .replaceAll("{session_code}", opts.sessionCode || "");
  }

  function drawOverlay(ctx, img, cw, ch, canvasSpec) {
    if (!img) return;
    ctx.save();
    const op = canvasSpec.overlay_opacity;
    ctx.globalAlpha = op !== undefined && op !== null ? Math.max(0, Math.min(1, Number(op))) : 1.0;
    const fit = canvasSpec.overlay_fit || "fill";
    if (fit === "cover" || fit === "contain") {
      ctx.beginPath();
      ctx.rect(0, 0, cw, ch);
      ctx.clip();
      drawImageFitted(ctx, img, 0, 0, cw, ch, fit);
    } else {
      ctx.drawImage(img, 0, 0, cw, ch);
    }
    ctx.restore();
  }

  /**
   * Computes optimal rows x cols grid for printing N copies on a paper sheet.
   */
  function computePrintGrid(paperW, paperH, margin, gap, copies, srcW, srcH) {
    const n = Math.max(1, Math.min(8, Math.round(Number(copies) || 1)));
    const availW = Math.max(1, paperW - margin * 2);
    const availH = Math.max(1, paperH - margin * 2);
    const ratio = (srcW > 0 && srcH > 0) ? (srcW / srcH) : 0.667;

    if (n === 1) {
      return { cols: 1, rows: 1, cellW: availW, cellH: availH, copies: 1 };
    }
    // Classic side-by-side preference for 2 copies when strip/portrait fits better
    let best = { cols: n, rows: 1, area: 0, cellW: availW / n, cellH: availH };
    for (let cols = 1; cols <= n; cols++) {
      const rows = Math.ceil(n / cols);
      const cellW = (availW - gap * (cols - 1)) / cols;
      const cellH = (availH - gap * (rows - 1)) / rows;
      if (cellW <= 0 || cellH <= 0) continue;
      let drawW = cellW;
      let drawH = drawW / ratio;
      if (drawH > cellH) {
        drawH = cellH;
        drawW = drawH * ratio;
      }
      const area = drawW * drawH;
      if (area > best.area) {
        best = { cols, rows, area, cellW, cellH };
      }
    }
    return { cols: best.cols, rows: best.rows, cellW: best.cellW, cellH: best.cellH, copies: n };
  }

  function createSamplePhoto(index) {
    const palettes = [
      ["#3A2D28", "#C86D51", "#F2C6A0"],
      ["#21333B", "#4F7D8B", "#C6E2E9"],
      ["#2E2A3B", "#7B689B", "#E1D5F2"],
      ["#2A3628", "#5E8058", "#CFE0CA"],
      ["#3B2D33", "#A4647B", "#F0D1DB"],
      ["#332F25", "#9B8654", "#ECE1C5"],
    ];
    const p = palettes[index % palettes.length];
    const c = document.createElement("canvas");
    c.width = 640;
    c.height = 480;
    const ctx = c.getContext("2d");
    const g = ctx.createLinearGradient(0, 0, 640, 480);
    g.addColorStop(0, p[0]);
    g.addColorStop(0.55, p[1]);
    g.addColorStop(1, p[2]);
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, 640, 480);

    // Subtle portrait silhouette
    ctx.fillStyle = "rgba(255,255,255,0.22)";
    ctx.beginPath();
    ctx.arc(320, 175, 76, 0, Math.PI * 2);
    ctx.fill();
    ctx.beginPath();
    ctx.ellipse(320, 415, 165, 145, 0, Math.PI, Math.PI * 2);
    ctx.fill();

    ctx.fillStyle = "rgba(255,255,255,0.88)";
    ctx.font = "700 44px system-ui, sans-serif";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(`CONTOH ${index + 1}`, 320, 410);
    return c;
  }

  /**
   * Renders the photo composition canvas (strip / grid / creative layout).
   * Respects canvas.overlay_layer ("under" draws overlay beneath photos; "over" above photos).
   */
  function renderPhotoCanvas(targetCanvas, spec, photos = [], options = {}) {
    const cw = Math.max(200, Math.round(spec.canvas.width || 600));
    const ch = Math.max(200, Math.round(spec.canvas.height || 1800));
    targetCanvas.width = cw;
    targetCanvas.height = ch;
    const ctx = targetCanvas.getContext("2d");
    ctx.clearRect(0, 0, cw, ch);

    const hasCornerRadius = spec.canvas.corner_radius && Number(spec.canvas.corner_radius) > 0;
    ctx.save();
    if (hasCornerRadius) {
      roundedRectPath(ctx, 0, 0, cw, ch, Number(spec.canvas.corner_radius));
      ctx.clip();
    }

    // 1. Background
    if (spec.canvas.background_end) {
      const grad = ctx.createLinearGradient(0, 0, 0, ch);
      grad.addColorStop(0, spec.canvas.background || "#FAF9F5");
      grad.addColorStop(1, spec.canvas.background_end);
      ctx.fillStyle = grad;
    } else {
      ctx.fillStyle = spec.canvas.background || "#FAF9F5";
    }
    ctx.fillRect(0, 0, cw, ch);

    const overlayLayer = (spec.canvas.overlay_layer === "under") ? "under" : "over";

    // 2. Overlay UNDER photos (background artwork / frame beneath photos)
    if (options.overlayImg && overlayLayer === "under") {
      drawOverlay(ctx, options.overlayImg, cw, ch, spec.canvas);
    }

    const filterCss = getFilterCss(options.filter || "none");

    // 3. Photo Slots (in exact array order!)
    const slots = spec.slots || [];
    slots.forEach((slot, idx) => {
      const x = Number(slot.x) || 0;
      const y = Number(slot.y) || 0;
      const w = Math.max(10, Number(slot.width) || 300);
      const h = Math.max(10, Number(slot.height) || 300);
      const rot = (Number(slot.rotation) || 0) * (Math.PI / 180);
      const rad = Number(slot.radius) || 0;
      const frameW = Number(slot.frame_width) || 0;

      ctx.save();
      const cx = x + w / 2;
      const cy = y + h / 2;
      ctx.translate(cx, cy);
      if (rot) ctx.rotate(rot);

      // Optional outer polaroid / frame stroke
      if (frameW > 0 && slot.frame_color) {
        ctx.fillStyle = slot.frame_color;
        ctx.shadowColor = "rgba(0,0,0,0.16)";
        ctx.shadowBlur = 18;
        ctx.shadowOffsetY = 8;
        roundedRectPath(ctx, -w / 2 - frameW, -h / 2 - frameW, w + frameW * 2, h + frameW * 2.4, Math.max(4, rad + 2));
        ctx.fill();
        ctx.shadowColor = "transparent";
      }

      // Clip photo area
      roundedRectPath(ctx, -w / 2, -h / 2, w, h, rad);
      ctx.save();
      ctx.clip();

      const photo = photos[idx] || null;
      if (photo) {
        ctx.filter = filterCss;
        drawImageFitted(ctx, photo, -w / 2, -h / 2, w, h, slot.fit || "cover");
        ctx.filter = "none";
      } else {
        // Studio placeholder showing exact shot order number
        ctx.fillStyle = "#2A2825";
        ctx.fillRect(-w / 2, -h / 2, w, h);
        ctx.strokeStyle = "rgba(255,255,255,0.1)";
        ctx.lineWidth = 2;
        ctx.strokeRect(-w / 2 + 1, -h / 2 + 1, w - 2, h - 2);
        const fontSize = Math.max(18, Math.round(Math.min(w, h) * 0.13));
        ctx.fillStyle = "#D97757";
        ctx.font = `700 ${Math.round(fontSize * 1.1)}px system-ui, sans-serif`;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(`#${idx + 1}`, 0, -fontSize * 0.35);
        ctx.fillStyle = "#A9A398";
        ctx.font = `600 ${Math.max(14, Math.round(fontSize * 0.55))}px system-ui, sans-serif`;
        ctx.fillText(slot.label || `Foto ${idx + 1}`, 0, fontSize * 0.6);
      }
      ctx.restore();

      ctx.restore();
    });

    // 4. Overlay OVER photos (PNG/SVG cutout frame on top of photos)
    if (options.overlayImg && overlayLayer === "over") {
      drawOverlay(ctx, options.overlayImg, cw, ch, spec.canvas);
    }

    // 5. Canvas Border
    const bw = Number(spec.canvas.border_width) || 0;
    if (bw > 0 && spec.canvas.border_color) {
      ctx.save();
      ctx.strokeStyle = spec.canvas.border_color;
      ctx.lineWidth = bw;
      if (hasCornerRadius) {
        roundedRectPath(ctx, bw / 2, bw / 2, cw - bw, ch - bw, Math.max(0, Number(spec.canvas.corner_radius) - bw / 2));
        ctx.stroke();
      } else {
        ctx.strokeRect(bw / 2, bw / 2, cw - bw, ch - bw);
      }
      ctx.restore();
    }

    // 6. Optional Logo
    if (options.logoImg && spec.logo) {
      ctx.save();
      ctx.globalAlpha = spec.logo.opacity ?? 1.0;
      ctx.drawImage(
        options.logoImg,
        Number(spec.logo.x) || 0,
        Number(spec.logo.y) || 0,
        Math.max(10, Number(spec.logo.width) || 120),
        Math.max(10, Number(spec.logo.height) || 120)
      );
      ctx.restore();
    }

    // 7. Text Elements
    (spec.texts || []).forEach((t) => {
      ctx.save();
      const rendered = formatTokens(t.text, options);
      ctx.fillStyle = t.color || "#1A1918";
      ctx.font = `${t.weight || "600"} ${Number(t.size) || 24}px ${t.font || "system-ui, sans-serif"}`;
      ctx.textAlign = t.align || "center";
      ctx.textBaseline = "middle";
      if ("letterSpacing" in ctx && t.letter_spacing) {
        ctx.letterSpacing = `${t.letter_spacing}px`;
      }
      ctx.fillText(rendered, Number(t.x) || cw / 2, Number(t.y) || 60);
      ctx.restore();
    });

    ctx.restore();

    // 8. Editor guide for QR position when single-sheet preview mode is on
    if (options.showPrintQrGuide && spec.print && spec.print.show_qr && (Number(spec.print.copies) || 1) === 1) {
      const p = spec.print;
      const sx = cw / (Number(p.paper_width_mm) || 101.6);
      const sy = ch / (Number(p.paper_height_mm) || 152.4);
      const qw = (Number(p.qr_size_mm) || 18) * sx;
      const qh = qw;
      let qx;
      if (p.qr_position_mode === "bottom-center") qx = (cw - qw) / 2;
      else if (p.qr_position_mode === "bottom-right") qx = cw - qw - 4.5 * sx;
      else qx = (Number(p.qr_x_mm) || 0) * sx;
      const qy = (Number(p.qr_y_mm) || (Number(p.paper_height_mm) - Number(p.qr_size_mm) - 6)) * sy;
      ctx.save();
      ctx.fillStyle = "rgba(217, 119, 87, 0.16)";
      ctx.strokeStyle = "#D97757";
      ctx.lineWidth = Math.max(2, Math.round(cw * 0.004));
      ctx.setLineDash([8, 6]);
      ctx.fillRect(qx, qy, qw, qh);
      ctx.strokeRect(qx, qy, qw, qh);
      ctx.setLineDash([]);
      ctx.fillStyle = "#D97757";
      ctx.font = `700 ${Math.max(14, Math.round(qw * 0.19))}px system-ui, sans-serif`;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("QR VPS", qx + qw / 2, qy + qh / 2);
      ctx.restore();
    }

    return targetCanvas;
  }

  /**
   * Renders the final Print Sheet combining the CLEAN rendered strip/grid canvas
   * (no baked QR!) with the VPS-generated QR Code (and up to 8 copies in optimal grid).
   */
  function renderPrintSheetCanvas(targetCanvas, spec, stripSource, qrImage, options = {}) {
    const p = Object.assign({
      paper_width_mm: 101.6,
      paper_height_mm: 152.4,
      copies: 1,
      show_qr: true,
      qr_size_mm: 18,
      qr_x_mm: 76,
      qr_y_mm: 128,
      qr_position_mode: "bottom-right",
      background: "#FFFFFF",
      footer_text: "Scan QR",
      footer_color: "#3F3D39",
      show_cut_guide: false,
      show_session_code: true,
      margin_mm: 0,
      gap_mm: 0,
    }, spec.print || {});

    const dpi = options.dpi || 240;
    const mmToPx = (mm) => (Number(mm) / 25.4) * dpi;
    const paperW = Math.max(20, Number(p.paper_width_mm) || 101.6);
    const paperH = Math.max(20, Number(p.paper_height_mm) || 152.4);
    const pw = Math.round(mmToPx(paperW));
    const ph = Math.round(mmToPx(paperH));

    targetCanvas.width = pw;
    targetCanvas.height = ph;
    const ctx = targetCanvas.getContext("2d");

    ctx.fillStyle = p.background || "#FFFFFF";
    ctx.fillRect(0, 0, pw, ph);

    const marginMm = Math.max(0, Number(p.margin_mm) || 0);
    const gapMm = Math.max(0, Number(p.gap_mm) || 0);
    const srcW = stripSource.width || spec.canvas.width || 600;
    const srcH = stripSource.height || spec.canvas.height || 1800;

    const grid = computePrintGrid(paperW, paperH, marginMm, gapMm, p.copies, srcW, srcH);
    const margin = mmToPx(marginMm);
    const gap = mmToPx(gapMm);
    const cellW = mmToPx(grid.cellW);
    const cellH = mmToPx(grid.cellH);

    for (let i = 0; i < grid.copies; i++) {
      const col = i % grid.cols;
      const row = Math.floor(i / grid.cols);
      const ox = margin + col * (cellW + gap);
      const oy = margin + row * (cellH + gap);

      // Draw clean strip/grid copy centered inside cell
      drawImageFitted(ctx, stripSource, ox, oy, cellW, cellH, "contain");

      // Stamp VPS-generated QR Code per copy!
      if (p.show_qr) {
        const scaleFactor = grid.rows > 1 ? Math.min(1, grid.cellH / (paperH - marginMm * 2)) : 1;
        const qrSizeMm = Math.max(6, (Number(p.qr_size_mm) || 16) * scaleFactor);
        const qrSize = mmToPx(qrSizeMm);
        let qx;
        let qy;
        if (grid.copies > 1) {
          if (p.qr_position_mode === "bottom-center") {
            qx = ox + (cellW - qrSize) / 2;
          } else if (p.qr_position_mode === "custom") {
            const relX = Math.max(0, Math.min(grid.cellW - qrSizeMm, (Number(p.qr_x_mm) || 0) * (grid.cellW / paperW)));
            qx = ox + mmToPx(relX);
          } else {
            qx = ox + cellW - qrSize - mmToPx(2.8);
          }
          const relY = p.qr_y_mm != null
            ? Math.min(grid.cellH - qrSizeMm - 2.5, (Number(p.qr_y_mm) / paperH) * grid.cellH)
            : (grid.cellH - qrSizeMm - 4.5);
          qy = oy + Math.max(0, mmToPx(relY));
        } else {
          if (p.qr_position_mode === "bottom-center") {
            qx = (pw - qrSize) / 2;
          } else if (p.qr_position_mode === "bottom-right") {
            qx = pw - qrSize - mmToPx(4.5);
          } else {
            qx = mmToPx(Number(p.qr_x_mm) || 0);
          }
          qy = mmToPx(p.qr_y_mm != null ? Number(p.qr_y_mm) : (paperH - qrSizeMm - 6));
        }

        const pad = mmToPx(Math.max(0.7, 1.1 * scaleFactor));
        ctx.save();
        ctx.fillStyle = "#FFFFFF";
        ctx.shadowColor = "rgba(0,0,0,0.14)";
        ctx.shadowBlur = 8;
        roundedRectPath(ctx, qx - pad, qy - pad, qrSize + pad * 2, qrSize + pad * 2, mmToPx(1.2));
        ctx.fill();
        ctx.shadowColor = "transparent";

        if (qrImage) {
          ctx.imageSmoothingEnabled = false;
          ctx.drawImage(qrImage, qx, qy, qrSize, qrSize);
          ctx.imageSmoothingEnabled = true;
        } else {
          ctx.fillStyle = "#F0EDE5";
          ctx.fillRect(qx, qy, qrSize, qrSize);
          ctx.strokeStyle = "#C8C3B8";
          ctx.lineWidth = 2;
          ctx.strokeRect(qx, qy, qrSize, qrSize);
          ctx.fillStyle = "#5F5B53";
          ctx.font = `700 ${Math.max(10, Math.round(qrSize * 0.17))}px system-ui, sans-serif`;
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillText("QR VPS", qx + qrSize / 2, qy + qrSize / 2);
        }
        ctx.restore();

        // Footer label directly beneath QR
        if (p.footer_text) {
          const defaultFy = qy + qrSize + pad + mmToPx(2.0 * scaleFactor);
          const fy = (grid.copies === 1 && p.footer_y_mm)
            ? mmToPx(Number(p.footer_y_mm))
            : defaultFy;
          ctx.save();
          ctx.fillStyle = p.footer_color || "#3F3D39";
          ctx.font = `600 ${Math.max(8, Math.round(mmToPx((grid.copies > 1 ? 1.9 : 2.3) * scaleFactor)))}px system-ui, sans-serif`;
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillText(p.footer_text, qx + qrSize / 2, Math.min(oy + cellH - mmToPx(1.2), fy));
          ctx.restore();
        }
      }

      if (p.show_session_code && options.sessionCode) {
        ctx.save();
        ctx.fillStyle = p.footer_color || "#5F5B53";
        ctx.font = `500 ${Math.max(8, Math.round(mmToPx(1.8)))}px ui-monospace, monospace`;
        ctx.textAlign = grid.copies > 1 ? "center" : "left";
        const sx = grid.copies > 1 ? ox + cellW / 2 : ox + mmToPx(4.5);
        ctx.fillText(`#${options.sessionCode}`, sx, oy + cellH - mmToPx(1.8));
        ctx.restore();
      }
    }

    // Cut guides between columns and rows
    if (p.show_cut_guide && grid.copies > 1) {
      ctx.save();
      ctx.strokeStyle = "rgba(110, 106, 100, 0.65)";
      ctx.lineWidth = Math.max(1.5, mmToPx(0.25));
      ctx.setLineDash([mmToPx(2.2), mmToPx(1.6)]);
      for (let c = 1; c < grid.cols; c++) {
        const cx = margin + c * cellW + (c - 0.5) * gap;
        ctx.beginPath();
        ctx.moveTo(cx, 0);
        ctx.lineTo(cx, ph);
        ctx.stroke();
      }
      for (let r = 1; r < grid.rows; r++) {
        const cy = margin + r * cellH + (r - 0.5) * gap;
        ctx.beginPath();
        ctx.moveTo(0, cy);
        ctx.lineTo(pw, cy);
        ctx.stroke();
      }
      ctx.restore();
    }

    return targetCanvas;
  }

  function canvasToBlob(canvas, format = "png", quality = 0.92) {
    return new Promise((resolve) => {
      const mime = format === "jpeg" || format === "jpg" ? "image/jpeg" : "image/png";
      canvas.toBlob((blob) => resolve(blob), mime, quality);
    });
  }

  /**
   * Prints strictly the sheet image using an isolated hidden iframe so the
   * operator HTML/sidebar/buttons are NEVER printed.
   */
  function printSheetImage(imageSrc, paperWidthMm = 101.6, paperHeightMm = 152.4, title = "RustBooth Print") {
    return new Promise((resolve) => {
      const w = Number(paperWidthMm) || 101.6;
      const h = Number(paperHeightMm) || 152.4;
      const existing = document.getElementById("rb-print-iframe");
      if (existing) existing.remove();

      const iframe = document.createElement("iframe");
      iframe.id = "rb-print-iframe";
      iframe.style.cssText = "position:fixed;right:0;bottom:0;width:0;height:0;border:0;opacity:0;pointer-events:none;";
      document.body.appendChild(iframe);

      const safeTitle = String(title || "RustBooth Print").replace(/[<>&"]/g, "");
      const doc = iframe.contentDocument || iframe.contentWindow.document;
      doc.open();
      doc.write(`<!doctype html>
<html>
<head>
  <meta charset="utf-8" />
  <title>${safeTitle}</title>
  <style>
    @page { size: ${w}mm ${h}mm; margin: 0; }
    html, body {
      margin: 0 !important;
      padding: 0 !important;
      width: ${w}mm;
      height: ${h}mm;
      background: #FFFFFF !important;
      overflow: hidden;
    }
    img {
      display: block;
      width: ${w}mm;
      height: ${h}mm;
      object-fit: contain;
      page-break-inside: avoid;
      break-inside: avoid;
    }
  </style>
</head>
<body>
  <img id="sheet-img" src="${imageSrc}" alt="Print Sheet" />
</body>
</html>`);
      doc.close();

      const img = doc.getElementById("sheet-img");
      const triggerPrint = () => {
        setTimeout(() => {
          try {
            iframe.contentWindow.focus();
            iframe.contentWindow.print();
          } catch {}
          setTimeout(() => {
            iframe.remove();
            resolve(true);
          }, 1200);
        }, 120);
      };

      if (img.complete) {
        triggerPrint();
      } else {
        img.onload = triggerPrint;
        img.onerror = () => {
          iframe.remove();
          resolve(false);
        };
      }
    });
  }

  window.RBRenderer = {
    FILTERS,
    getFilterCss,
    loadImage,
    computePrintGrid,
    createSamplePhoto,
    renderPhotoCanvas,
    renderPrintSheetCanvas,
    canvasToBlob,
    printSheetImage,
  };
})();
