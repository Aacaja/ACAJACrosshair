import { tr, shapeLabel, I18N } from './i18n.js';
import {
  ALL_SHAPES,
  HOLLOW_SHAPES,
  DOT_SHAPES,
  TEMPLATES,
  renderCrosshairCanvas,
  renderShapeThumb,
} from './preview.js';

const SWATCHES = ['#FF3B30', '#00F5D4', '#30D158', '#FFD60A', '#64D2FF', '#BF5AF2', '#FF6B00', '#FFFFFF'];

// ===========================================================================
// Rust ↔ JS IPC 桥接（含浏览器预览 Mock 兜底）
// ===========================================================================

let reqSeq = 1;
const pending = new Map();
const hasNativeIpc = () => typeof window.ipc?.postMessage === 'function';

window.__acajaReceive = (msg) => {
  const entry = pending.get(msg.id);
  if (!entry) return;
  pending.delete(msg.id);
  if (msg.ok) entry.resolve(msg.data);
  else entry.reject(new Error(msg.error || 'IPC Error'));
};

function invoke(type, payload = {}) {
  if (!hasNativeIpc()) {
    return mockInvoke(type, payload);
  }
  const id = reqSeq++;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    window.ipc.postMessage(JSON.stringify({ id, type, payload }));
  });
}

// ===========================================================================
// 应用状态
// ===========================================================================

const state = {
  version: '2.0.0',
  lang: 'zh',
  tab: 'design',
  app: null,
  activePreset: 'default',
  presets: {},
  monitors: [],
  runningApps: [],
  visible: true,
  backendConnected: false,
  glassActive: 'acrylic',
  customImageObj: null,
  customImageUrl: null,

  // 舞台状态
  stageBg: 'dark',
  stageZoom: 1,
  stageExpand: 0,
  animFrame: null,
  lastAnimTime: 0,

  // 编辑状态
  undoStack: [],
  saveTimer: null,
  dirty: false,
  recordingSlot: null, // 'toggle' | 'next' | null
  renamingName: null,
  deletingName: null,
  toastTimer: null,
  lastVectorShape: 'cross',

  // HSV 调色盘状态
  colorTarget: null, // { path, defaultHex, anchorEl }
  hsv: { h: 0, s: 1, v: 1 },
};

const deepClone = (v) => JSON.parse(JSON.stringify(v));

function currentPreset() {
  return state.presets[state.activePreset];
}

function defaultPreset() {
  return {
    schema: 1,
    shape: 'cross',
    size: 20,
    thickness: 2,
    opacity: 0.9,
    color: '#FF3B30',
    colors: { top: '#FF3B30', bottom: '#FF3B30', left: '#FF3B30', right: '#FF3B30' },
    multicolor: false,
    rotation: 0,
    outline: { enabled: false, color: '#000000', opacity: 1.0, thickness: 1.0 },
    hollow: { gap: 0, center_dot_size: 3 },
    image: { path: '', scale: 1.0 },
    dynamic: { fire_expand_px: 0, recover_ms: 120, recoil_indicator: false },
    position: { x: 'center', y: 'center', monitor: -1 },
    snap_to_window: false,
    hotkey_toggle: '',
    hotkey_next_profile: '',
    right_click_toggle: false,
    right_click_mode: 'click',
    gamepad: { ads_mode: 'hold_hide', ads_button: 'left_trigger', trigger_threshold: 30, fire_expand: false },
  };
}

// ===========================================================================
// 自动保存与撤销引擎（所见即所得）
// ===========================================================================

function pushUndoSnapshot() {
  const p = currentPreset();
  if (!p) return;
  const snap = deepClone(p);
  const last = state.undoStack[state.undoStack.length - 1];
  if (last && JSON.stringify(last) === JSON.stringify(snap)) return;
  state.undoStack.push(snap);
  if (state.undoStack.length > 40) state.undoStack.shift();
  updateUndoButton();
}

function updateUndoButton() {
  const btn = document.getElementById('undoBtn');
  if (btn) btn.disabled = state.undoStack.length === 0;
}

function setSaveBadge(saving) {
  const el = document.getElementById('saveBadge');
  if (!el) return;
  el.textContent = tr(state.lang, saving ? 'saving' : 'saved');
  el.classList.toggle('saving', saving);
}

function mutatePreset(mutator, { undo = true, immediate = false, rerender = false } = {}) {
  const p = currentPreset();
  if (!p) return;
  if (undo) pushUndoSnapshot();
  mutator(p);
  if (p.shape !== 'custom_image') state.lastVectorShape = p.shape;

  // 立即更新舞台 & 推送桌面准星
  drawStage();
  updateStageTelemetry();
  setSaveBadge(true);
  state.dirty = true;

  invoke('update_preset', { name: state.activePreset, preset: p, save: immediate })
    .then(() => {
      if (immediate) {
        state.dirty = false;
        setSaveBadge(false);
      }
    })
    .catch((e) => showToast(e.message));

  if (!immediate) {
    clearTimeout(state.saveTimer);
    state.saveTimer = setTimeout(flushSave, 350);
  }
  if (rerender) renderInspector();
}

async function flushSave() {
  clearTimeout(state.saveTimer);
  state.saveTimer = null;
  if (!state.dirty) return;
  const p = currentPreset();
  if (!p) return;
  try {
    await invoke('update_preset', { name: state.activePreset, preset: p, save: true });
    state.dirty = false;
    setSaveBadge(false);
  } catch (e) {
    showToast(e.message);
  }
}

function performUndo() {
  if (state.undoStack.length === 0) return;
  const prev = state.undoStack.pop();
  state.presets[state.activePreset] = prev;
  updateUndoButton();
  drawStage();
  updateStageTelemetry();
  renderInspector();
  state.dirty = true;
  flushSave();
  showToast(tr(state.lang, 'toastUndo'));
}

function showToast(msg) {
  const el = document.getElementById('toast');
  if (!el) return;
  el.textContent = msg;
  el.classList.add('show');
  clearTimeout(state.toastTimer);
  state.toastTimer = setTimeout(() => el.classList.remove('show'), 2200);
}

// ===========================================================================
// 实时舞台渲染 & 试射动画
// ===========================================================================

function loadCustomImage(dataUrl) {
  state.customImageUrl = dataUrl || null;
  if (!dataUrl) {
    state.customImageObj = null;
    drawStage();
    return;
  }
  const img = new Image();
  img.onload = () => {
    state.customImageObj = img;
    drawStage();
  };
  img.src = dataUrl;
}

function drawStage() {
  const canvas = document.getElementById('stageCanvas');
  const p = currentPreset();
  if (!canvas || !p) return;
  renderCrosshairCanvas(canvas, p, {
    bg: state.stageBg,
    zoom: state.stageZoom,
    expand: state.stageExpand,
    showGuide: true,
    customImg: state.customImageObj,
  });
}

function triggerFireTest() {
  const p = currentPreset();
  if (!p) return;
  const expandPx = Math.max(Number(p.dynamic?.fire_expand_px) || 0, 8);
  state.stageExpand = expandPx;
  state.lastAnimTime = performance.now();
  invoke('fire_test').catch(() => {});

  if (state.animFrame) cancelAnimationFrame(state.animFrame);
  const step = (now) => {
    const dt = Math.max(0, now - state.lastAnimTime);
    state.lastAnimTime = now;
    const recoverMs = Math.max(15, Number(currentPreset()?.dynamic?.recover_ms) || 120);
    // 衰减速率：每 recoverMs 毫秒收回约 4px（与桌面体感一致）
    const decay = (dt / recoverMs) * 4.5;
    state.stageExpand = Math.max(0, state.stageExpand - decay);
    drawStage();
    if (state.stageExpand > 0.05) {
      state.animFrame = requestAnimationFrame(step);
    } else {
      state.stageExpand = 0;
      state.animFrame = null;
      drawStage();
    }
  };
  drawStage();
  state.animFrame = requestAnimationFrame(step);
}

function updateStageTelemetry() {
  const box = document.getElementById('stageTelemetry');
  const p = currentPreset();
  if (!box || !p) return;
  const posText =
    p.position.x === 'center' && p.position.y === 'center'
      ? 'CENTER'
      : `${p.position.x === 'center' ? 'C' : Math.round(p.position.x)}, ${p.position.y === 'center' ? 'C' : Math.round(p.position.y)}`;
  box.innerHTML = `
    <div class="tele-box"><span class="tele-k">${tr(state.lang, 'shapesTitle')}</span><span class="tele-v">${shapeLabel(state.lang, p.shape)}</span></div>
    <div class="tele-box"><span class="tele-k">${tr(state.lang, 'size')} / ${tr(state.lang, 'thickness')}</span><span class="tele-v">${Number(p.size).toFixed(0)}px · ${Number(p.thickness).toFixed(1)}</span></div>
    <div class="tele-box"><span class="tele-k">${tr(state.lang, 'posX').replace(' 坐标', '')} / Y</span><span class="tele-v">${posText}</span></div>
  `;
}

// ===========================================================================
// 窗口材质 CSS 联动 & 标题栏同步
// ===========================================================================

function applyGlassCss() {
  const shell = document.getElementById('appShell');
  const mode = state.app?.glass?.mode || 'auto';
  const level = Math.max(0.3, Math.min(1.0, Number(state.app?.glass?.level ?? 0.8)));
  const isOpaque = mode === 'off' || state.glassActive === 'none';
  shell.classList.toggle('solid-mode', isOpaque);
  // level 0.3 (较实 0.94) -> 1.0 (更透 0.62)
  const k = (level - 0.3) / 0.7;
  const alpha = isOpaque ? 1.0 : (0.94 - 0.32 * k);
  document.documentElement.style.setProperty('--glass-alpha', alpha.toFixed(3));
}

