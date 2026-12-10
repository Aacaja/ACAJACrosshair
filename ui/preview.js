// ACAJA Studio v2.0 — 精确准星几何渲染引擎（与 src/overlay/shapes.rs 像素级对齐）

export const ALL_SHAPES = [
  'cross',
  'hollow_cross',
  'hollow_cross_dot',
  'cross_dot',
  'dot',
  'circle',
  'ring_dot',
  'double_ring',
  'circle_cross',
  'gate',
  'gap_hair',
  'x_shape',
  't_shape',
  'chevron',
  'chevron_down',
  'v_shape',
  'brackets',
  'corner_dots',
  'square',
  'hollow_square',
  'triangle',
  'custom_image',
];

export const HOLLOW_SHAPES = new Set([
  'hollow_cross',
  'hollow_cross_dot',
  'gap_hair',
  'gate',
]);

export const DOT_SHAPES = new Set([
  'hollow_cross_dot',
  'gap_hair',
  'cross_dot',
  'ring_dot',
  'corner_dots',
]);

export const TEMPLATES = [
  {
    id: 'classic',
    patch: {
      shape: 'cross', size: 16, thickness: 2, opacity: 0.9,
      color: '#FF3B30', multicolor: false, rotation: 0,
      hollow: { gap: 0, center_dot_size: 3 },
      outline: { enabled: true, color: '#000000', opacity: 0.85, thickness: 1 },
    },
  },
  {
    id: 'valorant',
    patch: {
      shape: 'gate', size: 12, thickness: 2, opacity: 0.95,
      color: '#00F5D4', multicolor: false, rotation: 0,
      hollow: { gap: 4, center_dot_size: 2 },
      outline: { enabled: true, color: '#000000', opacity: 0.9, thickness: 1 },
    },
  },
  {
    id: 'cs2',
    patch: {
      shape: 'hollow_cross', size: 10, thickness: 2, opacity: 0.95,
      color: '#30D158', multicolor: false, rotation: 0,
      hollow: { gap: 4, center_dot_size: 2 },
      outline: { enabled: true, color: '#000000', opacity: 0.85, thickness: 1 },
    },
  },
  {
    id: 'apex',
    patch: {
      shape: 'hollow_cross_dot', size: 14, thickness: 2.2, opacity: 0.95,
      color: '#64D2FF', multicolor: true,
      colors: { top: '#64D2FF', bottom: '#FF453A', left: '#30D158', right: '#FFD60A' },
      rotation: 0,
      hollow: { gap: 5, center_dot_size: 3 },
      outline: { enabled: true, color: '#000000', opacity: 0.8, thickness: 1 },
    },
  },
  {
    id: 'sniper',
    patch: {
      shape: 'ring_dot', size: 32, thickness: 1.5, opacity: 0.9,
      color: '#FFD60A', multicolor: false, rotation: 0,
      hollow: { gap: 0, center_dot_size: 3 },
      outline: { enabled: true, color: '#000000', opacity: 0.75, thickness: 1 },
    },
  },
  {
    id: 'dot',
    patch: {
      shape: 'dot', size: 5, thickness: 2, opacity: 1.0,
      color: '#00FF87', multicolor: false, rotation: 0,
      hollow: { gap: 0, center_dot_size: 3 },
      outline: { enabled: true, color: '#000000', opacity: 0.9, thickness: 1.2 },
    },
  },
  {
    id: 'cross_x',
    patch: {
      shape: 'x_shape', size: 12, thickness: 2, opacity: 0.92,
      color: '#BF5AF2', multicolor: false, rotation: 0,
      hollow: { gap: 0, center_dot_size: 2 },
      outline: { enabled: true, color: '#000000', opacity: 0.85, thickness: 1 },
    },
  },
  {
    id: 'thick_gate',
    patch: {
      shape: 'gate', size: 16, thickness: 3, opacity: 0.95,
      color: '#FFFFFF', multicolor: false, rotation: 0,
      hollow: { gap: 5, center_dot_size: 3 },
      outline: { enabled: true, color: '#000000', opacity: 0.95, thickness: 1.5 },
    },
  },
];

