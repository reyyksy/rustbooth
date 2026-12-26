/* Pure-JS Zero-Dependency GIF89a Animated Encoder for RustBooth
 * Builds a standards-compliant looping GIF using a 256-color balanced palette
 * (6x6x6 RGB cube + 40 neutral grayscale ramp for crisp skin tones & B&W filters)
 * and variable-width LZW compression with Netscape 2.0 looping.
 */
(function () {
  function buildGlobalPalette() {
    const palette = new Uint8Array(256 * 3);
    let idx = 0;
    // 216 web-cube RGB colors (6 levels each: 0, 51, 102, 153, 204, 255)
    for (let r = 0; r < 6; r++) {
      for (let g = 0; g < 6; g++) {
        for (let b = 0; b < 6; b++) {
          palette[idx++] = r * 51;
          palette[idx++] = g * 51;
          palette[idx++] = b * 51;
        }
      }
    }
    // 40 neutral grayscale entries for smooth shading & B&W photos
    for (let i = 0; i < 40; i++) {
      const v = Math.round((i / 39) * 255);
      palette[idx++] = v;
      palette[idx++] = v;
      palette[idx++] = v;
    }
    return palette;
  }

  const GLOBAL_PALETTE = buildGlobalPalette();

  // Map RGBA pixel to nearest palette index quickly
  function nearestColorIndex(r, g, b) {
    // Fast check if pixel is near-neutral grayscale
    const max = Math.max(r, g, b);
    const min = Math.min(r, g, b);
    if (max - min <= 10) {
      const lum = Math.round(0.299 * r + 0.587 * g + 0.114 * b);
      const gi = Math.round((lum / 255) * 39);
      return 216 + Math.min(39, Math.max(0, gi));
    }
    const ri = Math.min(5, Math.max(0, Math.round(r / 51)));
    const gi = Math.min(5, Math.max(0, Math.round(g / 51)));
    const bi = Math.min(5, Math.max(0, Math.round(b / 51)));
    return ri * 36 + gi * 6 + bi;
  }

  function lzwEncode(indices, minCodeSize) {
    const clearCode = 1 << minCodeSize;
    const eoiCode = clearCode + 1;
    let codeSize = minCodeSize + 1;
    let nextCode = eoiCode + 1;

    // Bit packer into GIF sub-blocks (max 255 bytes each)
    const blocks = [];
    let currentBlock = new Uint8Array(255);
    let blockPos = 0;
    let curByte = 0;
    let curBits = 0;

    function pushByte(b) {
      currentBlock[blockPos++] = b & 0xff;
      if (blockPos === 255) {
        blocks.push(255);
        for (let i = 0; i < 255; i++) blocks.push(currentBlock[i]);
        blockPos = 0;
      }
    }

    function writeCode(code) {
      curByte |= code << curBits;
      curBits += codeSize;
      while (curBits >= 8) {
        pushByte(curByte & 0xff);
        curByte >>= 8;
        curBits -= 8;
      }
    }

    // Use flat Int32 dictionary keyed by (prefix << 8) | suffix
    const dictSize = 4096;
    const dictKey = new Int32Array(dictSize);
    const dictVal = new Int16Array(dictSize);
    const hashSize = 8192;
    const hashSlot = new Int16Array(hashSize);

    function resetTable() {
      hashSlot.fill(-1);
      codeSize = minCodeSize + 1;
      nextCode = eoiCode + 1;
    }

    function findEntry(prefix, k) {
      const key = (prefix << 8) | k;
      let h = ((key * 2654435761) >>> 19) & (hashSize - 1);
      while (hashSlot[h] !== -1) {
        const slot = hashSlot[h];
        if (dictKey[slot] === key) return dictVal[slot];
        h = (h + 1) & (hashSize - 1);
      }
      return -1;
    }

    function insertEntry(prefix, k, code) {
      const key = (prefix << 8) | k;
      let h = ((key * 2654435761) >>> 19) & (hashSize - 1);
      while (hashSlot[h] !== -1) {
        h = (h + 1) & (hashSize - 1);
      }
      dictKey[code] = key;
      dictVal[code] = code;
      hashSlot[h] = code;
    }

    resetTable();
    writeCode(clearCode);

    if (indices.length > 0) {
      let prefix = indices[0];
      for (let i = 1; i < indices.length; i++) {
        const k = indices[i];
        const found = findEntry(prefix, k);
        if (found !== -1) {
          prefix = found;
        } else {
          writeCode(prefix);
          if (nextCode < 4096) {
            insertEntry(prefix, k, nextCode);
            if (nextCode === (1 << codeSize) && codeSize < 12) {
              codeSize++;
            }
            nextCode++;
          } else {
            writeCode(clearCode);
            resetTable();
          }
          prefix = k;
        }
      }
      writeCode(prefix);
    }

    writeCode(eoiCode);
    if (curBits > 0) pushByte(curByte & 0xff);
    if (blockPos > 0) {
      blocks.push(blockPos);
      for (let i = 0; i < blockPos; i++) blocks.push(currentBlock[i]);
    }
    blocks.push(0); // block terminator
    return blocks;
  }

  function encodeAnimatedGIF(frames, width, height, delayMs = 550) {
    const out = [];
    const writeByte = (b) => out.push(b & 0xff);
    const writeU16 = (v) => {
      out.push(v & 0xff);
      out.push((v >> 8) & 0xff);
    };
    const writeStr = (s) => {
      for (let i = 0; i < s.length; i++) out.push(s.charCodeAt(i) & 0xff);
    };

    // Header GIF89a
    writeStr("GIF89a");
    // Logical Screen Descriptor
    writeU16(width);
    writeU16(height);
    writeByte(0xf7); // GCT flag=1, color res=7 (8-bit), sort=0, GCT size=7 (256 colors)
    writeByte(0);    // bg color index
    writeByte(0);    // pixel aspect ratio

    // Global Color Table (256 * 3 bytes)
    for (let i = 0; i < GLOBAL_PALETTE.length; i++) writeByte(GLOBAL_PALETTE[i]);

    // Netscape 2.0 Application Extension for infinite looping
    writeByte(0x21); writeByte(0xff); writeByte(0x0b);
    writeStr("NETSCAPE2.0");
    writeByte(0x03); writeByte(0x01);
    writeU16(0); // loop forever
    writeByte(0x00);

    const delayCs = Math.max(2, Math.round(delayMs / 10)); // centiseconds
    const indexed = new Uint8Array(width * height);

    for (let f = 0; f < frames.length; f++) {
      const rgba = frames[f];
      for (let p = 0, pi = 0; pi < indexed.length; p += 4, pi++) {
        // Quick ordered 2x2 subtle dither to avoid harsh banding on skin tones
        const x = pi % width;
        const y = (pi / width) | 0;
        const d = ((x & 1) * 2 + (y & 1) - 1.5) * 4;
        const r = Math.min(255, Math.max(0, rgba[p] + d));
        const g = Math.min(255, Math.max(0, rgba[p + 1] + d));
        const b = Math.min(255, Math.max(0, rgba[p + 2] + d));
        indexed[pi] = nearestColorIndex(r, g, b);
      }

      // Graphic Control Extension
      writeByte(0x21); writeByte(0xf9); writeByte(0x04);
      writeByte(0x04); // disposal = restore none (do not dispose)
      writeU16(delayCs);
      writeByte(0x00); // transparent color index
      writeByte(0x00);

      // Image Descriptor
      writeByte(0x2c);
      writeU16(0); writeU16(0);
      writeU16(width); writeU16(height);
      writeByte(0x00); // no local color table

      // LZW min code size = 8
      writeByte(0x08);
      const lzw = lzwEncode(indexed, 8);
      for (let i = 0; i < lzw.length; i++) out.push(lzw[i]);
    }

    // GIF Trailer
    writeByte(0x3b);
    return new Uint8Array(out);
  }

  /**
   * Takes an array of HTMLImageElement / HTMLCanvasElement frames, resizes them
   * to targetWidth maintaining aspect ratio, and returns a Blob (image/gif).
   */
  async function createGIFBlob(sources, targetWidth = 480, delayMs = 550, filterCss = "none") {
    if (!sources || sources.length === 0) return null;
    const first = sources[0];
    const sw = first.naturalWidth || first.width || 640;
    const sh = first.naturalHeight || first.height || 480;
    const width = Math.max(160, Math.min(800, Math.round(targetWidth)));
    const height = Math.max(120, Math.round((sh / sw) * width));

    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d", { willReadFrequently: true });

    const frameBuffers = [];
    for (const src of sources) {
      ctx.save();
      ctx.fillStyle = "#141413";
      ctx.fillRect(0, 0, width, height);
      ctx.filter = filterCss && filterCss !== "none" ? filterCss : "none";
      const iw = src.naturalWidth || src.width;
      const ih = src.naturalHeight || src.height;
      // Cover-crop into target frame
      const scale = Math.max(width / iw, height / ih);
      const dw = iw * scale;
      const dh = ih * scale;
      const dx = (width - dw) / 2;
      const dy = (height - dh) / 2;
      ctx.drawImage(src, dx, dy, dw, dh);
      ctx.restore();
      const imgData = ctx.getImageData(0, 0, width, height);
      frameBuffers.push(imgData.data);
    }

    const bytes = encodeAnimatedGIF(frameBuffers, width, height, delayMs);
    return new Blob([bytes], { type: "image/gif" });
  }

  window.RBGif = { encodeAnimatedGIF, createGIFBlob };
})();