function syncChrome() {
  const lang = state.lang;
  document.querySelectorAll('[data-i18n]').forEach((el) => {
    const key = el.dataset.i18n;
    el.textContent = tr(lang, key);
  });

  document.getElementById('activePresetLabel').textContent = state.activePreset;
  document.getElementById('langToggleBtn').textContent = lang === 'zh' ? '中 / EN' : 'EN / 中';
  document.getElementById('versionMeta').textContent = `ACAJA v${state.version}`;

  const toggleBtn = document.getElementById('overlayToggleBtn');
  toggleBtn.classList.toggle('on', state.visible);
  document.getElementById('overlayToggleText').textContent = tr(
    lang,
    state.visible ? 'crosshairOn' : 'crosshairOff'
  );

  const connDot = document.getElementById('connDot');
  connDot.classList.toggle('offline', !state.backendConnected);
  document.getElementById('connText').textContent = tr(
    lang,
    state.backendConnected ? 'liveConnected' : 'standaloneMode'
  );

  document.getElementById('winMinBtn').title = tr(lang, 'minTip');
  document.getElementById('winMaxBtn').title = tr(lang, 'maxTip');
  document.getElementById('winCloseBtn').title = tr(lang, 'closeTip');

  setSaveBadge(state.dirty);
  renderPresetDropdown();

  // 舞台在 设计 / 动态定位 / 控制 三页常驻；预设与偏好页展开宽视野
  const showStage = ['design', 'motion', 'controls'].includes(state.tab);
  document.getElementById('stageDock').classList.toggle('hidden', !showStage);
  if (showStage) {
    requestAnimationFrame(() => {
      drawStage();
      updateStageTelemetry();
    });
  }
}

function renderPresetDropdown() {
  const dd = document.getElementById('presetDropdown');
  if (!dd) return;
  const names = Object.keys(state.presets).sort();
  dd.innerHTML = names
    .map(
      (n) => `
      <button class="preset-dd-item ${n === state.activePreset ? 'active' : ''}" data-pick-preset="${escHtml(n)}" type="button">
        <span>${escHtml(n)}</span>
        ${n === state.activePreset ? '<span>●</span>' : ''}
      </button>`
    )
    .join('');
}

// ===========================================================================
// 五大工作室分区渲染
// ===========================================================================

function renderInspector() {
  const root = document.getElementById('inspector');
  if (!root || !currentPreset()) return;
  closeColorPopover();

  if (state.tab === 'design') renderDesignTab(root);
  else if (state.tab === 'motion') renderMotionTab(root);
  else if (state.tab === 'controls') renderControlsTab(root);
  else if (state.tab === 'profiles') renderProfilesTab(root);
  else if (state.tab === 'prefs') renderPrefsTab(root);

  bindInspectorControls(root);
}

// ---- 1. 准星设计 ----------------------------------------------------------

function renderDesignTab(root) {
  const p = currentPreset();
  const isImg = p.shape === 'custom_image';
  const showGap = HOLLOW_SHAPES.has(p.shape);
  const showDot = DOT_SHAPES.has(p.shape);

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h1 class="page-title">${tr(state.lang, 'designTitle')}</h1>
        <p class="page-sub">${tr(state.lang, 'designSub')}</p>
      </div>
      <div class="segmented">
        <button class="seg-btn ${!isImg ? 'active' : ''}" data-action="mode-vector" type="button">${tr(state.lang, 'modeVector')}</button>
        <button class="seg-btn ${isImg ? 'active' : ''}" data-action="mode-image" type="button">${tr(state.lang, 'modeImage')}</button>
      </div>
    </div>

    ${isImg ? renderImageCardHtml(p) : renderVectorDesignHtml(p, showGap, showDot)}

    <section class="card">
      <div class="card-head">
        <span class="card-title">${tr(state.lang, 'templatesTitle')}</span>
        <span class="card-badge">${TEMPLATES.length}</span>
      </div>
      <div class="template-grid">
        ${TEMPLATES.map(
          (tpl) => `
          <button class="tpl-card" data-apply-tpl="${tpl.id}" type="button">
            <canvas data-tpl-canvas="${tpl.id}" width="110" height="58"></canvas>
            <span>${I18N[state.lang].templates[tpl.id]}</span>
          </button>`
        ).join('')}
      </div>
    </section>
  `;

  // 绘制形状缩略图与模板缩略图
  root.querySelectorAll('canvas[data-shape-thumb]').forEach((c) => {
    const sh = c.dataset.shapeThumb;
    const active = sh === p.shape;
    renderShapeThumb(c, sh, active ? p.color : '#8E97AB');
  });
  root.querySelectorAll('canvas[data-tpl-canvas]').forEach((c) => {
    const tpl = TEMPLATES.find((t) => t.id === c.dataset.tplCanvas);
    if (tpl) renderCrosshairCanvas(c, { ...defaultPreset(), ...tpl.patch }, { bg: 'dark', showGuide: false, zoom: 1 });
  });
}

function renderImageCardHtml(p) {
  const fileName = p.image?.path ? p.image.path.split(/[\\/]/).pop() : '';
  return `
    <section class="card">
      <div class="card-head">
        <span class="card-title">${tr(state.lang, 'imageTitle')}</span>
      </div>
      <div class="image-panel">
        <div class="image-thumb-box">
          ${state.customImageUrl ? `<img src="${state.customImageUrl}" alt="preview"/>` : `<span class="hint-text">PNG</span>`}
        </div>
        <div class="flex-1 stack-sm">
          <div class="hint-text">${fileName ? escHtml(fileName) : tr(state.lang, 'imageEmpty')}</div>
          <div class="row">
            <button class="btn btn-primary" data-action="pick-image" type="button">${tr(state.lang, 'imageChoose')}</button>
            ${p.image?.path ? `<button class="btn btn-ghost" data-action="clear-image" type="button">${tr(state.lang, 'imageClear')}</button>` : ''}
          </div>
          <div class="hint-text">${tr(state.lang, 'imageReady')}</div>
        </div>
      </div>
      <div class="grid-2">
        ${sliderHtml('image.scale', tr(state.lang, 'imageScale'), p.image?.scale ?? 1, 0.1, 4.0, 0.05, '×')}
        ${sliderHtml('opacity', tr(state.lang, 'opacity'), Math.round((p.opacity ?? 0.9) * 100), 10, 100, 1, '%')}
      </div>
      ${sliderHtml('rotation', tr(state.lang, 'rotation'), p.rotation ?? 0, -180, 180, 1, '°')}
    </section>
  `;
}

function quadSlotsForShape(shape) {
  if (shape === 'brackets' || shape === 'corner_dots' || shape === 'x_shape') {
    return [
      ['colors.top', 'colorTL'],
      ['colors.right', 'colorTR'],
      ['colors.left', 'colorBL'],
      ['colors.bottom', 'colorBR'],
    ];
  }
  if (shape === 'ring_dot' || shape === 'double_ring') {
    return [
      ['colors.top', 'colorOuter'],
      ['colors.bottom', 'colorInner'],
    ];
  }
  if (shape === 'chevron' || shape === 'chevron_down' || shape === 'v_shape') {
    return [
      ['colors.left', 'colorLeft'],
      ['colors.right', 'colorRight'],
    ];
  }
  if (shape === 't_shape') {
    return [
      ['colors.left', 'colorLeft'],
      ['colors.right', 'colorRight'],
      ['colors.bottom', 'colorBottom'],
    ];
  }
  return [
    ['colors.top', 'colorTop'],
    ['colors.bottom', 'colorBottom'],
    ['colors.left', 'colorLeft'],
    ['colors.right', 'colorRight'],
  ];
}

function renderVectorDesignHtml(p, showGap, showDot) {
  const vectorShapes = ALL_SHAPES.filter((s) => s !== 'custom_image');
  return `
    <section class="card">
      <div class="card-head">
        <span class="card-title">${tr(state.lang, 'shapesTitle')}</span>
        <span class="card-badge">${vectorShapes.length}</span>
      </div>
      <div class="shape-grid">
        ${vectorShapes
          .map(
            (sh) => `
          <button class="shape-tile ${p.shape === sh ? 'active' : ''}" data-shape="${sh}" type="button">
            <canvas data-shape-thumb="${sh}" width="34" height="34"></canvas>
            <span>${shapeLabel(state.lang, sh)}</span>
          </button>`
          )
          .join('')}
      </div>
    </section>

    <div class="grid-2">
      <section class="card">
        <div class="card-head">
          <span class="card-title">${tr(state.lang, 'colorTitle')}</span>
        </div>
        ${
          !p.multicolor
            ? `
          <div class="color-trigger-row">
            <button class="color-chip-btn" data-color-pick="color" data-default="#FF3B30" type="button">
              <span class="color-swatch-box" style="background:${escHtml(p.color)}"></span>
              <span>${escHtml(p.color.toUpperCase())}</span>
            </button>
            <div class="quick-swatches">
              ${SWATCHES.map(
                (hex) => `
                <button class="swatch-dot ${p.color.toUpperCase() === hex ? 'active' : ''}"
                  data-quick-color="${hex}" style="background:${hex}" type="button" title="${hex}"></button>`
              ).join('')}
            </div>
          </div>`
            : `
          <div class="quad-grid">
            ${quadSlotsForShape(p.shape)
              .map(
                ([path, k]) => `
              <div class="quad-item">
                <span>${tr(state.lang, k)}</span>
                <button class="color-chip-btn" data-color-pick="${path}" data-default="#FF3B30" type="button" style="height:26px;padding:0 7px 0 4px;font-size:11px">
                  <span class="color-swatch-box" style="width:15px;height:15px;background:${escHtml(getByPath(p, path))}"></span>
                  <span>${escHtml(String(getByPath(p, path)).toUpperCase())}</span>
                </button>
              </div>`
              )
              .join('')}
          </div>`
        }
        <div class="divider"></div>
        ${switchHtml('multicolor', tr(state.lang, 'multicolor'), '', !!p.multicolor)}
        <div class="divider"></div>
        ${switchHtml('outline.enabled', tr(state.lang, 'outlineEnable'), '', !!p.outline?.enabled)}
        ${
          p.outline?.enabled
            ? `
          <div class="row-between">
            <span class="slider-label">${tr(state.lang, 'outlineColor')}</span>
            <button class="color-chip-btn" data-color-pick="outline.color" data-default="#000000" type="button" style="height:28px">
              <span class="color-swatch-box" style="width:16px;height:16px;background:${escHtml(p.outline.color)}"></span>
              <span>${escHtml(p.outline.color.toUpperCase())}</span>
            </button>
          </div>
          ${sliderHtml('outline.thickness', tr(state.lang, 'outlineWidth'), p.outline.thickness ?? 1, 0.5, 6, 0.5, 'px')}
          ${sliderHtml('outline.opacity', tr(state.lang, 'outlineOpacity'), Math.round((p.outline.opacity ?? 1) * 100), 10, 100, 1, '%')}
        `
            : ''
        }
      </section>

      <section class="card">
        <div class="card-head">
          <span class="card-title">${tr(state.lang, 'geometryTitle')}</span>
        </div>
        ${sliderHtml('size', tr(state.lang, 'size'), p.size ?? 20, 2, 100, 1, 'px')}
        ${sliderHtml('thickness', tr(state.lang, 'thickness'), p.thickness ?? 2, 0.5, 16, 0.5, 'px')}
        ${sliderHtml('opacity', tr(state.lang, 'opacity'), Math.round((p.opacity ?? 0.9) * 100), 10, 100, 1, '%')}
        ${sliderHtml('rotation', tr(state.lang, 'rotation'), p.rotation ?? 0, -180, 180, 1, '°')}
        ${showGap ? sliderHtml('hollow.gap', tr(state.lang, 'hollowGap'), p.hollow?.gap ?? 0, 0, 40, 1, 'px') : ''}
        ${showDot ? sliderHtml('hollow.center_dot_size', tr(state.lang, 'centerDot'), p.hollow?.center_dot_size ?? 3, 0, 18, 0.5, 'px') : ''}
      </section>
    </div>
  `;
}

// ---- 2. 动态与定位 --------------------------------------------------------

function renderMotionTab(root) {
  const p = currentPreset();
  const xStr = p.position.x === 'center' ? 'center' : String(Math.round(p.position.x));
  const yStr = p.position.y === 'center' ? 'center' : String(Math.round(p.position.y));

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h1 class="page-title">${tr(state.lang, 'motionTitle')}</h1>
        <p class="page-sub">${tr(state.lang, 'motionSub')}</p>
      </div>
    </div>

    <section class="card">
      <div class="card-head">
        <span class="card-title">${tr(state.lang, 'dynamicCard')}</span>
        <button class="btn btn-xs btn-ghost" data-action="fire-test" type="button">${tr(state.lang, 'testFire')}</button>
      </div>
      <div class="grid-2">
        ${sliderHtml('dynamic.fire_expand_px', tr(state.lang, 'fireExpand'), p.dynamic?.fire_expand_px ?? 0, 0, 40, 1, 'px')}
        ${sliderHtml('dynamic.recover_ms', tr(state.lang, 'recoverMs'), p.dynamic?.recover_ms ?? 120, 20, 400, 10, 'ms')}
      </div>
      ${switchHtml('dynamic.recoil_indicator', tr(state.lang, 'recoilBar'), tr(state.lang, 'recoilBarDesc'), !!p.dynamic?.recoil_indicator)}
    </section>

    <div class="grid-2">
      <section class="card">
        <div class="card-head">
          <span class="card-title">${tr(state.lang, 'monitorsCard')}</span>
          <button class="btn btn-xs btn-ghost" data-action="refresh-monitors" type="button">${tr(state.lang, 'refresh')}</button>
        </div>
        <div class="monitor-list">
          <button class="monitor-item ${p.position.monitor < 0 ? 'active' : ''}" data-monitor="-1" type="button">
            <span>${tr(state.lang, 'monitorFollow')}</span>
            <span class="card-badge">AUTO</span>
          </button>
          ${state.monitors
            .map(
              (m) => `
            <button class="monitor-item ${p.position.monitor === m.index ? 'active' : ''}" data-monitor="${m.index}" type="button">
              <span>#${m.index + 1}${m.primary ? ` · ${tr(state.lang, 'monitorPrimary')}` : ''}</span>
              <span class="card-badge">${m.width} × ${m.height}</span>
            </button>`
            )
            .join('')}
        </div>
      </section>

      <section class="card">
        <div class="card-head">
          <span class="card-title">${tr(state.lang, 'positionCard')}</span>
        </div>
        <div class="grid-2">
          <div class="stack-sm" style="gap:4px">
            <span class="slider-label">${tr(state.lang, 'posX')}</span>
            <input class="input mono" id="posXInput" value="${escHtml(xStr)}" />
          </div>
          <div class="stack-sm" style="gap:4px">
            <span class="slider-label">${tr(state.lang, 'posY')}</span>
            <input class="input mono" id="posYInput" value="${escHtml(yStr)}" />
          </div>
        </div>
        <div class="row">
          <div class="dpad-wrap">
            <span></span>
            <button class="dpad-btn" data-nudge="0,-1" type="button">▲</button>
            <span></span>
            <button class="dpad-btn" data-nudge="-1,0" type="button">◀</button>
            <button class="dpad-btn center" data-action="center-auto" type="button">C</button>
            <button class="dpad-btn" data-nudge="1,0" type="button">▶</button>
            <span></span>
            <button class="dpad-btn" data-nudge="0,1" type="button">▼</button>
            <span></span>
          </div>
          <div class="flex-1 stack-sm">
            <button class="btn btn-ghost" data-action="center-monitor" type="button">${tr(state.lang, 'centerMonitor')}</button>
            <button class="btn btn-ghost" data-action="center-auto" type="button">${tr(state.lang, 'centerAuto')}</button>
            <span class="hint-text">${tr(state.lang, 'nudgeHint')}</span>
          </div>
        </div>
        <div class="divider"></div>
        ${switchHtml('snap_to_window', tr(state.lang, 'snapWindow'), tr(state.lang, 'snapWindowDesc'), !!p.snap_to_window)}
      </section>
    </div>
  `;
}