const SLOT_MAIN = 0;
const SLOT_TOP = 1;
const SLOT_BOTTOM = 2;
const SLOT_LEFT = 3;
const SLOT_RIGHT = 4;

function buildPrims(shape, p) {
  const prims = [];
  const size = Number(p.size) || 20;
  const thickness = Number(p.thickness) || 2;
  const gap = Number(p.gap) || 0;
  const dot = Number(p.dot) || 3;
  const expand = Number(p.expand) || 0;
  const effGap = gap + expand;

  const armsQuad = (g, armLen) => {
    prims.push({ k: 'line', x1: 0, y1: -g - armLen, x2: 0, y2: -g, slot: SLOT_TOP });
    prims.push({ k: 'line', x1: 0, y1: g, x2: 0, y2: g + armLen, slot: SLOT_BOTTOM });
    prims.push({ k: 'line', x1: -g - armLen, y1: 0, x2: -g, y2: 0, slot: SLOT_LEFT });
    prims.push({ k: 'line', x1: g, y1: 0, x2: g + armLen, y2: 0, slot: SLOT_RIGHT });
  };
  const armsSolid = (armLen) => {
    prims.push({ k: 'line', x1: 0, y1: -armLen, x2: 0, y2: 0, slot: SLOT_TOP });
    prims.push({ k: 'line', x1: 0, y1: 0, x2: 0, y2: armLen, slot: SLOT_BOTTOM });
    prims.push({ k: 'line', x1: -armLen, y1: 0, x2: 0, y2: 0, slot: SLOT_LEFT });
    prims.push({ k: 'line', x1: 0, y1: 0, x2: armLen, y2: 0, slot: SLOT_RIGHT });
  };
  const jointDot = (x, y, slot) => {
    prims.push({ k: 'dot', cx: x, cy: y, r: thickness * 0.55, slot });
  };

  switch (shape) {
    case 'cross': {
      const s = size + expand;
      prims.push({ k: 'line', x1: -s, y1: 0, x2: 0, y2: 0, slot: SLOT_LEFT });
      prims.push({ k: 'line', x1: 0, y1: 0, x2: s, y2: 0, slot: SLOT_RIGHT });
      prims.push({ k: 'line', x1: 0, y1: -s, x2: 0, y2: 0, slot: SLOT_TOP });
      prims.push({ k: 'line', x1: 0, y1: 0, x2: 0, y2: s, slot: SLOT_BOTTOM });
      break;
    }
    case 'dot':
      prims.push({ k: 'dot', cx: 0, cy: 0, r: (size + expand) / 2, slot: SLOT_MAIN });
      break;
    case 'square': {
      const s = size + expand;
      prims.push({ k: 'rectFill', cx: 0, cy: 0, w: s, h: s, slot: SLOT_MAIN });
      break;
    }
    case 'circle':
      prims.push({ k: 'ring', cx: 0, cy: 0, r: (size + expand) / 2, slot: SLOT_MAIN });
      break;
    case 'hollow_cross':
      armsQuad(effGap, size + expand);
      break;
    case 'hollow_square': {
      const h = (size + expand) / 2;
      const e = thickness * 0.5;
      prims.push({ k: 'line', x1: -h - e, y1: -h, x2: h + e, y2: -h, slot: SLOT_TOP });
      prims.push({ k: 'line', x1: -h - e, y1: h, x2: h + e, y2: h, slot: SLOT_BOTTOM });
      prims.push({ k: 'line', x1: -h, y1: -h, x2: -h, y2: h, slot: SLOT_LEFT });
      prims.push({ k: 'line', x1: h, y1: -h, x2: h, y2: h, slot: SLOT_RIGHT });
      break;
    }
    case 'hollow_cross_dot':
      armsQuad(effGap, size + expand);
      prims.push({ k: 'dot', cx: 0, cy: 0, r: dot / 2, slot: SLOT_MAIN });
      break;
    case 'gap_hair':
      armsQuad(Math.max(effGap, 2), size + expand);
      prims.push({ k: 'dot', cx: 0, cy: 0, r: dot / 2, slot: SLOT_MAIN });
      break;
    case 'chevron': {
      const s = size + expand;
      const h = s * 0.5;
      prims.push({ k: 'line', x1: -s, y1: h, x2: 0, y2: -h, slot: SLOT_LEFT });
      prims.push({ k: 'line', x1: 0, y1: -h, x2: s, y2: h, slot: SLOT_RIGHT });
      jointDot(0, -h, SLOT_LEFT);
      break;
    }
    case 'v_shape': {
      const s = size + expand;
      const h = s * 0.5;
      prims.push({ k: 'line', x1: 0, y1: -h, x2: -s, y2: h, slot: SLOT_LEFT });
      prims.push({ k: 'line', x1: 0, y1: -h, x2: s, y2: h, slot: SLOT_RIGHT });
      jointDot(0, -h, SLOT_LEFT);
      break;
    }
    case 't_shape': {
      const s = size + expand;
      const h = s * 0.5;
      prims.push({ k: 'line', x1: -s, y1: -h, x2: 0, y2: -h, slot: SLOT_LEFT });
      prims.push({ k: 'line', x1: 0, y1: -h, x2: s, y2: -h, slot: SLOT_RIGHT });
      prims.push({ k: 'line', x1: 0, y1: -h, x2: 0, y2: h, slot: SLOT_BOTTOM });
      break;
    }
    case 'brackets': {
      const s = size + expand;
      const g = s * 0.35;
      prims.push({ k: 'line', x1: -s, y1: -g, x2: -s, y2: -s, slot: SLOT_TOP });
      prims.push({ k: 'line', x1: -g, y1: -s, x2: -s, y2: -s, slot: SLOT_TOP });
      prims.push({ k: 'line', x1: g, y1: -s, x2: s, y2: -s, slot: SLOT_RIGHT });
      prims.push({ k: 'line', x1: s, y1: -g, x2: s, y2: -s, slot: SLOT_RIGHT });
      prims.push({ k: 'line', x1: -s, y1: g, x2: -s, y2: s, slot: SLOT_LEFT });
      prims.push({ k: 'line', x1: -g, y1: s, x2: -s, y2: s, slot: SLOT_LEFT });
      prims.push({ k: 'line', x1: g, y1: s, x2: s, y2: s, slot: SLOT_BOTTOM });
      prims.push({ k: 'line', x1: s, y1: g, x2: s, y2: s, slot: SLOT_BOTTOM });
      break;
    }
    case 'triangle': {
      const s = size + expand;
      prims.push({
        k: 'polyFill',
        pts: [
          { x: 0, y: -s * 0.6 },
          { x: -s * 0.5, y: s * 0.5 },
          { x: s * 0.5, y: s * 0.5 },
        ],
        slot: SLOT_MAIN,
      });
      break;
    }
    case 'cross_dot':
      armsSolid(size + expand);
      prims.push({ k: 'dot', cx: 0, cy: 0, r: dot / 2, slot: SLOT_MAIN });
      break;
    case 'x_shape': {
      const s = size + expand;
      prims.push({ k: 'line', x1: -s, y1: -s, x2: 0, y2: 0, slot: SLOT_TOP });
      prims.push({ k: 'line', x1: s, y1: -s, x2: 0, y2: 0, slot: SLOT_RIGHT });
      prims.push({ k: 'line', x1: -s, y1: s, x2: 0, y2: 0, slot: SLOT_LEFT });
      prims.push({ k: 'line', x1: s, y1: s, x2: 0, y2: 0, slot: SLOT_BOTTOM });
      break;
    }
    case 'ring_dot':
      prims.push({ k: 'ring', cx: 0, cy: 0, r: (size + expand) / 2, slot: SLOT_TOP });
      prims.push({ k: 'dot', cx: 0, cy: 0, r: dot / 2, slot: SLOT_BOTTOM });
      break;
    case 'double_ring': {
      const r = (size + expand) / 2;
      prims.push({ k: 'ring', cx: 0, cy: 0, r, slot: SLOT_TOP });
      prims.push({ k: 'ring', cx: 0, cy: 0, r: r * 0.6, slot: SLOT_BOTTOM });
      break;
    }
    case 'circle_cross': {
      const r = (size + expand) / 2;
      prims.push({ k: 'ring', cx: 0, cy: 0, r, slot: SLOT_MAIN });
      armsSolid(r * 0.65);
      break;
    }
    case 'gate': {
      const s = size + expand;
      const g = effGap;
      const half = s * 0.45;
      prims.push({ k: 'line', x1: -half, y1: -g, x2: half, y2: -g, slot: SLOT_TOP });
      prims.push({ k: 'line', x1: -half, y1: g, x2: half, y2: g, slot: SLOT_BOTTOM });
      prims.push({ k: 'line', x1: -g, y1: -half, x2: -g, y2: half, slot: SLOT_LEFT });
      prims.push({ k: 'line', x1: g, y1: -half, x2: g, y2: half, slot: SLOT_RIGHT });
      break;
    }
    case 'chevron_down': {
      const s = size + expand;
      const h = s * 0.5;
      prims.push({ k: 'line', x1: -s, y1: -h, x2: 0, y2: h, slot: SLOT_LEFT });
      prims.push({ k: 'line', x1: 0, y1: h, x2: s, y2: -h, slot: SLOT_RIGHT });
      jointDot(0, h, SLOT_LEFT);
      break;
    }
    case 'corner_dots': {
      const s = size * 0.7 + expand;
      const r = Math.max(dot, 2) / 2;
      prims.push({ k: 'dot', cx: -s, cy: -s, r, slot: SLOT_TOP });
      prims.push({ k: 'dot', cx: s, cy: -s, r, slot: SLOT_RIGHT });
      prims.push({ k: 'dot', cx: -s, cy: s, r, slot: SLOT_LEFT });
      prims.push({ k: 'dot', cx: s, cy: s, r, slot: SLOT_BOTTOM });
      break;
    }
    default:
      return null;
  }
  return prims;
}

