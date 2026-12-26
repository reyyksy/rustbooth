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

  function drawCoverImage(ctx, img, x, y, w, h, fit = "cover") {
    const iw = img.naturalWidth || img.videoWidth || img.width;
    const ih = img.naturalHeight || img.videoHeight || img.height;
    if (!iw || !ih) return;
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
    return new Promise((resolve, reject) => {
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

  /**
   * Renders the photo composition canvas (strip / grid / creative layout).
   * `photos`: array of HTMLImageElement / HTMLCanvasElement (may contain nulls for placeholder mode).
   */
  function renderPhotoCanvas(targetCanvas, spec, photos = [], options = {}) {
    const cw = Math.max(200, Math.round(spec.canvas.width));
    const ch = Math.max(200, Math.round(spec.canvas.height));
    targetCanvas.width = cw;
    targetCanvas.height = ch;
    const ctx = targetCanvas.getContext("2d");
    ctx.clearRect(0, 0, cw, ch);

    // 1. Background
    if (spec.canvas.background_end) {
      const grad = ctx.createLinearGradient(0, 0, 0, ch);
      grad.addColorStop(0, spec.canvas.background || "#FAF9F5");
      grad.addColorStop(1, spec.canvas.background_end);
      ctx.fillStyle = grad;
    } else {
      ctx.fillStyle = spec.canvas.background || "#FAF9F5";
    }
    if (spec.canvas.corner_radius && spec.canvas.corner_radius > 0) {
      roundedRectPath(ctx, 0, 0, cw, ch, spec.canvas.corner_radius);
      ctx.fill();
    } else {
      ctx.fillRect(0, 0, cw, ch);
    }

    const filterCss = getFilterCss(options.filter || "none");

    // 2. Photo Slots
    const slots = spec.slots || [];
    slots.forEach((slot, idx) => {
      const x = Number(slot.x) || 0;
      const y = Number(slot.y) || 0;
      const w = Number(slot.width) || 300;
      const h = Number(slot.height) || 300;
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
        drawCoverImage(ctx, photo, -w / 2, -h / 2, w, h, slot.fit || "cover");
        ctx.filter = "none";
      } else {
        // Clean studio placeholder for editor / empty slots
        ctx.fillStyle = "#2A2825";
        ctx.fillRect(-w / 2, -h / 2, w, h);
        ctx.fillStyle = "#7D786E";
        ctx.font = `600 ${Math.max(16, Math.round(Math.min(w, h) * 0.08))}px system-ui, sans-serif`;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(slot.label || `Slot ${idx + 1}`, 0, 0);
      }
      ctx.restore();

      // Highlight selected slot in Template Editor
      if (options.selectedSlotIndex === idx) {
        ctx.strokeStyle = "#D97757";
        ctx.lineWidth = 6;
        ctx.setLineDash([12, 8]);
        roundedRectPath(ctx, -w / 2, -h / 2, w, h, rad);
        ctx.stroke();
        ctx.setLineDash([]);
      }

      ctx.restore();
    });

    // 3. Canvas Border
    const bw = Number(spec.canvas.border_width) || 0;
    if (bw > 0 && spec.canvas.border_color) {
      ctx.save();
      ctx.strokeStyle = spec.canvas.border_color;
      ctx.lineWidth = bw;
      ctx.strokeRect(bw / 2, bw / 2, cw - bw, ch - bw);
      ctx.restore();
    }

    // 4. Optional PNG/SVG Overlay Frame
    if (options.overlayImg) {
      ctx.save();
      ctx.drawImage(options.overlayImg, 0, 0, cw, ch);
      ctx.restore();
    }

    // 5. Optional Logo
    if (options.logoImg && spec.logo) {
      ctx.save();
      ctx.globalAlpha = spec.logo.opacity ?? 1.0;
      ctx.drawImage(
        options.logoImg,
        Number(spec.logo.x) || 0,
        Number(spec.logo.y) || 0,
        Number(spec.logo.width) || 120,
        Number(spec.logo.height) || 120
      );
      ctx.restore();
    }

    // 6. Text Elements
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

    // 7. Editor guide for QR position when single-sheet preview mode is on
    if (options.showPrintQrGuide && spec.print && spec.print.show_qr && (spec.print.copies || 1) === 1) {
      const p = spec.print;
      const sx = cw / p.paper_width_mm;
      const sy = ch / p.paper_height_mm;
      const qw = p.qr_size_mm * sx;
      const qh = p.qr_size_mm * sy;
      let qx = p.qr_x_mm * sx;
      if (p.qr_position_mode === "bottom-center") qx = (cw - qw) / 2;
      const qy = p.qr_y_mm * sy;
      ctx.save();
      ctx.fillStyle = "rgba(217, 119, 87, 0.16)";
      ctx.strokeStyle = "#D97757";
      ctx.lineWidth = 4;
      ctx.setLineDash([8, 6]);
      ctx.fillRect(qx, qy, qw, qh);
      ctx.strokeRect(qx, qy, qw, qh);
      ctx.setLineDash([]);
      ctx.fillStyle = "#D97757";
      ctx.font = `700 ${Math.max(16, Math.round(qw * 0.18))}px system-ui, sans-serif`;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("QR VPS", qx + qw / 2, qy + qh / 2);
      ctx.restore();
    }

    return targetCanvas;
  }

  /**
   * Renders the final Print Sheet combining the rendered strip/grid canvas with
   * the VPS-generated QR Code (and duplicating for Dual Strip 4R!).
   */
  function renderPrintSheetCanvas(targetCanvas, spec, stripSource, qrImage, options = {}) {
    const p = spec.print || {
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
    };

    // 200 DPI gives crisp 800x1200 px for 4R, super fast upload & sharp thermal/inkjet prints
    const dpi = options.dpi || 240;
    const mmToPx = (mm) => (mm / 25.4) * dpi;
    const pw = Math.round(mmToPx(p.paper_width_mm));
    const ph = Math.round(mmToPx(p.paper_height_mm));

    targetCanvas.width = pw;
    targetCanvas.height = ph;
    const ctx = targetCanvas.getContext("2d");

    ctx.fillStyle = p.background || "#FFFFFF";
    ctx.fillRect(0, 0, pw, ph);

    const copies = Math.max(1, Math.min(4, Number(p.copies) || 1));
    const margin = mmToPx(Number(p.margin_mm) || 0);
    const gap = mmToPx(Number(p.gap_mm) || 0);
    const copyW = (pw - margin * 2 - gap * (copies - 1)) / copies;
    const copyH = ph - margin * 2;

    for (let c = 0; c < copies; c++) {
      const ox = margin + c * (copyW + gap);
      const oy = margin;

      // Draw rendered photo strip/grid inside this copy zone
      drawCoverImage(ctx, stripSource, ox, oy, copyW, copyH, "contain");

      // Stamp VPS-generated QR Code per copy!
      if (p.show_qr) {
        const qrSize = mmToPx(Number(p.qr_size_mm) || 16);
        let qx;
        if (copies > 1) {
          // Position QR relative to each strip copy when printing dual strips
          if (p.qr_position_mode === "bottom-center") {
            qx = ox + (copyW - qrSize) / 2;
          } else {
            qx = ox + copyW - qrSize - mmToPx(3);
          }
        } else {
          if (p.qr_position_mode === "bottom-center") {
            qx = (pw - qrSize) / 2;
          } else if (p.qr_position_mode === "bottom-right") {
            qx = pw - qrSize - mmToPx(4.5);
          } else {
            qx = mmToPx(Number(p.qr_x_mm) || 0);
          }
        }
        const qy = copies > 1
          ? oy + mmToPx(Number(p.qr_y_mm) || (p.paper_height_mm - p.qr_size_mm - 5.5))
          : mmToPx(Number(p.qr_y_mm) || (p.paper_height_mm - p.qr_size_mm - 6));

        // Crisp white quiet-zone plate behind QR
        const pad = mmToPx(1.1);
        ctx.save();
        ctx.fillStyle = "#FFFFFF";
        ctx.shadowColor = "rgba(0,0,0,0.12)";
        ctx.shadowBlur = 8;
        roundedRectPath(ctx, qx - pad, qy - pad, qrSize + pad * 2, qrSize + pad * 2, mmToPx(1.4));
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
          ctx.font = `600 ${Math.round(qrSize * 0.16)}px system-ui, sans-serif`;
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillText("QR VPS", qx + qrSize / 2, qy + qrSize / 2);
        }
        ctx.restore();

        // Footer label directly beneath QR
        if (p.footer_text) {
          const fy = p.footer_y_mm ? mmToPx(p.footer_y_mm) : qy + qrSize + pad + mmToPx(2.2);
          ctx.save();
          ctx.fillStyle = p.footer_color || "#3F3D39";
          ctx.font = `600 ${Math.round(mmToPx(copies > 1 ? 2.1 : 2.35))}px system-ui, sans-serif`;
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillText(p.footer_text, qx + qrSize / 2, Math.min(ph - mmToPx(1.6), fy));
          ctx.restore();
        }
      }

      if (p.show_session_code && options.sessionCode) {
        ctx.save();
        ctx.fillStyle = p.footer_color || "#5F5B53";
        ctx.font = `500 ${Math.round(mmToPx(1.9))}px ui-monospace, monospace`;
        ctx.textAlign = copies > 1 ? "center" : "left";
        const sx = copies > 1 ? ox + copyW / 2 : ox + mmToPx(5);
        ctx.fillText(`#${options.sessionCode}`, sx, ph - mmToPx(2.0));
        ctx.restore();
      }
    }

    // Cut guide line between dual copies
    if (p.show_cut_guide && copies > 1) {
      ctx.save();
      ctx.strokeStyle = "rgba(120, 115, 108, 0.55)";
      ctx.lineWidth = Math.max(1.5, mmToPx(0.25));
      ctx.setLineDash([mmToPx(2.2), mmToPx(1.6)]);
      for (let c = 1; c < copies; c++) {
        const cx = margin + c * copyW + (c - 0.5) * gap;
        ctx.beginPath();
        ctx.moveTo(cx, 0);
        ctx.lineTo(cx, ph);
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

  window.RBRenderer = {
    FILTERS,
    getFilterCss,
    loadImage,
    renderPhotoCanvas,
    renderPrintSheetCanvas,
    canvasToBlob,
  };
})();