// ---- 3. 控制联动 ----------------------------------------------------------

function renderControlsTab(root) {
  const p = currentPreset();
  const btn = p.gamepad?.ads_button || 'left_trigger';

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h1 class="page-title">${tr(state.lang, 'controlsTitle')}</h1>
        <p class="page-sub">${tr(state.lang, 'controlsSub')}</p>
      </div>
    </div>

    <div class="grid-2">
      <section class="card">
        <div class="card-head"><span class="card-title">${tr(state.lang, 'hotkeysCard')}</span></div>
        ${hotkeyBoxHtml('toggle', tr(state.lang, 'hkToggle'), p.hotkey_toggle)}
        ${hotkeyBoxHtml('next', tr(state.lang, 'hkNext'), p.hotkey_next_profile)}
        <p class="hint-text">${tr(state.lang, 'hkNote')}</p>
      </section>

      <section class="card">
        <div class="card-head"><span class="card-title">${tr(state.lang, 'mouseCard')}</span></div>
        ${switchHtml('right_click_toggle', tr(state.lang, 'rcEnable'), '', !!p.right_click_toggle)}
        ${
          p.right_click_toggle
            ? `
          <div class="stack-sm" style="gap:6px">
            <span class="slider-label">${tr(state.lang, 'rcMode')}</span>
            <div class="segmented full">
              ${[
                ['click', 'rcClick'],
                ['hold_hide', 'rcHoldHide'],
                ['hold_show', 'rcHoldShow'],
              ]
                .map(
                  ([val, k]) =>
                    `<button class="seg-btn ${p.right_click_mode === val ? 'active' : ''}" data-set-path="right_click_mode" data-set-val="${val}" type="button">${tr(state.lang, k)}</button>`
                )
                .join('')}
            </div>
          </div>`
            : ''
        }
      </section>
    </div>

    <section class="card">
      <div class="card-head"><span class="card-title">${tr(state.lang, 'gamepadCard')}</span></div>
      <div class="gamepad-layout">
        <div class="stack-sm">
          <div class="stack-sm" style="gap:6px">
            <span class="slider-label">${tr(state.lang, 'adsMode')}</span>
            <div class="segmented grid-2x2">
              ${[
                ['off', 'adsOff'],
                ['hold_hide', 'adsHoldHide'],
                ['toggle', 'adsToggle'],
                ['hold_show', 'adsHoldShow'],
              ]
                .map(
                  ([val, k]) =>
                    `<button class="seg-btn ${p.gamepad.ads_mode === val ? 'active' : ''}" data-set-path="gamepad.ads_mode" data-set-val="${val}" type="button">${tr(state.lang, k)}</button>`
                )
                .join('')}
            </div>
          </div>

          <div class="stack-sm" style="gap:6px">
            <span class="slider-label">${tr(state.lang, 'adsButton')}</span>
            <div class="segmented grid-2x2">
              ${[
                ['left_trigger', 'btnLT'],
                ['right_trigger', 'btnRT'],
                ['left_bumper', 'btnLB'],
                ['right_bumper', 'btnRB'],
              ]
                .map(
                  ([val, k]) =>
                    `<button class="seg-btn ${btn === val ? 'active' : ''}" data-set-path="gamepad.ads_button" data-set-val="${val}" type="button">${tr(state.lang, k)}</button>`
                )
                .join('')}
            </div>
          </div>

          ${sliderHtml('gamepad.trigger_threshold', tr(state.lang, 'threshold'), p.gamepad?.trigger_threshold ?? 30, 5, 250, 5, '')}
          ${switchHtml('gamepad.fire_expand', tr(state.lang, 'gpFireExpand'), '', !!p.gamepad?.fire_expand)}
        </div>

        <div class="stack-sm">
          <div class="gamepad-svg-box">
            <svg width="204" height="112" viewBox="0 0 230 122" fill="none">
              <!-- LT / RT 扳机 -->
              <rect x="34" y="6" width="38" height="14" rx="5" fill="${btn === 'left_trigger' ? '#6E7BF2' : '#1E2330'}" stroke="${btn === 'left_trigger' ? '#A5B4FC' : '#353C4E'}"/>
              <text x="53" y="16" text-anchor="middle" fill="#F2F4F8" font-size="9" font-weight="600">LT</text>
              <rect x="158" y="6" width="38" height="14" rx="5" fill="${btn === 'right_trigger' ? '#6E7BF2' : '#1E2330'}" stroke="${btn === 'right_trigger' ? '#A5B4FC' : '#353C4E'}"/>
              <text x="177" y="16" text-anchor="middle" fill="#F2F4F8" font-size="9" font-weight="600">RT</text>
              <!-- LB / RB 肩键 -->
              <rect x="28" y="24" width="46" height="12" rx="6" fill="${btn === 'left_bumper' ? '#6E7BF2' : '#1E2330'}" stroke="${btn === 'left_bumper' ? '#A5B4FC' : '#353C4E'}"/>
              <text x="51" y="33" text-anchor="middle" fill="#F2F4F8" font-size="8.5" font-weight="600">LB</text>
              <rect x="156" y="24" width="46" height="12" rx="6" fill="${btn === 'right_bumper' ? '#6E7BF2' : '#1E2330'}" stroke="${btn === 'right_bumper' ? '#A5B4FC' : '#353C4E'}"/>
              <text x="179" y="33" text-anchor="middle" fill="#F2F4F8" font-size="8.5" font-weight="600">RB</text>
              <!-- 机身 -->
              <path d="M52 40H178C194 40 206 53 209 74L212 96C213 107 204 115 194 113C186 111 178 102 170 92H60C52 102 44 111 36 113C26 115 17 107 18 96L21 74C24 53 36 40 52 40Z" fill="#151923" stroke="rgba(255,255,255,0.14)" stroke-width="1.4"/>
              <circle cx="64" cy="68" r="11" fill="#0E1118" stroke="rgba(255,255,255,0.16)"/>
              <circle cx="144" cy="80" r="10" fill="#0E1118" stroke="rgba(255,255,255,0.16)"/>
              <path d="M84 74V86M78 80H90" stroke="rgba(255,255,255,0.3)" stroke-width="2.5" stroke-linecap="round"/>
              <circle cx="170" cy="58" r="3.4" fill="#F59E0B" opacity="0.8"/>
              <circle cx="180" cy="67" r="3.4" fill="#F43F5E" opacity="0.8"/>
              <circle cx="170" cy="76" r="3.4" fill="#34D399" opacity="0.8"/>
              <circle cx="160" cy="67" r="3.4" fill="#60A5FA" opacity="0.8"/>
            </svg>
          </div>
          <p class="hint-text">${tr(state.lang, 'gpNote')}</p>
        </div>
      </div>
    </section>
  `;
}

function hotkeyBoxHtml(slot, label, val) {
  const rec = state.recordingSlot === slot;
  const text = rec ? tr(state.lang, 'hkRecording') : val || tr(state.lang, 'hkRecord');
  return `
    <div class="stack-sm" style="gap:5px">
      <span class="slider-label">${label}</span>
      <div class="hotkey-row">
        <button class="hotkey-box ${rec ? 'recording' : ''} ${!val && !rec ? 'empty' : ''}" data-record-hk="${slot}" type="button">
          <span>${escHtml(text)}</span>
        </button>
        <button class="btn btn-xs btn-ghost" data-clear-hk="${slot}" type="button">${tr(state.lang, 'hkClear')}</button>
      </div>
    </div>
  `;
}

// ---- 4. 预设与游戏 --------------------------------------------------------

function renderProfilesTab(root) {
  const names = Object.keys(state.presets).sort();
  const bindings = state.app?.game_bindings || [];

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h1 class="page-title">${tr(state.lang, 'profilesTitle')}</h1>
        <p class="page-sub">${tr(state.lang, 'profilesSub')}</p>
      </div>
      <div class="row">
        <button class="btn btn-ghost" data-action="import-preset" type="button">${tr(state.lang, 'importBtn')}</button>
      </div>
    </div>

    <section class="card">
      <div class="card-head">
        <span class="card-title">${tr(state.lang, 'presetsCard')}</span>
        <span class="card-badge">${names.length}</span>
      </div>
      <div class="row">
        <input class="input" id="newPresetInput" placeholder="${tr(state.lang, 'newPresetPlaceholder')}" />
        <button class="btn btn-primary" data-action="create-preset" type="button">${tr(state.lang, 'create')}</button>
      </div>
      <div class="preset-grid">
        ${names.map((n) => renderPresetCardHtml(n, state.presets[n])).join('')}
      </div>
    </section>

    <section class="card">
      <div class="card-head">
        <span class="card-title">${tr(state.lang, 'bindingsCard')}</span>
        <button class="btn btn-xs btn-ghost" data-action="refresh-apps" type="button">${tr(state.lang, 'refresh')}</button>
      </div>
      <div class="row">
        <input class="input mono flex-1" id="bindingExeInput" placeholder="${tr(state.lang, 'bindingExePlaceholder')}" />
        <select class="input" id="bindingPresetSelect" style="width:180px">
          ${names.map((n) => `<option value="${escHtml(n)}" ${n === state.activePreset ? 'selected' : ''}>${escHtml(n)}</option>`).join('')}
        </select>
        <button class="btn btn-primary" data-action="add-binding" type="button">${tr(state.lang, 'addBinding')}</button>
      </div>

      <div class="stack-sm" style="gap:6px">
        <span class="slider-label">${tr(state.lang, 'runningAppsTitle')}</span>
        <div class="app-chip-list">
          ${
            state.runningApps.length > 0
              ? state.runningApps
                  .map(
                    (a) =>
                      `<button class="app-chip" data-pick-exe="${escHtml(a.exe)}" type="button" title="${escHtml(a.title)}"><code>${escHtml(a.exe)}</code><span>${escHtml(a.title.slice(0, 22))}</span></button>`
                  )
                  .join('')
              : `<span class="hint-text">${tr(state.lang, 'noRunningApps')}</span>`
          }
        </div>
      </div>

      <div class="divider"></div>
      <div class="binding-list">
        ${
          bindings.length > 0
            ? bindings
                .map(
                  (b, i) => `
              <div class="binding-item">
                <div>
                  <span class="binding-exe">${escHtml(b.exe)}</span>
                  <span class="binding-arrow">→</span>
                  <span class="binding-preset">${escHtml(b.preset)}</span>
                </div>
                <button class="btn btn-xs btn-danger" data-remove-binding="${i}" type="button">${tr(state.lang, 'deleteBtn')}</button>
              </div>`
                )
                .join('')
            : `<span class="hint-text">${tr(state.lang, 'noBindings')}</span>`
        }
      </div>
      <p class="hint-text">${tr(state.lang, 'bindingNote')}</p>
    </section>
  `;

  root.querySelectorAll('canvas[data-preset-thumb]').forEach((c) => {
    const p = state.presets[c.dataset.presetThumb];
    if (p) renderCrosshairCanvas(c, p, { bg: 'dark', showGuide: false, zoom: 1 });
  });
}