function slotColor(preset, slot) {
  if (!preset.multicolor) return preset.color || '#FF3B30';
  const c = preset.colors || {};
  switch (slot) {
    case SLOT_TOP: return c.top || preset.color;
    case SLOT_BOTTOM: return c.bottom || preset.color;
    case SLOT_LEFT: return c.left || preset.color;
    case SLOT_RIGHT: return c.right || preset.color;
    default: return preset.color || '#FF3B30';
  }
}

function drawPass(ctx, prims, preset, isOutline) {
  const thick = Math.max(0.5, Number(preset.thickness) || 2);
  const outThick = isOutline ? Math.max(0.5, Number(preset.outline?.thickness) || 1) : 0;
  ctx.lineCap = 'butt';
  ctx.lineJoin = 'miter';

  for (const pr of prims) {
    const col = isOutline ? (preset.outline?.color || '#000000') : slotColor(preset, pr.slot);
    ctx.strokeStyle = col;
    ctx.fillStyle = col;

    if (pr.k === 'line') {
      ctx.lineWidth = isOutline ? thick + outThick * 2 : thick;
      ctx.beginPath();
      ctx.moveTo(pr.x1, pr.y1);
      ctx.lineTo(pr.x2, pr.y2);
      ctx.stroke();
    } else if (pr.k === 'dot') {
      const r = Math.max(0.4, pr.r + (isOutline ? outThick : 0));
      ctx.beginPath();
      ctx.arc(pr.cx, pr.cy, r, 0, Math.PI * 2);
      ctx.fill();
    } else if (pr.k === 'ring') {
      ctx.lineWidth = isOutline ? thick + outThick * 2 : thick;
      ctx.beginPath();
      ctx.arc(pr.cx, pr.cy, Math.max(0.5, pr.r), 0, Math.PI * 2);
      ctx.stroke();
    } else if (pr.k === 'rectFill') {
      const w = pr.w + (isOutline ? outThick * 2 : 0);
      const h = pr.h + (isOutline ? outThick * 2 : 0);
      ctx.fillRect(pr.cx - w / 2, pr.cy - h / 2, w, h);
    } else if (pr.k === 'rectStroke') {
      ctx.lineWidth = isOutline ? thick + outThick * 2 : thick;
      ctx.strokeRect(pr.cx - pr.w / 2, pr.cy - pr.h / 2, pr.w, pr.h);
    } else if (pr.k === 'polyFill') {
      ctx.beginPath();
      pr.pts.forEach((pt, idx) => (idx === 0 ? ctx.moveTo(pt.x, pt.y) : ctx.lineTo(pt.x, pt.y)));
      ctx.closePath();
      if (isOutline) {
        ctx.lineWidth = outThick * 2;
        ctx.stroke();
      } else {
        ctx.fill();
      }
    }
  }
}