function renderPresetCardHtml(name, preset) {
  const isActive = name === state.activePreset;
  const isRenaming = state.renamingName === name;
  const isDeleting = state.deletingName === name;

  return `
    <div class="preset-card ${isActive ? 'active' : ''}">
      <div class="preset-card-top">
        <canvas class="preset-thumb" data-preset-thumb="${escHtml(name)}" width="54" height="54"></canvas>
        <div class="preset-info">
          <div class="preset-name">${escHtml(name)}</div>
          <div class="preset-sub">${shapeLabel(state.lang, preset.shape)} · ${Math.round(preset.size)}px</div>
          ${isActive ? `<span class="active-tag">${tr(state.lang, 'activeBadge')}</span>` : ''}
        </div>
      </div>

      ${
        isRenaming
          ? `
        <div class="row">
          <input class="input" id="renameInput" value="${escHtml(name)}" />
          <button class="btn btn-xs btn-primary" data-confirm-rename="${escHtml(name)}" type="button">${tr(state.lang, 'saveBtn')}</button>
          <button class="btn btn-xs btn-ghost" data-cancel-inline="1" type="button">${tr(state.lang, 'cancel')}</button>
        </div>`
          : isDeleting
          ? `
        <div class="row-between">
          <span class="hint-text" style="color:#FDA4AF">${tr(state.lang, 'confirmDelete')}</span>
          <div class="row" style="gap:5px">
            <button class="btn btn-xs btn-danger" data-confirm-delete="${escHtml(name)}" type="button">${tr(state.lang, 'deleteBtn')}</button>
            <button class="btn btn-xs btn-ghost" data-cancel-inline="1" type="button">${tr(state.lang, 'cancel')}</button>
          </div>
        </div>`
          : `
        <div class="preset-actions">
          ${!isActive ? `<button class="btn btn-xs btn-primary" data-use-preset="${escHtml(name)}" type="button">${tr(state.lang, 'useBtn')}</button>` : ''}
          <button class="btn btn-xs btn-ghost" data-dup-preset="${escHtml(name)}" type="button">${tr(state.lang, 'dupBtn')}</button>
          ${name !== 'default' ? `<button class="btn btn-xs btn-ghost" data-rename-preset="${escHtml(name)}" type="button">${tr(state.lang, 'renameBtn')}</button>` : ''}
          <button class="btn btn-xs btn-ghost" data-export-preset="${escHtml(name)}" type="button">${tr(state.lang, 'exportBtn')}</button>
          ${name !== 'default' ? `<button class="btn btn-xs btn-danger" data-del-preset="${escHtml(name)}" type="button">${tr(state.lang, 'deleteBtn')}</button>` : ''}
        </div>`
      }
    </div>
  `;
}

// ---- 5. 偏好设置 ----------------------------------------------------------

function renderPrefsTab(root) {
  const glassMode = state.app?.glass?.mode || 'auto';
  const glassLevel = Number(state.app?.glass?.level ?? 0.8);
  const materials = [
    ['auto', 'glassAuto', 'glassAutoNote'],
    ['acrylic', 'glassAcrylic', 'glassAcrylicNote'],
    ['mica', 'glassMica', 'glassMicaNote'],
    ['transparent', 'glassTransparent', 'glassTransparentNote'],
    ['off', 'glassOff', 'glassOffNote'],
  ];

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h1 class="page-title">${tr(state.lang, 'prefsTitle')}</h1>
        <p class="page-sub">${tr(state.lang, 'prefsSub')}</p>
      </div>
    </div>

    <section class="card">
      <div class="card-head"><span class="card-title">${tr(state.lang, 'generalCard')}</span></div>
      ${switchHtml('__autostart', tr(state.lang, 'autostart'), tr(state.lang, 'autostartDesc'), !!state.app?.autostart)}
      <div class="divider"></div>
      <div class="row-between">
        <span class="switch-title">${tr(state.lang, 'languageLabel')}</span>
        <div class="segmented">
          <button class="seg-btn ${state.lang === 'zh' ? 'active' : ''}" data-set-lang="zh" type="button">简体中文</button>
          <button class="seg-btn ${state.lang === 'en' ? 'active' : ''}" data-set-lang="en" type="button">English</button>
        </div>
      </div>
    </section>

    <section class="card">
      <div class="card-head">
        <span class="card-title">${tr(state.lang, 'materialCard')}</span>
        <span class="card-badge">${tr(state.lang, 'glassActiveLabel')}: ${state.glassActive.toUpperCase()}</span>
      </div>
      <p class="hint-text">${tr(state.lang, 'materialDesc')}</p>
      <div class="material-grid">
        ${materials
          .map(
            ([m, titleKey, noteKey]) => `
          <button class="material-tile ${glassMode === m || (glassMode === 'backdrop' && m === 'acrylic') ? 'active' : ''}" data-glass-mode="${m}" type="button">
            <strong>${tr(state.lang, titleKey)}</strong>
            <span>${tr(state.lang, noteKey)}</span>
          </button>`
          )
          .join('')}
      </div>
      ${sliderHtml('__glass_level', tr(state.lang, 'glassStrength'), Math.round(glassLevel * 100), 30, 100, 1, '%')}
    </section>

    <section class="card">
      <div class="card-head">
        <span class="card-title">${tr(state.lang, 'aboutCard')}</span>
        <span class="card-badge">v${state.version}</span>
      </div>
      <p class="hint-text">${tr(state.lang, 'aboutDesc')}</p>
      <div class="divider"></div>
      <div class="row-between">
        <div class="switch-text">
          <span class="switch-title">${tr(state.lang, 'quitTitle')}</span>
          <span class="switch-desc">${tr(state.lang, 'quitDesc')}</span>
        </div>
        <button class="btn btn-danger" data-action="quit-app" type="button">${tr(state.lang, 'quitBtn')}</button>
      </div>
    </section>
  `;
}

// ===========================================================================
// 控件模板 & 事件绑定
// ===========================================================================

function sliderHtml(path, label, value, min, max, step, unit) {
  const pct = ((Number(value) - min) / (max - min)) * 100;
  const display = step < 1 ? Number(value).toFixed(step === 0.05 ? 2 : 1) : Math.round(Number(value));
  return `
    <div class="slider-field">
      <div class="slider-meta">
        <span class="slider-label">${label}</span>
        <span class="slider-val" data-val-for="${path}">${display}${unit}</span>
      </div>
      <input type="range" class="studio-range"
        data-slider="${path}" data-unit="${unit}" data-step="${step}"
        min="${min}" max="${max}" step="${step}" value="${value}"
        style="--pct:${pct.toFixed(1)}%" />
    </div>
  `;
}

function switchHtml(path, title, desc, checked) {
  return `
    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-title">${title}</span>
        ${desc ? `<span class="switch-desc">${desc}</span>` : ''}
      </div>
      <button class="switch ${checked ? 'on' : ''}" data-switch="${path}" type="button" role="switch" aria-checked="${checked}"></button>
    </div>
  `;
}

function bindInspectorControls(root) {
  // 滑杆
  root.querySelectorAll('input[data-slider]').forEach((input) => {
    const path = input.dataset.slider;
    const unit = input.dataset.unit || '';
    const step = Number(input.dataset.step || 1);
    let pushedUndo = false;

    input.addEventListener('pointerdown', () => {
      pushedUndo = false;
    });

    input.addEventListener('input', () => {
      const raw = Number(input.value);
      const min = Number(input.min);
      const max = Number(input.max);
      const pct = ((raw - min) / (max - min)) * 100;
      input.style.setProperty('--pct', `${pct.toFixed(1)}%`);
      const valEl = root.querySelector(`[data-val-for="${path}"]`);
      if (valEl) {
        const display = step < 1 ? raw.toFixed(step === 0.05 ? 2 : 1) : Math.round(raw);
        valEl.textContent = `${display}${unit}`;
      }

      if (path === '__glass_level') {
        const lvl = raw / 100;
        state.app.glass.level = lvl;
        applyGlassCss();
        invoke('set_glass', { mode: state.app.glass.mode, level: lvl }).catch(() => {});
        return;
      }

      const storedVal = path === 'opacity' || path === 'outline.opacity' ? raw / 100 : raw;
      mutatePreset((p) => setByPath(p, path, storedVal), { undo: !pushedUndo });
      pushedUndo = true;
    });
  });

  // 开关
  root.querySelectorAll('button[data-switch]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const path = btn.dataset.switch;
      const next = !btn.classList.contains('on');

      if (path === '__autostart') {
        try {
          await invoke('set_autostart', { enabled: next });
          state.app.autostart = next;
          btn.classList.toggle('on', next);
          showToast(tr(state.lang, next ? 'toastAutostartOn' : 'toastAutostartOff'));
        } catch (e) {
          showToast(e.message);
        }
        return;
      }

      const needRerender = path === 'multicolor' || path === 'outline.enabled' || path === 'right_click_toggle';
      mutatePreset(
        (p) => {
          if (path === 'multicolor' && next) {
            const c = p.colors;
            if (!c || (c.top === c.bottom && c.top === c.left && c.top === c.right)) {
              p.colors = { top: p.color, bottom: p.color, left: p.color, right: p.color };
            }
          }
          setByPath(p, path, next);
        },
        { rerender: needRerender }
      );
      if (!needRerender) btn.classList.toggle('on', next);
    });
  });

  // 形状选择
  root.querySelectorAll('button[data-shape]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const sh = btn.dataset.shape;
      mutatePreset((p) => { p.shape = sh; }, { rerender: true });
    });
  });

  // 模板套用
  root.querySelectorAll('button[data-apply-tpl]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const tpl = TEMPLATES.find((t) => t.id === btn.dataset.applyTpl);
      if (!tpl) return;
      mutatePreset((p) => {
        Object.assign(p, deepClone(tpl.patch));
        if (!tpl.patch.colors) {
          p.colors = { top: p.color, bottom: p.color, left: p.color, right: p.color };
        }
      }, { immediate: true, rerender: true });
      showToast(tr(state.lang, 'toastTemplate'));
    });
  });

  // 快捷色点
  root.querySelectorAll('button[data-quick-color]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const hex = btn.dataset.quickColor;
      mutatePreset((p) => {
        p.color = hex;
        if (!p.multicolor) p.colors = { top: hex, bottom: hex, left: hex, right: hex };
      }, { rerender: true });
    });
  });

  // 打开 HSV 调色盘
  root.querySelectorAll('button[data-color-pick]').forEach((btn) => {
    btn.addEventListener('click', (e) => {
      e.stopPropagation();
      openColorPopover(btn, btn.dataset.colorPick, btn.dataset.default || '#FF3B30');
    });
  });

  // 通用分段选项
  root.querySelectorAll('button[data-set-path]').forEach((btn) => {
    btn.addEventListener('click', () => {
      mutatePreset((p) => setByPath(p, btn.dataset.setPath, btn.dataset.setVal), { rerender: true });
    });
  });

  // 显示器选择
  root.querySelectorAll('button[data-monitor]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const idx = Number(btn.dataset.monitor);
      mutatePreset((p) => { p.position.monitor = idx; }, { rerender: true });
    });
  });

  // X/Y 输入与 D-pad 微调
  const bindPosInput = (id, axis) => {
    const el = root.querySelector(`#${id}`);
    if (!el) return;
    const commit = () => {
      const v = el.value.trim().toLowerCase();
      if (!v || v === 'center') {
        mutatePreset((p) => { p.position[axis] = 'center'; });
      } else if (!Number.isNaN(Number(v))) {
        mutatePreset((p) => { p.position[axis] = Number(v); });
      }
    };
    el.addEventListener('change', commit);
  };
  bindPosInput('posXInput', 'x');
  bindPosInput('posYInput', 'y');

  root.querySelectorAll('button[data-nudge]').forEach((btn) => {
    btn.addEventListener('click', (e) => {
      const [dx, dy] = btn.dataset.nudge.split(',').map(Number);
      const step = e.shiftKey ? 10 : 1;
      mutatePreset((p) => {
        const mon = activeMonitorRect(p);
        const curX = p.position.x === 'center' ? mon.center_x : Number(p.position.x);
        const curY = p.position.y === 'center' ? mon.center_y : Number(p.position.y);
        p.position.x = Math.round(curX + dx * step);
        p.position.y = Math.round(curY + dy * step);
      }, { rerender: true });
    });
  });

  // 快捷键录制
  root.querySelectorAll('button[data-record-hk]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const slot = btn.dataset.recordHk;
      state.recordingSlot = state.recordingSlot === slot ? null : slot;
      renderInspector();
    });
  });
  root.querySelectorAll('button[data-clear-hk]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const key = btn.dataset.clearHk === 'toggle' ? 'hotkey_toggle' : 'hotkey_next_profile';
      state.recordingSlot = null;
      mutatePreset((p) => { p[key] = ''; }, { immediate: true, rerender: true });
    });
  });

  // 预设卡片操作
  root.querySelectorAll('button[data-use-preset]').forEach((b) =>
    b.addEventListener('click', () => activatePreset(b.dataset.usePreset))
  );
  root.querySelectorAll('button[data-dup-preset]').forEach((b) =>
    b.addEventListener('click', async () => {
      try {
        const res = await invoke('duplicate_preset', { name: b.dataset.dupPreset });
        applyPresetsState(res);
        showToast(tr(state.lang, 'toastDuplicated'));
      } catch (e) { showToast(e.message); }
    })
  );
  root.querySelectorAll('button[data-rename-preset]').forEach((b) =>
    b.addEventListener('click', () => {
      state.renamingName = b.dataset.renamePreset;
      state.deletingName = null;
      renderInspector();
      root.querySelector('#renameInput')?.focus();
    })
  );
  root.querySelectorAll('button[data-confirm-rename]').forEach((b) =>
    b.addEventListener('click', async () => {
      const to = root.querySelector('#renameInput')?.value.trim() || '';
      try {
        const res = await invoke('rename_preset', { from: b.dataset.confirmRename, to });
        state.renamingName = null;
        applyPresetsState(res);
        showToast(tr(state.lang, 'toastRenamed'));
      } catch (e) { showToast(e.message); }
    })
  );
  root.querySelectorAll('button[data-del-preset]').forEach((b) =>
    b.addEventListener('click', () => {
      state.deletingName = b.dataset.delPreset;
      state.renamingName = null;
      renderInspector();
    })
  );
  root.querySelectorAll('button[data-confirm-delete]').forEach((b) =>
    b.addEventListener('click', async () => {
      try {
        const res = await invoke('delete_preset', { name: b.dataset.confirmDelete });
        state.deletingName = null;
        applyPresetsState(res);
        showToast(tr(state.lang, 'toastDeleted'));
      } catch (e) { showToast(e.message); }
    })
  );
  root.querySelectorAll('button[data-cancel-inline]').forEach((b) =>
    b.addEventListener('click', () => {
      state.renamingName = null;
      state.deletingName = null;
      renderInspector();
    })
  );
  root.querySelectorAll('button[data-export-preset]').forEach((b) =>
    b.addEventListener('click', async () => {
      try {
        const res = await invoke('export_preset', { name: b.dataset.exportPreset });
        if (!res.cancelled) showToast(tr(state.lang, 'toastExported'));
      } catch (e) { showToast(e.message); }
    })
  );

  // 运行中进程快速填入
  root.querySelectorAll('button[data-pick-exe]').forEach((b) =>
    b.addEventListener('click', () => {
      const inp = root.querySelector('#bindingExeInput');
      if (inp) {
        inp.value = b.dataset.pickExe;
        inp.focus();
      }
    })
  );
  root.querySelectorAll('button[data-remove-binding]').forEach((b) =>
    b.addEventListener('click', async () => {
      const idx = Number(b.dataset.removeBinding);
      const next = (state.app.game_bindings || []).filter((_, i) => i !== idx);
      await invoke('set_game_bindings', { bindings: next });
      state.app.game_bindings = next;
      renderInspector();
    })
  );

  // 材质与语言
  root.querySelectorAll('button[data-glass-mode]').forEach((b) =>
    b.addEventListener('click', async () => {
      const mode = b.dataset.glassMode;
      const res = await invoke('set_glass', { mode, level: state.app.glass.level });
      state.app.glass.mode = mode;
      state.glassActive = res.glass_active || mode;
      applyGlassCss();
      renderInspector();
    })
  );
  root.querySelectorAll('button[data-set-lang]').forEach((b) =>
    b.addEventListener('click', () => setLanguage(b.dataset.setLang))
  );

  // 具名按钮动作
  root.querySelectorAll('button[data-action]').forEach((b) => {
    b.addEventListener('click', () => handleNamedAction(b.dataset.action, root));
  });
}