/**
 * 渲染准星到指定 Canvas
 * @param {HTMLCanvasElement} canvas
 * @param {object} preset
 * @param {object} opts { zoom=1, expand=0, bg='dark', showGuide=true, customImg=null }
 */
export function renderCrosshairCanvas(canvas, preset, opts = {}) {
  const dpr = window.devicePixelRatio || 1;
  const rect = canvas.getBoundingClientRect();
  const w = Math.max(1, Math.round(rect.width || canvas.width));
  const h = Math.max(1, Math.round(rect.height || canvas.height));
  if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
  }
  const ctx = canvas.getContext('2d');
  ctx.save();
  ctx.scale(dpr, dpr);
  ctx.clearRect(0, 0, w, h);

  const bg = opts.bg ?? 'dark';
  drawBackground(ctx, w, h, bg, opts.showGuide ?? true);

  const cx = w / 2;
  const cy = h / 2;
  const zoom = opts.zoom ?? 1;
  const expand = opts.expand ?? 0;

  ctx.save();
  ctx.translate(cx, cy);
  ctx.scale(zoom, zoom);
  const rot = ((Number(preset.rotation) || 0) * Math.PI) / 180;
  if (rot !== 0) ctx.rotate(rot);

  const opacity = Math.max(0, Math.min(1, Number(preset.opacity ?? 0.9)));

  if (preset.shape === 'custom_image') {
    if (opts.customImg && opts.customImg.complete && opts.customImg.naturalWidth > 0) {
      const sc = Math.max(0.1, Number(preset.image?.scale) || 1);
      const iw = opts.customImg.naturalWidth * sc;
      const ih = opts.customImg.naturalHeight * sc;
      ctx.globalAlpha = opacity;
      ctx.drawImage(opts.customImg, -iw / 2, -ih / 2, iw, ih);
    } else {
      // 图片占位标
      ctx.strokeStyle = 'rgba(255,255,255,0.28)';
      ctx.lineWidth = 1.4;
      ctx.setLineDash([4, 3]);
      ctx.strokeRect(-18, -18, 36, 36);
      ctx.setLineDash([]);
      ctx.fillStyle = 'rgba(255,255,255,0.4)';
      ctx.font = '600 10px system-ui, sans-serif';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText('IMG', 0, 0);
    }
  } else {
    const prims = buildPrims(preset.shape || 'cross', {
      size: preset.size ?? 20,
      thickness: preset.thickness ?? 2,
      gap: preset.hollow?.gap ?? 0,
      dot: preset.hollow?.center_dot_size ?? 3,
      expand,
    });
    if (prims) {
      if (preset.outline?.enabled && (preset.outline.thickness ?? 0) > 0) {
        ctx.globalAlpha = Math.max(0, Math.min(1, Number(preset.outline.opacity ?? 1)));
        drawPass(ctx, prims, preset, true);
      }
      ctx.globalAlpha = opacity;
      drawPass(ctx, prims, preset, false);
    }
  }
  ctx.restore();

  // 后坐力恢复指示条（与桌面 D2D 覆盖层同步语义）
  if (preset.dynamic?.recoil_indicator && expand > 0.2) {
    const maxExp = Math.max(1, Number(preset.dynamic.fire_expand_px) || 10);
    const ratio = Math.min(1, expand / maxExp);
    const barW = 48 * Math.min(zoom, 1.5);
    const barH = 3.5;
    const bx = cx - barW / 2;
    const by = cy + Math.min(h * 0.34, ((preset.size || 20) + expand + 16) * zoom);
    ctx.fillStyle = 'rgba(0,0,0,0.45)';
    ctx.fillRect(bx - 1, by - 1, barW + 2, barH + 2);
    ctx.fillStyle = preset.color || '#6E7BF2';
    ctx.fillRect(bx, by, barW * ratio, barH);
  }

  ctx.restore();
}