async function handleNamedAction(action, root) {
  if (action === 'mode-vector') {
    mutatePreset((p) => { p.shape = state.lastVectorShape || 'cross'; }, { rerender: true });
  } else if (action === 'mode-image') {
    mutatePreset((p) => { p.shape = 'custom_image'; }, { rerender: true });
  } else if (action === 'pick-image') {
    const res = await invoke('pick_image');
    if (res && !res.cancelled && res.path) {
      loadCustomImage(res.data_url);
      mutatePreset((p) => {
        p.shape = 'custom_image';
        p.image.path = res.path;
      }, { immediate: true, rerender: true });
    }
  } else if (action === 'clear-image') {
    loadCustomImage(null);
    mutatePreset((p) => { p.image.path = ''; }, { immediate: true, rerender: true });
  } else if (action === 'fire-test') {
    triggerFireTest();
  } else if (action === 'refresh-monitors') {
    state.monitors = await invoke('refresh_monitors');
    renderInspector();
  } else if (action === 'center-monitor') {
    mutatePreset((p) => {
      const mon = activeMonitorRect(p);
      p.position.x = mon.center_x;
      p.position.y = mon.center_y;
    }, { immediate: true, rerender: true });
  } else if (action === 'center-auto') {
    mutatePreset((p) => {
      p.position.x = 'center';
      p.position.y = 'center';
    }, { immediate: true, rerender: true });
  } else if (action === 'create-preset') {
    const inp = root.querySelector('#newPresetInput');
    const name = inp?.value.trim() || '';
    if (!name) return;
    try {
      const res = await invoke('create_preset', { name, preset: currentPreset() });
      applyPresetsState(res);
      showToast(`${tr(state.lang, 'toastCreated')}: ${name}`);
    } catch (e) { showToast(e.message); }
  } else if (action === 'import-preset') {
    try {
      const res = await invoke('import_preset');
      if (!res.cancelled) {
        applyPresetsState(res);
        showToast(tr(state.lang, 'toastImported'));
      }
    } catch (e) { showToast(e.message); }
  } else if (action === 'refresh-apps') {
    state.runningApps = await invoke('refresh_running_apps');
    renderInspector();
  } else if (action === 'add-binding') {
    const exe = root.querySelector('#bindingExeInput')?.value.trim().toLowerCase() || '';
    const preset = root.querySelector('#bindingPresetSelect')?.value || state.activePreset;
    if (!exe) return;
    const next = (state.app.game_bindings || []).filter((b) => b.exe.toLowerCase() !== exe);
    next.push({ exe, preset });
    await invoke('set_game_bindings', { bindings: next });
    state.app.game_bindings = next;
    renderInspector();
    showToast(tr(state.lang, 'toastBindingAdded'));
  } else if (action === 'quit-app') {
    await flushSave();
    await invoke('quit_app');
  }
}

function activeMonitorRect(p) {
  const idx = p.position?.monitor ?? -1;
  if (idx >= 0 && state.monitors[idx]) return state.monitors[idx];
  return state.monitors.find((m) => m.primary) || state.monitors[0] || { center_x: 960, center_y: 540 };
}

async function activatePreset(name) {
  await flushSave();
  try {
    const res = await invoke('activate_preset', { name });
    state.activePreset = res.active_preset;
    state.presets[name] = res.preset;
    state.undoStack = [];
    updateUndoButton();
    loadCustomImage(res.custom_image_data_url);
    syncChrome();
    renderInspector();
  } catch (e) {
    showToast(e.message);
  }
}

function applyPresetsState(res) {
  state.activePreset = res.active_preset;
  state.presets = res.presets;
  if (res.game_bindings) state.app.game_bindings = res.game_bindings;
  state.undoStack = [];
  updateUndoButton();
  loadCustomImage(res.custom_image_data_url);
  syncChrome();
  renderInspector();
}

async function setLanguage(lang) {
  state.lang = lang;
  if (state.app) state.app.language = lang;
  await invoke('set_language', { language: lang }).catch(() => {});
  syncChrome();
  renderInspector();
}

// ===========================================================================
// HSV 调色盘引擎
// ===========================================================================

function openColorPopover(anchorEl, path, defaultHex) {
  const pop = document.getElementById('colorPopover');
  const current = String(getByPath(currentPreset(), path) || defaultHex);
  state.colorTarget = { path, defaultHex, anchorEl };
  state.hsv = hexToHsv(current);

  const rect = anchorEl.getBoundingClientRect();
  const left = Math.min(window.innerWidth - 260, Math.max(12, rect.left));
  const top = rect.bottom + 260 > window.innerHeight ? Math.max(48, rect.top - 255) : rect.bottom + 6;
  pop.style.left = `${left}px`;
  pop.style.top = `${top}px`;
  pop.classList.remove('hidden');

  document.getElementById('hsvHueSlider').value = Math.round(state.hsv.h);
  renderHsvUi();
}

function closeColorPopover() {
  document.getElementById('colorPopover')?.classList.add('hidden');
  state.colorTarget = null;
}

function renderHsvUi() {
  const hex = hsvToHex(state.hsv.h, state.hsv.s, state.hsv.v);
  const canvas = document.getElementById('hsvSvCanvas');
  const ctx = canvas.getContext('2d');
  const w = canvas.width;
  const h = canvas.height;

  ctx.fillStyle = `hsl(${state.hsv.h}, 100%, 50%)`;
  ctx.fillRect(0, 0, w, h);
  const gW = ctx.createLinearGradient(0, 0, w, 0);
  gW.addColorStop(0, '#fff');
  gW.addColorStop(1, 'rgba(255,255,255,0)');
  ctx.fillStyle = gW;
  ctx.fillRect(0, 0, w, h);
  const gB = ctx.createLinearGradient(0, 0, 0, h);
  gB.addColorStop(0, 'rgba(0,0,0,0)');
  gB.addColorStop(1, '#000');
  ctx.fillStyle = gB;
  ctx.fillRect(0, 0, w, h);

  const px = state.hsv.s * w;
  const py = (1 - state.hsv.v) * h;
  ctx.beginPath();
  ctx.arc(px, py, 6, 0, Math.PI * 2);
  ctx.strokeStyle = '#fff';
  ctx.lineWidth = 2;
  ctx.stroke();
  ctx.beginPath();
  ctx.arc(px, py, 7.2, 0, Math.PI * 2);
  ctx.strokeStyle = 'rgba(0,0,0,0.55)';
  ctx.lineWidth = 1;
  ctx.stroke();

  document.getElementById('hsvPreview').style.background = hex;
  const hexInput = document.getElementById('hsvHexInput');
  if (document.activeElement !== hexInput) hexInput.value = hex;
}

function commitColorFromHsv(undo = false) {
  if (!state.colorTarget) return;
  const hex = hsvToHex(state.hsv.h, state.hsv.s, state.hsv.v);
  const { path, anchorEl } = state.colorTarget;
  mutatePreset((p) => {
    setByPath(p, path, hex);
    if (path === 'color' && !p.multicolor) {
      p.colors = { top: hex, bottom: hex, left: hex, right: hex };
    }
  }, { undo });

  // 即时刷新按钮色块文字，不关闭弹窗
  if (anchorEl) {
    const sw = anchorEl.querySelector('.color-swatch-box');
    const sp = anchorEl.querySelector('span:last-child');
    if (sw) sw.style.background = hex;
    if (sp) sp.textContent = hex;
  }
}

function initColorPopover() {
  const svCanvas = document.getElementById('hsvSvCanvas');
  const hueSlider = document.getElementById('hsvHueSlider');
  const hexInput = document.getElementById('hsvHexInput');
  const resetBtn = document.getElementById('hsvResetBtn');
  const swatchesBox = document.getElementById('hsvSwatches');

  swatchesBox.innerHTML = SWATCHES.map(
    (hex) => `<button class="swatch-dot" style="background:${hex}" data-pop-hex="${hex}" type="button"></button>`
  ).join('');
  swatchesBox.addEventListener('click', (e) => {
    const btn = e.target.closest('[data-pop-hex]');
    if (!btn) return;
    state.hsv = hexToHsv(btn.dataset.popHex);
    hueSlider.value = Math.round(state.hsv.h);
    renderHsvUi();
    commitColorFromHsv(true);
  });

  let dragging = false;
  let undoPushed = false;
  const pickSv = (e) => {
    const r = svCanvas.getBoundingClientRect();
    state.hsv.s = Math.max(0, Math.min(1, (e.clientX - r.left) / r.width));
    state.hsv.v = Math.max(0, Math.min(1, 1 - (e.clientY - r.top) / r.height));
    renderHsvUi();
    commitColorFromHsv(!undoPushed);
    undoPushed = true;
  };
  svCanvas.addEventListener('pointerdown', (e) => {
    dragging = true;
    undoPushed = false;
    svCanvas.setPointerCapture(e.pointerId);
    pickSv(e);
  });
  svCanvas.addEventListener('pointermove', (e) => { if (dragging) pickSv(e); });
  svCanvas.addEventListener('pointerup', () => { dragging = false; });

  let hueUndo = false;
  hueSlider.addEventListener('pointerdown', () => { hueUndo = false; });
  hueSlider.addEventListener('input', () => {
    state.hsv.h = Number(hueSlider.value);
    renderHsvUi();
    commitColorFromHsv(!hueUndo);
    hueUndo = true;
  });

  hexInput.addEventListener('input', () => {
    const clean = hexInput.value.trim();
    if (/^#?[0-9a-fA-F]{6}$/.test(clean)) {
      const full = clean.startsWith('#') ? clean.toUpperCase() : `#${clean.toUpperCase()}`;
      state.hsv = hexToHsv(full);
      hueSlider.value = Math.round(state.hsv.h);
      renderHsvUi();
      commitColorFromHsv(true);
    }
  });

  resetBtn.addEventListener('click', () => {
    if (!state.colorTarget) return;
    state.hsv = hexToHsv(state.colorTarget.defaultHex);
    hueSlider.value = Math.round(state.hsv.h);
    renderHsvUi();
    commitColorFromHsv(true);
  });

  document.addEventListener('mousedown', (e) => {
    const pop = document.getElementById('colorPopover');
    if (pop.classList.contains('hidden')) return;
    if (!pop.contains(e.target) && !e.target.closest('[data-color-pick]')) {
      closeColorPopover();
    }
  });
}

// ===========================================================================
// 键盘快捷键录制 & 全局撤销
// ===========================================================================

function formatHotkeyEvent(e) {
  const key = e.key;
  if (['Control', 'Alt', 'Shift', 'Meta'].includes(key)) return null;

  let token = '';
  if (/^F([1-9]|1[0-9]|2[0-4])$/i.test(key)) token = key.toUpperCase();
  else if (/^[a-zA-Z0-9]$/.test(key)) token = key.toUpperCase();
  else {
    const map = {
      ' ': 'Space', Tab: 'Tab', Enter: 'Enter', Insert: 'Insert', Home: 'Home', End: 'End',
      PageUp: 'PgUp', PageDown: 'PgDn', ArrowUp: 'Up', ArrowDown: 'Down', ArrowLeft: 'Left', ArrowRight: 'Right',
      '-': '-', '=': '=', '[': '[', ']': ']', '\\': '\\', ';': ';', "'": "'", ',': ',', '.': '.', '/': '/', '`': '`',
    };
    token = map[key] || '';
  }
  if (!token) return null;

  const mods = [];
  if (e.ctrlKey) mods.push('Ctrl');
  if (e.altKey) mods.push('Alt');
  if (e.shiftKey) mods.push('Shift');
  if (e.metaKey) mods.push('Win');
  mods.push(token);
  return mods.join('+');
}

// ===========================================================================
// 初始化与全局事件绑定
// ===========================================================================