function drawBackground(ctx, w, h, bg, showGuide) {
  if (bg === 'none') return;

  if (bg === 'dark') {
    const grad = ctx.createRadialGradient(w / 2, h / 2, 10, w / 2, h / 2, Math.max(w, h) * 0.72);
    grad.addColorStop(0, '#141822');
    grad.addColorStop(1, '#0A0C11');
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, w, h);

    if (showGuide) {
      ctx.strokeStyle = 'rgba(255,255,255,0.038)';
      ctx.lineWidth = 1;
      const step = 20;
      for (let x = (w / 2) % step; x < w; x += step) {
        ctx.beginPath(); ctx.moveTo(x + 0.5, 0); ctx.lineTo(x + 0.5, h); ctx.stroke();
      }
      for (let y = (h / 2) % step; y < h; y += step) {
        ctx.beginPath(); ctx.moveTo(0, y + 0.5); ctx.lineTo(w, y + 0.5); ctx.stroke();
      }
      drawCenterTicks(ctx, w, h, 'rgba(110,123,242,0.22)');
    }
  } else if (bg === 'bright') {
    const grad = ctx.createLinearGradient(0, 0, 0, h);
    grad.addColorStop(0, '#E8F0F8');
    grad.addColorStop(0.65, '#D4E1EE');
    grad.addColorStop(1, '#B9CADB');
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, w, h);
    if (showGuide) drawCenterTicks(ctx, w, h, 'rgba(15,23,42,0.16)');
  } else if (bg === 'sand') {
    const grad = ctx.createLinearGradient(0, 0, 0, h);
    grad.addColorStop(0, '#9A8C72');
    grad.addColorStop(0.5, '#7A6D57');
    grad.addColorStop(1, '#584E3E');
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, w, h);
    if (showGuide) drawCenterTicks(ctx, w, h, 'rgba(255,255,255,0.16)');
  } else if (bg === 'check') {
    const s = 14;
    for (let y = 0; y < h; y += s) {
      for (let x = 0; x < w; x += s) {
        ctx.fillStyle = ((x / s + y / s) % 2 === 0) ? '#252933' : '#1A1D25';
        ctx.fillRect(x, y, s, s);
      }
    }
    if (showGuide) drawCenterTicks(ctx, w, h, 'rgba(255,255,255,0.15)');
  }
}

function drawCenterTicks(ctx, w, h, stroke) {
  const cx = Math.round(w / 2) + 0.5;
  const cy = Math.round(h / 2) + 0.5;
  ctx.strokeStyle = stroke;
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(cx, 10); ctx.lineTo(cx, 20);
  ctx.moveTo(cx, h - 20); ctx.lineTo(cx, h - 10);
  ctx.moveTo(10, cy); ctx.lineTo(20, cy);
  ctx.moveTo(w - 20, cy); ctx.lineTo(w - 10, cy);
  ctx.stroke();
}

/** 渲染形状小缩略图 */
export function renderShapeThumb(canvas, shape, color) {
  const preset = {
    shape,
    size: shape === 'dot' ? 9 : shape === 'ring_dot' || shape === 'double_ring' || shape === 'circle' || shape === 'circle_cross' ? 22 : 11,
    thickness: 1.8,
    opacity: 1,
    color: color || '#A8B1C6',
    multicolor: false,
    rotation: 0,
    hollow: { gap: 4, center_dot_size: 2.5 },
    outline: { enabled: false },
  };
  renderCrosshairCanvas(canvas, preset, { bg: 'none', showGuide: false, zoom: 1 });
}