function initShellEvents() {
  // 标题栏拖拽 & 双击最大化
  const tb = document.getElementById('titlebar');
  tb.addEventListener('mousedown', (e) => {
    if (e.button !== 0) return;
    if (e.target.closest('button, input, .preset-dropdown')) return;
    invoke('window_action', { action: 'drag' }).catch(() => {});
  });
  tb.addEventListener('dblclick', (e) => {
    if (e.target.closest('button, input, .preset-dropdown')) return;
    invoke('window_action', { action: 'maximize' }).catch(() => {});
  });

  // 8 向缩放热区
  document.querySelectorAll('.resize-handle').forEach((el) => {
    el.addEventListener('mousedown', (e) => {
      if (e.button !== 0) return;
      invoke('window_action', { action: 'resize', direction: el.dataset.resize }).catch(() => {});
    });
  });

  document.getElementById('winMinBtn').addEventListener('click', () => invoke('window_action', { action: 'minimize' }));
  document.getElementById('winMaxBtn').addEventListener('click', () => invoke('window_action', { action: 'maximize' }));
  document.getElementById('winCloseBtn').addEventListener('click', async () => {
    try {
      await Promise.race([flushSave(), new Promise((r) => setTimeout(r, 250))]);
    } catch {}
    invoke('window_action', { action: 'close' }).catch(() => {});
  });

  // 顶部快捷预设下拉
  const dd = document.getElementById('presetDropdown');
  document.getElementById('presetPillBtn').addEventListener('click', (e) => {
    e.stopPropagation();
    dd.classList.toggle('open');
  });
  dd.addEventListener('click', (e) => {
    const btn = e.target.closest('[data-pick-preset]');
    if (!btn) return;
    dd.classList.remove('open');
    activatePreset(btn.dataset.pickPreset);
  });
  document.addEventListener('click', (e) => {
    if (!e.target.closest('#presetSwitcher')) dd.classList.remove('open');
  });

  // 桌面准星显隐开关
  document.getElementById('overlayToggleBtn').addEventListener('click', async () => {
    const res = await invoke('toggle_visible', { visible: !state.visible });
    state.visible = !!res.visible;
    syncChrome();
  });

  // 撤销与重置
  document.getElementById('undoBtn').addEventListener('click', performUndo);
  document.getElementById('resetBtn').addEventListener('click', () => {
    const base = defaultPreset();
    mutatePreset((p) => {
      // 保留位置、热键与手柄，只重置样式
      p.shape = base.shape;
      p.size = base.size;
      p.thickness = base.thickness;
      p.opacity = base.opacity;
      p.color = base.color;
      p.colors = base.colors;
      p.multicolor = false;
      p.rotation = 0;
      p.outline = base.outline;
      p.hollow = base.hollow;
    }, { immediate: true, rerender: true });
    showToast(tr(state.lang, 'toastReset'));
  });

  document.getElementById('langToggleBtn').addEventListener('click', () => {
    setLanguage(state.lang === 'zh' ? 'en' : 'zh');
  });

  // 左侧导航切换
  document.getElementById('navList').addEventListener('click', (e) => {
    const btn = e.target.closest('.nav-item');
    if (!btn) return;
    state.tab = btn.dataset.tab;
    state.recordingSlot = null;
    document.querySelectorAll('.nav-item').forEach((n) => n.classList.toggle('active', n === btn));
    syncChrome();
    renderInspector();
  });

  // 右侧舞台控制
  document.getElementById('stageCanvasWrap').addEventListener('click', triggerFireTest);
  document.getElementById('stageFireBtn').addEventListener('click', triggerFireTest);
  document.getElementById('stageCenterBtn').addEventListener('click', () => {
    mutatePreset((p) => {
      p.position.x = 'center';
      p.position.y = 'center';
    }, { immediate: true, rerender: state.tab === 'motion' });
  });

  document.getElementById('zoomGroup').addEventListener('click', (e) => {
    const btn = e.target.closest('.zoom-btn');
    if (!btn) return;
    state.stageZoom = Number(btn.dataset.zoom);
    document.querySelectorAll('.zoom-btn').forEach((b) => b.classList.toggle('active', b === btn));
    drawStage();
  });

  document.getElementById('bgSwitcher').addEventListener('click', (e) => {
    const btn = e.target.closest('.bg-chip');
    if (!btn) return;
    state.stageBg = btn.dataset.bg;
    document.querySelectorAll('.bg-chip').forEach((b) => b.classList.toggle('active', b === btn));
    drawStage();
  });

  // 全局键盘：热键录制 + Ctrl+Z 撤销
  window.addEventListener('keydown', (e) => {
    if (state.recordingSlot) {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === 'Escape') {
        state.recordingSlot = null;
        renderInspector();
        return;
      }
      if (e.key === 'Backspace' || e.key === 'Delete') {
        const field = state.recordingSlot === 'toggle' ? 'hotkey_toggle' : 'hotkey_next_profile';
        state.recordingSlot = null;
        mutatePreset((p) => { p[field] = ''; }, { immediate: true, rerender: true });
        return;
      }
      const combo = formatHotkeyEvent(e);
      if (combo) {
        const field = state.recordingSlot === 'toggle' ? 'hotkey_toggle' : 'hotkey_next_profile';
        state.recordingSlot = null;
        mutatePreset((p) => { p[field] = combo; }, { immediate: true, rerender: true });
      }
      return;
    }

    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z' && !e.target.closest('input, textarea')) {
      e.preventDefault();
      performUndo();
    }
  });

  window.addEventListener('resize', () => drawStage());
  window.addEventListener('beforeunload', () => {
    if (state.dirty) flushSave();
  });
}

async function bootstrap() {
  initShellEvents();
  initColorPopover();
  const snap = await invoke('init');
  state.version = snap.version || '2.0.0';
  state.app = snap.app;
  state.lang = snap.app?.language === 'en' ? 'en' : 'zh';
  state.activePreset = snap.active_preset || 'default';
  state.presets = snap.presets || { default: defaultPreset() };
  state.monitors = snap.monitors || [];
  state.runningApps = snap.running_apps || [];
  state.visible = snap.visible ?? true;
  state.backendConnected = !!snap.backend_connected;
  state.glassActive = snap.glass_active || 'acrylic';
  if (currentPreset()?.shape !== 'custom_image') {
    state.lastVectorShape = currentPreset()?.shape || 'cross';
  }
  loadCustomImage(snap.custom_image_data_url);

  applyGlassCss();
  syncChrome();
  renderInspector();
}

// ===========================================================================
// 颜色转换 & 工具函数
// ===========================================================================

function getByPath(obj, path) {
  return path.split('.').reduce((acc, k) => (acc ? acc[k] : undefined), obj);
}

function setByPath(obj, path, val) {
  const parts = path.split('.');
  let cur = obj;
  for (let i = 0; i < parts.length - 1; i++) {
    if (!cur[parts[i]]) cur[parts[i]] = {};
    cur = cur[parts[i]];
  }
  cur[parts[parts.length - 1]] = val;
}

function escHtml(s) {
  return String(s ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function hexToHsv(hex) {
  const clean = String(hex || '#FF3B30').replace('#', '');
  const r = parseInt(clean.slice(0, 2), 16) / 255 || 0;
  const g = parseInt(clean.slice(2, 4), 16) / 255 || 0;
  const b = parseInt(clean.slice(4, 6), 16) / 255 || 0;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const d = max - min;
  let h = 0;
  if (d !== 0) {
    if (max === r) h = 60 * (((g - b) / d) % 6);
    else if (max === g) h = 60 * ((b - r) / d + 2);
    else h = 60 * ((r - g) / d + 4);
  }
  if (h < 0) h += 360;
  const s = max === 0 ? 0 : d / max;
  return { h, s, v: max };
}

function hsvToHex(h, s, v) {
  const c = v * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = v - c;
  let r = 0, g = 0, b = 0;
  if (h < 60) [r, g, b] = [c, x, 0];
  else if (h < 120) [r, g, b] = [x, c, 0];
  else if (h < 180) [r, g, b] = [0, c, x];
  else if (h < 240) [r, g, b] = [0, x, c];
  else if (h < 300) [r, g, b] = [x, 0, c];
  else [r, g, b] = [c, 0, x];
  const toHex = (n) => Math.round((n + m) * 255).toString(16).padStart(2, '0').toUpperCase();
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

// ===========================================================================
// 浏览器独立预览 Mock（开发调试用，WebView2 内永不触发）
// ===========================================================================

let mockState = null;

async function mockInvoke(type, payload) {
  if (!mockState) {
    const pDefault = {
      ...defaultPreset(),
      shape: 'hollow_cross_dot',
      size: 14,
      thickness: 2,
      color: '#00F5D4',
      hollow: { gap: 4, center_dot_size: 2.5 },
      outline: { enabled: true, color: '#000000', opacity: 0.9, thickness: 1 },
      dynamic: { fire_expand_px: 10, recover_ms: 120, recoil_indicator: true },
      hotkey_toggle: 'Ctrl+F1',
      hotkey_next_profile: 'Ctrl+F2',
    };
    const pApex = { ...defaultPreset(), ...TEMPLATES[3].patch };
    const pVal = { ...defaultPreset(), ...TEMPLATES[1].patch };
    mockState = {
      version: '2.0.0',
      app: {
        schema: 1,
        language: 'zh',
        theme: 'dark',
        autostart: true,
        glass: { mode: 'acrylic', level: 0.78 },
        last_preset: 'default',
        game_bindings: [
          { exe: 'r5apex.exe', preset: 'apex' },
          { exe: 'valorant-win64-shipping.exe', preset: 'valorant' },
        ],
      },
      active_preset: 'default',
      presets: { default: pDefault, apex: pApex, valorant: pVal },
      monitors: [
        { index: 0, width: 2560, height: 1440, left: 0, top: 0, center_x: 1280, center_y: 720, primary: true },
        { index: 1, width: 1920, height: 1080, left: 2560, top: 0, center_x: 3520, center_y: 540, primary: false },
      ],
      running_apps: [
        { exe: 'r5apex.exe', title: 'Apex Legends' },
        { exe: 'cs2.exe', title: 'Counter-Strike 2' },
        { exe: 'chrome.exe', title: 'Google Chrome' },
      ],
      visible: true,
      backend_connected: true,
      glass_active: 'acrylic',
      custom_image_data_url: null,
    };
  }

  switch (type) {
    case 'init': return deepClone(mockState);
    case 'update_preset':
      if (payload.name && payload.preset) mockState.presets[payload.name] = deepClone(payload.preset);
      return { saved: !!payload.save };
    case 'activate_preset':
      mockState.active_preset = payload.name;
      return { active_preset: payload.name, preset: deepClone(mockState.presets[payload.name]), custom_image_data_url: null };
    case 'create_preset':
      mockState.presets[payload.name] = deepClone(payload.preset);
      mockState.active_preset = payload.name;
      return { active_preset: mockState.active_preset, presets: deepClone(mockState.presets) };
    case 'duplicate_preset': {
      const n = `${payload.name} copy`;
      mockState.presets[n] = deepClone(mockState.presets[payload.name]);
      mockState.active_preset = n;
      return { active_preset: n, presets: deepClone(mockState.presets) };
    }
    case 'rename_preset':
      mockState.presets[payload.to] = mockState.presets[payload.from];
      delete mockState.presets[payload.from];
      if (mockState.active_preset === payload.from) mockState.active_preset = payload.to;
      return { active_preset: mockState.active_preset, presets: deepClone(mockState.presets) };
    case 'delete_preset':
      delete mockState.presets[payload.name];
      if (mockState.active_preset === payload.name) mockState.active_preset = 'default';
      return { active_preset: mockState.active_preset, presets: deepClone(mockState.presets) };
    case 'toggle_visible':
      mockState.visible = payload.visible ?? !mockState.visible;
      return { visible: mockState.visible };
    case 'set_glass':
      mockState.app.glass = { mode: payload.mode, level: payload.level };
      return { mode: payload.mode, level: payload.level, glass_active: payload.mode === 'off' ? 'none' : payload.mode };
    case 'refresh_monitors': return deepClone(mockState.monitors);
    case 'refresh_running_apps': return deepClone(mockState.running_apps);
    default: return { ok: true };
  }
}

bootstrap();
