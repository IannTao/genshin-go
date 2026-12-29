/* Genshin-Go page-in review tool.
   Hover highlight, click selection, numbered annotations, live text edits,
   layout micro-adjustments, Markdown export and localStorage drafts. */
(function () {
  'use strict';

  var PROP_META = {
    padding: { css: 'padding', label: '内边距' },
    gap: { css: 'gap', label: '间距' },
    fontSize: { css: 'font-size', label: '字号' },
    borderRadius: { css: 'border-radius', label: '圆角' },
    gridTemplateColumns: { css: 'grid-template-columns', label: '列数' },
    display: { css: 'display', label: '显隐' }
  };

  function esc(value) {
    return String(value == null ? '' : value)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  function mdText(value) {
    return String(value == null ? '' : value).replace(/`/g, '\\`').replace(/\r?\n/g, ' ');
  }

  function shorten(value, max) {
    var s = String(value == null ? '' : value).replace(/\s+/g, ' ').trim();
    if (s.length > max) return s.slice(0, max - 1) + '…';
    return s;
  }

  function clamp(value, min, max) {
    return Math.max(min, Math.min(max, value));
  }

  function attach(ctx) {
    var host = ctx.host;
    var win = ctx.win;
    var workspace = ctx.workspace;
    var icons = ctx.icons || {};
    var pageName = ctx.pageName || '设计页';
    var storageKey = 'gg-design-review:v1:' + pageName;

    var overlay = document.createElement('div');
    overlay.className = 'gg-review-overlay';
    overlay.setAttribute('aria-hidden', 'true');
    overlay.innerHTML =
      '<div class="gg-review-hover" id="ggReviewHover"></div>' +
      '<div class="gg-review-hover-label" id="ggReviewHoverLabel"></div>' +
      '<div class="gg-review-select" id="ggReviewSelect"></div>' +
      '<div class="gg-review-badges" id="ggReviewBadges"></div>';
    win.appendChild(overlay);

    var hoverBox = overlay.querySelector('#ggReviewHover');
    var hoverLabel = overlay.querySelector('#ggReviewHoverLabel');
    var selectBox = overlay.querySelector('#ggReviewSelect');
    var badgesEl = overlay.querySelector('#ggReviewBadges');

    var panel = document.createElement('aside');
    panel.className = 'gg-review-panel';
    panel.id = 'ggReviewPanel';
    panel.setAttribute('aria-label', '审阅批注面板');
    panel.innerHTML =
      '<div class="gg-review-head">' +
        '<div><span class="gg-review-title">审阅批注</span><span class="gg-review-page" id="ggReviewPageName"></span></div>' +
        '<span class="gg-review-count" id="ggReviewCount">批注 0 · 改动 0</span>' +
      '</div>' +
      '<div class="gg-review-scroll">' +
        '<section class="gg-review-block" id="ggReviewSelectedBlock"></section>' +
        '<section class="gg-review-block" id="ggReviewTextBlock"></section>' +
        '<section class="gg-review-block" id="ggReviewLayoutBlock"></section>' +
        '<section class="gg-review-block" id="ggReviewAnnoBlock"></section>' +
        '<section class="gg-review-block" id="ggReviewRecordsBlock"></section>' +
      '</div>' +
      '<div class="gg-review-foot">' +
        '<button type="button" class="gg-btn sm primary" data-review-act="copy">' + (icons.copy || '') + '<span>一键复制修改清单</span></button>' +
        '<button type="button" class="gg-btn sm" data-review-act="clear" id="ggReviewClearBtn">清空全部</button>' +
      '</div>';
    workspace.appendChild(panel);

    var selectedBlock = panel.querySelector('#ggReviewSelectedBlock');
    var textBlock = panel.querySelector('#ggReviewTextBlock');
    var layoutBlock = panel.querySelector('#ggReviewLayoutBlock');
    var annoBlock = panel.querySelector('#ggReviewAnnoBlock');
    var recordsBlock = panel.querySelector('#ggReviewRecordsBlock');
    var pageNameEl = panel.querySelector('#ggReviewPageName');
    var countEl = panel.querySelector('#ggReviewCount');

    var state = {
      active: false,
      selectedEl: null,
      hoverEl: null,
      annotations: [],
      textEdits: [],
      tweaks: [],
      nextId: 1,
      editingAnnId: null,
      editingAnnDraft: '',
      newAnnoDraft: '',
      raf: null,
      clearArmedUntil: 0,
      clearTimer: null,
      copyModal: null
    };

    // ----- Element/selector/label helpers -----
    function escapeAttr(value) {
      return String(value == null ? '' : value).replace(/\\/g, '\\\\').replace(/"/g, '\\"');
    }

    function selectorFor(el) {
      if (!el || el.nodeType !== 1) return '';
      if (el.id) {
        var idSel = '#' + (window.CSS && window.CSS.escape ? window.CSS.escape(el.id) : el.id);
        try {
          if (win.querySelectorAll(idSel).length === 1) return idSel;
        } catch (err) { /* fall through */ }
      }
      var lbl = el.getAttribute('data-gg-label');
      if (lbl) {
        var attrSel = '[data-gg-label="' + escapeAttr(lbl) + '"]';
        try {
          if (win.querySelectorAll(attrSel).length === 1) return attrSel;
        } catch (err) { /* fall through */ }
      }
      var parts = [];
      var cur = el;
      while (cur && cur !== win && cur.nodeType === 1) {
        if (cur.id) {
          var curIdSel = '#' + (window.CSS && window.CSS.escape ? window.CSS.escape(cur.id) : cur.id);
          try {
            if (win.querySelectorAll(curIdSel).length === 1) {
              parts.unshift(curIdSel);
              return parts.join(' > ');
            }
          } catch (err) { /* continue path */ }
        }
        var same = 1;
        var sib = cur;
        while ((sib = sib.previousElementSibling)) {
          if (sib.tagName === cur.tagName) same += 1;
        }
        parts.unshift(cur.tagName.toLowerCase() + ':nth-of-type(' + same + ')');
        cur = cur.parentElement;
      }
      return parts.join(' > ');
    }

    function resolve(selector) {
      if (!selector) return null;
      try { return win.querySelector(selector); } catch (err) { return null; }
    }

    function categoryFor(el) {
      var tag = el.tagName ? el.tagName.toLowerCase() : '';
      if (/^h[1-6]$/.test(tag)) return '标题';
      if (tag === 'button') return '按钮';
      if (tag === 'input' || tag === 'textarea' || tag === 'select') return '输入控件';
      if (tag === 'nav') return '导航区';
      if (tag === 'aside') return '侧栏';
      if (tag === 'header') return '顶栏';
      if (tag === 'main') return '主内容区';
      if (tag === 'svg') return '图标';
      if (tag === 'span') return '文本节点';
      if (tag === 'p') return '段落';
      if (tag === 'a') return '链接';
      if (tag === 'table') return '表格';
      if (el.classList && el.classList.contains('gg-card')) return '卡片';
      if (el.classList && el.classList.contains('gg-pill')) return '胶囊';
      if (el.classList && el.classList.contains('gg-btn')) return '按钮';
      return '区块（' + tag + '）';
    }

    function labelFor(el) {
      if (!el) return '';
      var dl = el.getAttribute('data-gg-label');
      if (dl && dl.trim()) return shorten(dl, 36);
      var aria = el.getAttribute('aria-label');
      if (aria && aria.trim()) return shorten(aria, 28);
      var tag = el.tagName ? el.tagName.toLowerCase() : '';
      var text = shorten(el.textContent || '', 24);
      var isButton = tag === 'button' || el.getAttribute('role') === 'button';
      var isHeading = /^h[1-6]$/.test(tag) ||
        (el.classList && (el.classList.contains('gg-page-title') || el.classList.contains('gg-card-heading')));
      if ((isButton || isHeading) && text) return text;
      if (text && el.children.length === 0) return text;
      return categoryFor(el);
    }

    function directTextInfo(el) {
      if (!el) return null;
      for (var i = 0; i < el.childNodes.length; i += 1) {
        var node = el.childNodes[i];
        if (node.nodeType === 3 && node.nodeValue && node.nodeValue.trim().length > 0) {
          return { node: node, index: i, originalFull: node.nodeValue, original: node.nodeValue.trim() };
        }
      }
      return null;
    }

    function nodeForRecord(el, rec) {
      if (!el) return null;
      if (rec && typeof rec.nodeIndex === 'number') {
        var candidate = el.childNodes[rec.nodeIndex];
        if (candidate && candidate.nodeType === 3) return { node: candidate, index: rec.nodeIndex };
      }
      return directTextInfo(el);
    }

    function cssPropFor(property) {
      var meta = PROP_META[property];
      return meta ? meta.css : property;
    }

    function readLayoutValues(el) {
      var cs = window.getComputedStyle(el);
      var padTop = parseFloat(cs.paddingTop);
      if (isNaN(padTop)) padTop = 0;
      var padShorthand = cs.padding || (padTop + 'px');
      var rowGap = parseFloat(cs.rowGap);
      var colGap = parseFloat(cs.columnGap);
      if (isNaN(rowGap)) rowGap = colGap;
      if (isNaN(rowGap)) rowGap = 0;
      if (isNaN(colGap)) colGap = rowGap;
      var gapText = Math.abs(rowGap - colGap) < 0.5
        ? Math.round(rowGap) + 'px'
        : Math.round(rowGap) + 'px ' + Math.round(colGap) + 'px';
      var fontNum = parseFloat(cs.fontSize);
      if (isNaN(fontNum)) fontNum = 13;
      var radiusNum = parseFloat(cs.borderTopLeftRadius);
      if (isNaN(radiusNum)) radiusNum = 0;
      var isGrid = cs.display === 'grid' || cs.display === 'inline-grid';
      var cols = 0;
      if (isGrid) {
        var ct = cs.gridTemplateColumns;
        cols = ct && ct !== 'none' ? ct.split(/\s+/).filter(Boolean).length : 1;
        if (cols < 1) cols = 1;
      }
      return {
        padding: { val: Math.max(0, Math.round(padTop)), display: padShorthand.trim() },
        gap: { val: Math.max(0, Math.round(rowGap)), display: gapText },
        fontSize: { val: clamp(Math.round(fontNum), 11, 30), display: Math.round(fontNum) + 'px' },
        borderRadius: { val: clamp(Math.round(radiusNum), 0, 6), display: Math.round(radiusNum) + 'px' },
        isGrid: isGrid,
        columns: { val: cols || 1, display: (cols || 1) + ' 列' },
        display: { val: cs.display, display: '显示' }
      };
    }

    function findTweak(selector, property) {
      for (var i = 0; i < state.tweaks.length; i += 1) {
        if (state.tweaks[i].selector === selector && state.tweaks[i].property === property) return state.tweaks[i];
      }
      return null;
    }

    function findTextEdit(selector) {
      for (var i = 0; i < state.textEdits.length; i += 1) {
        if (state.textEdits[i].selector === selector) return state.textEdits[i];
      }
      return null;
    }

    function findAnnotation(id) {
      for (var i = 0; i < state.annotations.length; i += 1) {
        if (state.annotations[i].id === id) return state.annotations[i];
      }
      return null;
    }

    // ----- Storage -----
    function saveState() {
      try {
        window.localStorage.setItem(storageKey, JSON.stringify({
          version: 1,
          pageName: pageName,
          annotations: state.annotations,
          textEdits: state.textEdits,
          tweaks: state.tweaks
        }));
      } catch (err) { /* storage may be blocked in private mode */ }
    }

    function clearStoredState() {
      try { window.localStorage.removeItem(storageKey); } catch (err) { /* ignore */ }
    }

    function normalizeLoaded(data) {
      if (!data || typeof data !== 'object') return;
      state.annotations = Array.isArray(data.annotations) ? data.annotations.filter(function (a) {
        return a && a.selector && typeof a.note === 'string';
      }).map(function (a) {
        return {
          id: Number(a.id) || 0,
          selector: String(a.selector),
          label: String(a.label || '元素'),
          note: String(a.note)
        };
      }) : [];
      state.textEdits = Array.isArray(data.textEdits) ? data.textEdits.filter(function (t) {
        return t && t.selector && typeof t.originalFull === 'string';
      }).map(function (t) {
        return {
          id: Number(t.id) || 0,
          selector: String(t.selector),
          label: String(t.label || '元素'),
          original: String(t.original || ''),
          originalFull: String(t.originalFull),
          current: String(t.current == null ? '' : t.current),
          nodeIndex: Number(t.nodeIndex) || 0
        };
      }) : [];
      state.tweaks = Array.isArray(data.tweaks) ? data.tweaks.filter(function (t) {
        return t && t.selector && t.property && typeof t.newValue === 'string';
      }).map(function (t) {
        return {
          id: Number(t.id) || 0,
          selector: String(t.selector),
          label: String(t.label || '元素'),
          property: String(t.property),
          cssProp: String(t.cssProp || cssPropFor(t.property)),
          propLabel: String(t.propLabel || (PROP_META[t.property] && PROP_META[t.property].label) || t.property),
          originalInline: String(t.originalInline || ''),
          originalPriority: String(t.originalPriority || ''),
          originalDisplay: String(t.originalDisplay || '默认'),
          originalNumber: t.originalNumber,
          newValue: String(t.newValue),
          newLabel: String(t.newLabel || t.newValue),
          newNumber: t.newNumber
        };
      }) : [];

      var maxId = 0;
      state.annotations.concat(state.textEdits, state.tweaks).forEach(function (item) {
        if (!item.id) item.id = ++maxId;
        else if (item.id > maxId) maxId = item.id;
      });
      state.nextId = maxId + 1;

      state.textEdits.forEach(function (rec) {
        var el = resolve(rec.selector);
        if (!el) return;
        var info = nodeForRecord(el, rec);
        if (info) info.node.nodeValue = rec.current;
      });
      state.tweaks.forEach(function (t) {
        var el = resolve(t.selector);
        if (!el) return;
        el.style.setProperty(t.cssProp || cssPropFor(t.property), t.newValue);
      });
    }

    function loadState() {
      var raw = null;
      try { raw = window.localStorage.getItem(storageKey); } catch (err) { return; }
      if (!raw) return;
      try { normalizeLoaded(JSON.parse(raw)); } catch (err) { /* ignore broken draft */ }
    }

    // ----- Overlay geometry -----
    function rectInWindow(el) {
      if (!el || !el.isConnected) return null;
      var wr = win.getBoundingClientRect();
      if (!wr.width || !wr.height) return null;
      var scale = wr.width / 1920;
      if (!scale || !isFinite(scale)) scale = 1;
      var er = el.getBoundingClientRect();
      if (er.width <= 0 || er.height <= 0) return null;
      return {
        x: (er.left - wr.left) / scale,
        y: (er.top - wr.top) / scale,
        w: er.width / scale,
        h: er.height / scale
      };
    }

    function setBox(box, rect) {
      if (!rect) {
        box.classList.remove('is-visible');
        return;
      }
      box.classList.add('is-visible');
      box.style.left = Math.round(rect.x) + 'px';
      box.style.top = Math.round(rect.y) + 'px';
      box.style.width = Math.max(1, Math.round(rect.w)) + 'px';
      box.style.height = Math.max(1, Math.round(rect.h)) + 'px';
    }

    function syncOverlay() {
      if (!state.active) {
        hoverBox.classList.remove('is-visible');
        hoverLabel.classList.remove('is-visible');
        selectBox.classList.remove('is-visible');
        return;
      }
      var hoverRect = state.hoverEl && state.hoverEl !== state.selectedEl ? rectInWindow(state.hoverEl) : null;
      setBox(hoverBox, hoverRect);
      if (hoverRect) {
        hoverLabel.classList.add('is-visible');
        var lx = clamp(Math.round(hoverRect.x), 0, 1920 - 260);
        var ly = hoverRect.y >= 24 ? Math.round(hoverRect.y) - 20 : Math.round(hoverRect.y) + 4;
        hoverLabel.style.left = lx + 'px';
        hoverLabel.style.top = Math.max(0, ly) + 'px';
      } else {
        hoverLabel.classList.remove('is-visible');
      }

      var selectRect = state.selectedEl ? rectInWindow(state.selectedEl) : null;
      setBox(selectBox, selectRect);

      for (var i = 0; i < state.annotations.length; i += 1) {
        var badge = badgesEl.children[i];
        if (!badge) continue;
        var rect = rectInWindow(resolve(state.annotations[i].selector));
        if (!rect) {
          badge.classList.remove('is-visible');
          continue;
        }
        badge.classList.add('is-visible');
        var bx = clamp(Math.round(rect.x - 2), 0, 1920 - 24);
        var by = clamp(Math.round(rect.y - 10), 0, 1280 - 24);
        badge.style.left = bx + 'px';
        badge.style.top = by + 'px';
      }
    }

    function startLoop() {
      if (state.raf) return;
      var tick = function () {
        if (!state.active) {
          state.raf = null;
          return;
        }
        syncOverlay();
        state.raf = window.requestAnimationFrame(tick);
      };
      state.raf = window.requestAnimationFrame(tick);
    }

    function stopLoop() {
      if (state.raf) window.cancelAnimationFrame(state.raf);
      state.raf = null;
    }

    // ----- Panel rendering -----
    function updateCount() {
      countEl.textContent = '批注 ' + state.annotations.length + ' · 改动 ' + (state.textEdits.length + state.tweaks.length);
    }

    function renderSelectedBlock() {
      var el = state.selectedEl;
      if (!el || !el.isConnected) {
        selectedBlock.innerHTML =
          '<div class="gg-review-block-title"><span>选中元素</span></div>' +
          '<p class="gg-review-hint">在左侧画布悬停并点选任意元素，开始批注、临时改文案或轻调参数。</p>';
        return;
      }
      var selector = selectorFor(el);
      var tag = el.tagName ? el.tagName.toLowerCase() : 'element';
      var hidden = window.getComputedStyle(el).display === 'none';
      selectedBlock.innerHTML =
        '<div class="gg-review-block-title"><span>选中元素</span>' +
          '<button type="button" class="gg-review-mini-btn" data-review-act="deselect">取消选中</button></div>' +
        '<div class="gg-review-selected-name" id="ggReviewSelectedName">' + esc(labelFor(el)) + '</div>' +
        '<code class="gg-review-selector" id="ggReviewSelectedSelector">' + esc(selector) + '</code>' +
        '<div class="gg-review-meta-line"><span>标签：' + esc(tag) + '</span><span>' + (hidden ? '已临时隐藏' : '可见') + '</span></div>';
    }

    function renderTextBlock() {
      var el = state.selectedEl;
      if (!el || !el.isConnected) {
        textBlock.innerHTML =
          '<div class="gg-review-block-title"><span>文案编辑</span></div>' +
          '<p class="gg-review-hint">选中含直接文本节点的元素后，可在此实时替换画面文字。</p>';
        return;
      }
      var info = directTextInfo(el);
      if (!info) {
        textBlock.innerHTML =
          '<div class="gg-review-block-title"><span>文案编辑</span></div>' +
          '<p class="gg-review-hint">该元素没有直接文本节点，可改选其中的标题、按钮或文字元素。</p>';
        return;
      }
      var selector = selectorFor(el);
      var rec = findTextEdit(selector);
      var value = rec ? rec.current : info.original;
      var original = rec ? rec.original : info.original;
      textBlock.innerHTML =
        '<div class="gg-review-block-title"><span>文案编辑</span><span>' + (rec ? '已修改' : '直接文本节点') + '</span></div>' +
        '<textarea class="gg-review-textarea" id="ggReviewTextInput" placeholder="输入后实时替换画面文字">' + esc(value) + '</textarea>' +
        '<div class="gg-review-text-diff" id="ggReviewTextDiff">' + textDiffHtml(original, value, !!rec) + '</div>';
    }

    function textDiffHtml(original, current, changed) {
      if (!changed) return '原文：<strong>' + esc(original) + '</strong>';
      return '差异：<span class="from">' + esc(original) + '</span> → <strong>' + esc(current) + '</strong>';
    }

    function updateTextDiff() {
      var el = state.selectedEl;
      var diffEl = panel.querySelector('#ggReviewTextDiff');
      if (!el || !diffEl) return;
      var rec = findTextEdit(selectorFor(el));
      if (rec) {
        diffEl.innerHTML = textDiffHtml(rec.original, rec.current, true);
      } else {
        var info = directTextInfo(el);
        if (info) diffEl.innerHTML = textDiffHtml(info.original, info.original, false);
      }
    }

    function sliderHtml(prop, label, min, max, step, value) {
      return '<div class="gg-review-slider">' +
        '<label class="gg-review-slider-label" for="ggReviewRange_' + prop + '">' + label + '</label>' +
        '<input type="range" id="ggReviewRange_' + prop + '" data-layout-prop="' + prop + '" min="' + min + '" max="' + max + '" step="' + step + '" value="' + value + '">' +
        '<output class="gg-review-slider-val" data-layout-val="' + prop + '">' + value + 'px</output>' +
      '</div>';
    }

    function renderLayoutBlock() {
      var el = state.selectedEl;
      if (!el || !el.isConnected) {
        layoutBlock.innerHTML =
          '<div class="gg-review-block-title"><span>轻调参</span></div>' +
          '<p class="gg-review-hint">选中元素后可实时调整内边距、间距、字号、圆角、列数与显隐。</p>';
        return;
      }
      var selector = selectorFor(el);
      var vals = readLayoutValues(el);
      var tPad = findTweak(selector, 'padding');
      var tGap = findTweak(selector, 'gap');
      var tFont = findTweak(selector, 'fontSize');
      var tRadius = findTweak(selector, 'borderRadius');
      var tCols = findTweak(selector, 'gridTemplateColumns');
      var tDisp = findTweak(selector, 'display');

      var padVal = tPad ? Math.round(parseFloat(tPad.newValue) || 0) : vals.padding.val;
      var gapVal = tGap ? Math.round(parseFloat(tGap.newValue) || 0) : vals.gap.val;
      var fontVal = tFont ? Math.round(parseFloat(tFont.newValue) || 13) : vals.fontSize.val;
      var radiusVal = tRadius ? Math.round(parseFloat(tRadius.newValue) || 0) : vals.borderRadius.val;
      var hidden = !!tDisp || window.getComputedStyle(el).display === 'none';

      var columnsHtml;
      if (vals.isGrid) {
        var activeCols = tCols ? parseInt(tCols.newNumber != null ? tCols.newNumber : tCols.newLabel, 10) : 0;
        var defaultCols = tCols && isFinite(Number(tCols.originalNumber)) ? Number(tCols.originalNumber) : vals.columns.val;
        var options = '<option value="default"' + (!tCols ? ' selected' : '') + '>保持默认</option>';
        [1, 2, 3, 4].forEach(function (n) {
          options += '<option value="' + n + '"' + (activeCols === n ? ' selected' : '') + '>' + n + ' 列</option>';
        });
        columnsHtml =
          '<div class="gg-review-field">' +
            '<label class="gg-review-field-label" for="ggReviewColumnsSelect">列数</label>' +
            '<select class="gg-review-field-select" id="ggReviewColumnsSelect">' + options + '</select>' +
          '</div>' +
          '<div class="gg-review-meta-line" id="ggReviewColumnsDetected"><span>自动识别网格</span><span>默认 ' + defaultCols + ' 列</span></div>';
      } else {
        columnsHtml =
          '<div class="gg-review-field">' +
            '<span class="gg-review-field-label">列数</span>' +
            '<select class="gg-review-field-select" id="ggReviewColumnsSelect" disabled>' +
              '<option>仅网格容器可调列数</option>' +
            '</select>' +
          '</div>';
      }

      layoutBlock.innerHTML =
        '<div class="gg-review-block-title"><span>轻调参</span><span>' + esc(el.tagName.toLowerCase()) + '</span></div>' +
        sliderHtml('padding', '内边距', 0, 64, 2, padVal) +
        sliderHtml('gap', '间距', 0, 48, 2, gapVal) +
        sliderHtml('fontSize', '字号', 11, 30, 1, fontVal) +
        sliderHtml('borderRadius', '圆角', 0, 6, 1, radiusVal) +
        columnsHtml +
        '<div class="gg-review-switch-row">' +
          '<div class="gg-review-switch-text"><strong>临时隐藏</strong><span>' + (hidden ? '已隐藏，可在修改记录里恢复' : '开启后在画布中隐藏该元素') + '</span></div>' +
          '<button type="button" class="gg-switch' + (hidden ? ' is-on' : '') + '" id="ggReviewHideToggle" aria-label="临时隐藏元素" aria-pressed="' + (hidden ? 'true' : 'false') + '"></button>' +
        '</div>';
    }

    function renderAnnoBlock() {
      var el = state.selectedEl;
      var listHtml = '';
      if (state.annotations.length === 0) {
        listHtml = '<p class="gg-review-hint">还没有编号批注。写下修改意见并保存后，画面会固定显示编号角标。</p>';
      } else {
        listHtml = state.annotations.map(function (a, idx) {
          var editing = state.editingAnnId === a.id;
          if (editing) {
            return '<div class="gg-review-ann" data-ann-id="' + a.id + '">' +
              '<div class="gg-review-ann-head"><span class="gg-review-num">' + (idx + 1) + '</span><span class="gg-review-ann-label" title="' + esc(a.label) + '">' + esc(a.label) + '</span></div>' +
              '<textarea class="gg-review-textarea" data-ann-edit-input="' + a.id + '" placeholder="修改批注内容">' + esc(state.editingAnnDraft) + '</textarea>' +
              '<div class="gg-review-ann-actions">' +
                '<button type="button" class="gg-review-mini-btn" data-ann-action="save-edit" data-id="' + a.id + '">保存</button>' +
                '<button type="button" class="gg-review-mini-btn" data-ann-action="cancel-edit" data-id="' + a.id + '">取消</button>' +
              '</div>' +
            '</div>';
          }
          return '<div class="gg-review-ann" data-ann-id="' + a.id + '">' +
            '<div class="gg-review-ann-head"><span class="gg-review-num">' + (idx + 1) + '</span><span class="gg-review-ann-label" title="' + esc(a.label) + '">' + esc(a.label) + '</span></div>' +
            '<div class="gg-review-ann-note">' + esc(a.note) + '</div>' +
            '<div class="gg-review-ann-actions">' +
              '<button type="button" class="gg-review-mini-btn" data-ann-action="locate" data-id="' + a.id + '">定位</button>' +
              '<button type="button" class="gg-review-mini-btn" data-ann-action="edit" data-id="' + a.id + '">编辑</button>' +
              '<button type="button" class="gg-review-mini-btn is-danger" data-ann-action="delete" data-id="' + a.id + '">删除</button>' +
            '</div>' +
          '</div>';
        }).join('');
      }

      annoBlock.innerHTML =
        '<div class="gg-review-block-title"><span>编号批注</span><span>' + state.annotations.length + ' 条</span></div>' +
        '<textarea class="gg-review-textarea" id="ggReviewAnnoInput" placeholder="' + (el ? '填写选中元素的修改意见…' : '先在左侧点选一个元素…') + '"' + (el ? '' : ' disabled') + '>' + esc(state.newAnnoDraft) + '</textarea>' +
        '<div class="gg-review-row"><button type="button" class="gg-btn sm primary" id="ggReviewAnnoSave"' + (el ? '' : ' disabled') + '>' + (icons.plus || '') + '<span>保存批注</span></button></div>' +
        '<div class="gg-review-ann-list" id="ggReviewAnnList">' + listHtml + '</div>';
    }

    function recordRow(kind, id, label, diffHtml, restoreLabel) {
      return '<div class="gg-review-record" data-record-kind="' + kind + '" data-record-id="' + id + '">' +
        '<div class="gg-review-record-body">' +
          '<span class="gg-review-record-label">' + esc(label) + '</span>' +
          '<span class="gg-review-record-diff">' + diffHtml + '</span>' +
        '</div>' +
        '<button type="button" class="gg-review-mini-btn" ' + (kind === 'text' ? 'data-restore-text="' + id + '"' : 'data-restore-tweak="' + id + '"') + '>' + esc(restoreLabel || '还原') + '</button>' +
      '</div>';
    }

    function renderRecordsBlock() {
      var html = '<div class="gg-review-block-title"><span>修改记录</span><span>' + (state.textEdits.length + state.tweaks.length) + ' 项</span></div>';
      if (state.textEdits.length === 0 && state.tweaks.length === 0) {
        html += '<p class="gg-review-hint">暂无修改记录。临时改文案、调参或隐藏元素后会在此列出，可单条还原。</p>';
        recordsBlock.innerHTML = html;
        return;
      }
      if (state.textEdits.length) {
        html += '<div class="gg-review-block-title"><span>文案修改</span><span>' + state.textEdits.length + '</span></div>';
        html += '<div class="gg-review-record-list">' + state.textEdits.map(function (rec) {
          var diff = '<span class="from">' + esc(rec.original) + '</span><span class="arrow"> → </span><span class="to">' + esc(rec.current) + '</span>';
          return recordRow('text', rec.id, rec.label, diff, '还原');
        }).join('') + '</div>';
      }
      if (state.tweaks.length) {
        html += '<div class="gg-review-block-title"><span>布局参数</span><span>' + state.tweaks.length + '</span></div>';
        html += '<div class="gg-review-record-list">' + state.tweaks.map(function (t) {
          var diff = '<span class="from">' + esc(t.originalDisplay) + '</span><span class="arrow"> → </span><span class="to">' + esc(t.newLabel) + '</span>';
          var restoreLabel = t.property === 'display' ? '恢复显示' : '还原';
          return recordRow('tweak', t.id, t.label + ' · ' + t.propLabel, diff, restoreLabel);
        }).join('') + '</div>';
      }
      recordsBlock.innerHTML = html;
    }

    function renderBadges() {
      badgesEl.innerHTML = state.annotations.map(function (a, idx) {
        return '<button type="button" class="gg-review-badge" data-badge-id="' + a.id + '" title="' + esc((idx + 1) + '. ' + a.label) + '">' + (idx + 1) + '</button>';
      }).join('');
    }

    function renderAll() {
      pageNameEl.textContent = '页面：' + pageName;
      renderSelectedBlock();
      renderTextBlock();
      renderLayoutBlock();
      renderAnnoBlock();
      renderRecordsBlock();
      renderBadges();
      updateCount();
    }

    // ----- Selection & hover -----
    function clearHover() {
      state.hoverEl = null;
      hoverLabel.textContent = '';
      if (hoverBox) hoverBox.classList.remove('is-visible');
      if (hoverLabel) hoverLabel.classList.remove('is-visible');
    }

    function clearSelection() {
      state.selectedEl = null;
      state.hoverEl = null;
      state.editingAnnId = null;
      state.editingAnnDraft = '';
      state.newAnnoDraft = '';
      renderSelectedBlock();
      renderTextBlock();
      renderLayoutBlock();
      renderAnnoBlock();
      syncOverlay();
    }

    function selectElement(el, opts) {
      opts = opts || {};
      if (!el || el.nodeType !== 1 || !win.contains(el)) return;
      if (opts.scroll && el.scrollIntoView) {
        try { el.scrollIntoView({ block: 'center', inline: 'nearest' }); } catch (err) { /* older engines */ }
      }
      state.selectedEl = el;
      state.hoverEl = null;
      state.editingAnnId = null;
      state.editingAnnDraft = '';
      state.newAnnoDraft = '';
      hoverLabel.textContent = '';
      hoverBox.classList.remove('is-visible');
      hoverLabel.classList.remove('is-visible');
      renderSelectedBlock();
      renderTextBlock();
      renderLayoutBlock();
      renderAnnoBlock();
      syncOverlay();
    }

    function onPointerMove(e) {
      if (!state.active) return;
      var target = e.target;
      if (!target || target.nodeType !== 1) {
        clearHover();
        return;
      }
      if (target.closest && target.closest('.gg-review-overlay')) {
        clearHover();
        return;
      }
      if (target === win || !win.contains(target)) {
        clearHover();
        return;
      }
      if (target !== state.hoverEl) {
        state.hoverEl = target;
        hoverLabel.textContent = labelFor(target);
      }
      syncOverlay();
    }

    function onClickCapture(e) {
      if (!state.active) return;
      var target = e.target;
      if (target && target.closest && target.closest('.gg-review-overlay')) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.stopImmediatePropagation) e.stopImmediatePropagation();
      if (target && target.nodeType === 1 && target !== win && win.contains(target)) {
        selectElement(target, { scroll: false });
      }
    }

    // ----- Layout adjustments -----
    function revertProperty(el, selector, property) {
      var t = findTweak(selector, property);
      if (!t) return false;
      if (el) {
        var cssProp = t.cssProp || cssPropFor(property);
        if (t.originalInline) el.style.setProperty(cssProp, t.originalInline, t.originalPriority || '');
        else el.style.removeProperty(cssProp);
      }
      state.tweaks = state.tweaks.filter(function (item) { return item !== t; });
      return true;
    }

    function applyNewTweak(el, property, newValue, newLabel, newNumber) {
      var selector = selectorFor(el);
      var cssProp = cssPropFor(property);
      var existing = findTweak(selector, property);
      if (!existing) {
        var vals = readLayoutValues(el);
        var originalDisplay;
        var originalNumber;
        if (property === 'gridTemplateColumns') {
          originalDisplay = vals.columns.display;
          originalNumber = vals.columns.val;
        } else if (property === 'display') {
          originalDisplay = vals.display.display;
          originalNumber = vals.display.val;
        } else {
          originalDisplay = vals[property].display;
          originalNumber = vals[property].val;
        }
        existing = {
          id: state.nextId++,
          selector: selector,
          label: labelFor(el),
          property: property,
          cssProp: cssProp,
          propLabel: PROP_META[property].label,
          originalInline: el.style.getPropertyValue(cssProp),
          originalPriority: el.style.getPropertyPriority(cssProp),
          originalDisplay: originalDisplay,
          originalNumber: originalNumber,
          newValue: newValue,
          newLabel: newLabel,
          newNumber: newNumber
        };
        state.tweaks.push(existing);
      }
      el.style.setProperty(cssProp, newValue);
      existing.label = labelFor(el);
      existing.cssProp = cssProp;
      existing.newValue = newValue;
      existing.newLabel = newLabel;
      existing.newNumber = newNumber;
      saveState();
      renderRecordsBlock();
      updateCount();
      syncOverlay();
    }

    function applySlider(input) {
      var el = state.selectedEl;
      if (!el || !el.isConnected) return;
      var prop = input.getAttribute('data-layout-prop');
      var meta = PROP_META[prop];
      if (!meta) return;
      var num = Number(input.value);
      if (!isFinite(num)) return;
      var out = panel.querySelector('[data-layout-val="' + prop + '"]');
      if (out) out.textContent = Math.round(num) + 'px';
      var selector = selectorFor(el);
      var existing = findTweak(selector, prop);
      var originalNumber;
      if (existing) {
        originalNumber = Number(existing.originalNumber);
      } else {
        var vals = readLayoutValues(el);
        originalNumber = vals[prop].val;
      }
      if (isFinite(originalNumber) && Math.round(num) === Math.round(originalNumber)) {
        if (existing) revertProperty(el, selector, prop);
        saveState();
        renderRecordsBlock();
        updateCount();
        syncOverlay();
        return;
      }
      applyNewTweak(el, prop, Math.round(num) + 'px', Math.round(num) + 'px', Math.round(num));
    }

    function applyColumns(value) {
      var el = state.selectedEl;
      if (!el || !el.isConnected) return;
      var selector = selectorFor(el);
      var existing = findTweak(selector, 'gridTemplateColumns');
      if (value === 'default') {
        if (existing) revertProperty(el, selector, 'gridTemplateColumns');
        saveState();
        renderRecordsBlock();
        updateCount();
        renderLayoutBlock();
        syncOverlay();
        return;
      }
      var n = parseInt(value, 10);
      if (!(n >= 1 && n <= 4)) return;
      var vals = readLayoutValues(el);
      if (existing && Number(existing.originalNumber) === n) {
        revertProperty(el, selector, 'gridTemplateColumns');
        saveState();
        renderRecordsBlock();
        updateCount();
        renderLayoutBlock();
        syncOverlay();
        return;
      }
      if (!existing && vals.columns.val === n) {
        var selectEl = panel.querySelector('#ggReviewColumnsSelect');
        if (selectEl) selectEl.value = 'default';
        return;
      }
      var cssValue = 'repeat(' + n + ', minmax(0, 1fr))';
      applyNewTweak(el, 'gridTemplateColumns', cssValue, n + ' 列', n);
    }

    function setHidden(hidden) {
      var el = state.selectedEl;
      if (!el || !el.isConnected) return;
      var selector = selectorFor(el);
      var existing = findTweak(selector, 'display');
      if (hidden) {
        if (!existing) {
          var vals = readLayoutValues(el);
          existing = {
            id: state.nextId++,
            selector: selector,
            label: labelFor(el),
            property: 'display',
            cssProp: 'display',
            propLabel: PROP_META.display.label,
            originalInline: el.style.getPropertyValue('display'),
            originalPriority: el.style.getPropertyPriority('display'),
            originalDisplay: '显示',
            originalNumber: vals.display.val,
            newValue: 'none',
            newLabel: '隐藏',
            newNumber: 'none'
          };
          state.tweaks.push(existing);
        }
        el.style.setProperty('display', 'none');
        existing.newValue = 'none';
        existing.newLabel = '隐藏';
        existing.newNumber = 'none';
      } else {
        if (existing) revertProperty(el, selector, 'display');
        else el.style.removeProperty('display');
      }
      saveState();
      renderRecordsBlock();
      updateCount();
      renderLayoutBlock();
      renderSelectedBlock();
      syncOverlay();
    }

    function restoreTweakById(id) {
      var target = null;
      state.tweaks.forEach(function (item) { if (item.id === id) target = item; });
      if (!target) return;
      var el = resolve(target.selector);
      if (el) {
        var cssProp = target.cssProp || cssPropFor(target.property);
        if (target.originalInline) el.style.setProperty(cssProp, target.originalInline, target.originalPriority || '');
        else el.style.removeProperty(cssProp);
      }
      state.tweaks = state.tweaks.filter(function (item) { return item !== target; });
      saveState();
      renderRecordsBlock();
      updateCount();
      if (state.selectedEl && selectorFor(state.selectedEl) === target.selector) {
        renderLayoutBlock();
        renderSelectedBlock();
      }
      syncOverlay();
    }

    // ----- Text editing -----
    function applyTextInput(value) {
      var el = state.selectedEl;
      if (!el || !el.isConnected) return;
      var info = directTextInfo(el);
      if (!info) return;
      var selector = selectorFor(el);
      var rec = findTextEdit(selector);
      var originalFull = rec ? rec.originalFull : info.node.nodeValue;
      var original = rec ? rec.original : info.original;
      if (value === original) {
        info.node.nodeValue = originalFull;
        if (rec) state.textEdits = state.textEdits.filter(function (item) { return item !== rec; });
      } else {
        info.node.nodeValue = value;
        if (rec) {
          rec.current = value;
          rec.label = labelFor(el);
        } else {
          state.textEdits.push({
            id: state.nextId++,
            selector: selector,
            label: labelFor(el),
            original: original,
            originalFull: originalFull,
            current: value,
            nodeIndex: info.index
          });
        }
      }
      saveState();
      updateTextDiff();
      renderRecordsBlock();
      updateCount();
      syncOverlay();
    }

    function restoreTextById(id) {
      var target = null;
      state.textEdits.forEach(function (item) { if (item.id === id) target = item; });
      if (!target) return;
      var el = resolve(target.selector);
      if (el) {
        var info = nodeForRecord(el, target);
        if (info) info.node.nodeValue = target.originalFull;
      }
      state.textEdits = state.textEdits.filter(function (item) { return item !== target; });
      saveState();
      renderRecordsBlock();
      updateCount();
      if (state.selectedEl && selectorFor(state.selectedEl) === target.selector) {
        renderTextBlock();
      }
      syncOverlay();
    }

    // ----- Annotations -----
    function saveAnnotation() {
      var el = state.selectedEl;
      var input = panel.querySelector('#ggReviewAnnoInput');
      if (!el || !input) return;
      var note = String(input.value || '').trim();
      if (!note) {
        input.focus();
        return;
      }
      state.annotations.push({
        id: state.nextId++,
        selector: selectorFor(el),
        label: labelFor(el),
        note: note
      });
      state.newAnnoDraft = '';
      input.value = '';
      saveState();
      renderAnnoBlock();
      renderBadges();
      updateCount();
      syncOverlay();
    }

    function locateAnnotation(id) {
      var ann = findAnnotation(id);
      if (!ann) return;
      var el = resolve(ann.selector);
      if (!el) {
        ctx.showToast('批注对应的元素已不在画面中');
        return;
      }
      selectElement(el, { scroll: true });
    }

    // ----- Clear all -----
    function clearAll() {
      state.textEdits.forEach(function (rec) {
        var el = resolve(rec.selector);
        if (!el) return;
        var info = nodeForRecord(el, rec);
        if (info) info.node.nodeValue = rec.originalFull;
      });
      state.tweaks.forEach(function (t) {
        var el = resolve(t.selector);
        if (!el) return;
        var cssProp = t.cssProp || cssPropFor(t.property);
        if (t.originalInline) el.style.setProperty(cssProp, t.originalInline, t.originalPriority || '');
        else el.style.removeProperty(cssProp);
      });
      state.annotations = [];
      state.textEdits = [];
      state.tweaks = [];
      state.nextId = 1;
      state.editingAnnId = null;
      state.editingAnnDraft = '';
      state.newAnnoDraft = '';
      state.clearArmedUntil = 0;
      if (state.clearTimer) clearTimeout(state.clearTimer);
      state.clearTimer = null;
      clearStoredState();
      updateClearButton();
      renderBadges();
      if (state.selectedEl && state.selectedEl.isConnected) {
        renderSelectedBlock();
        renderTextBlock();
        renderLayoutBlock();
        renderAnnoBlock();
      } else {
        clearSelection();
      }
      renderRecordsBlock();
      updateCount();
      syncOverlay();
      ctx.showToast('已清空全部批注与临时改动');
    }

    function updateClearButton() {
      var btn = panel.querySelector('#ggReviewClearBtn');
      if (!btn) return;
      var armed = state.clearArmedUntil && Date.now() < state.clearArmedUntil;
      btn.classList.toggle('is-armed', !!armed);
      btn.textContent = armed ? '再次点击确认清空' : '清空全部';
    }

    function handleClearClick() {
      var now = Date.now();
      if (state.clearArmedUntil && now < state.clearArmedUntil) {
        clearAll();
        return;
      }
      state.clearArmedUntil = now + 3000;
      updateClearButton();
      if (state.clearTimer) clearTimeout(state.clearTimer);
      state.clearTimer = setTimeout(function () {
        state.clearArmedUntil = 0;
        updateClearButton();
      }, 3200);
    }

    // ----- Markdown export -----
    function buildMarkdown() {
      var lines = [];
      var themeName = ctx.getTheme() === 'dark' ? '深色 · 冷石板' : '浅色 · 沙米琥珀';
      var zoomName = ctx.getZoom() === 'native' ? '100% 原始像素' : '适配宽度（等比缩放）';
      lines.push('# 设计审阅修改清单');
      lines.push('');
      lines.push('- 页面：' + mdText(pageName));
      lines.push('- 主题：' + themeName);
      lines.push('- 画布：1920×1280 · ' + zoomName);
      lines.push('- 汇总：批注 ' + state.annotations.length + ' 条 · 文案修改 ' + state.textEdits.length + ' 条 · 布局调整 ' + state.tweaks.length + ' 条');
      lines.push('');
      lines.push('## 编号批注');
      if (state.annotations.length === 0) {
        lines.push('（无）');
      } else {
        state.annotations.forEach(function (a, idx) {
          lines.push((idx + 1) + '. **' + mdText(a.label) + '** · `' + mdText(a.selector) + '`');
          lines.push('   - 修改意见：' + mdText(a.note));
        });
      }
      lines.push('');
      lines.push('## 文案修改');
      if (state.textEdits.length === 0) {
        lines.push('（无）');
      } else {
        state.textEdits.forEach(function (rec) {
          lines.push('- **' + mdText(rec.label) + '**：`' + mdText(rec.original) + '` → `' + mdText(rec.current) + '`');
        });
      }
      lines.push('');
      lines.push('## 布局参数调整');
      if (state.tweaks.length === 0) {
        lines.push('（无）');
      } else {
        state.tweaks.forEach(function (t) {
          lines.push('- **' + mdText(t.label) + '** · ' + mdText(t.propLabel) + '：`' + mdText(t.originalDisplay) + '` → `' + mdText(t.newLabel) + '`');
        });
      }
      lines.push('');
      return lines.join('\n');
    }

    function closeCopyModal(restoreFocus) {
      if (!state.copyModal) return;
      var current = state.copyModal;
      state.copyModal = null;
      if (current.backdrop && current.backdrop.parentNode) current.backdrop.parentNode.removeChild(current.backdrop);
      if (restoreFocus && current.trigger && current.trigger.focus) {
        try { current.trigger.focus(); } catch (err) { /* focus best effort */ }
      }
    }

    function openCopyModal(markdown, trigger) {
      closeCopyModal(false);
      var backupFocus = trigger || document.activeElement;
      var backdrop = document.createElement('div');
      backdrop.className = 'gg-copy-backdrop';
      backdrop.id = 'ggCopyBackdrop';
      backdrop.setAttribute('role', 'dialog');
      backdrop.setAttribute('aria-modal', 'true');
      backdrop.setAttribute('aria-labelledby', 'ggCopyTitle');
      backdrop.innerHTML =
        '<div class="gg-copy-card">' +
          '<h3 class="gg-copy-title" id="ggCopyTitle">复制修改清单</h3>' +
          '<p class="gg-copy-hint">当前环境剪贴板受限，请按 Ctrl+C 复制下方 Markdown 修改清单。</p>' +
          '<textarea class="gg-copy-textarea" id="ggCopyTextarea" readonly aria-label="Markdown 修改清单"></textarea>' +
          '<div class="gg-copy-actions">' +
            '<button type="button" class="gg-btn sm" id="ggCopySelect">全选</button>' +
            '<button type="button" class="gg-btn sm primary" id="ggCopyClose">关闭</button>' +
          '</div>' +
        '</div>';
      host.appendChild(backdrop);
      var textarea = backdrop.querySelector('#ggCopyTextarea');
      textarea.value = markdown;
      var selectBtn = backdrop.querySelector('#ggCopySelect');
      var closeBtn = backdrop.querySelector('#ggCopyClose');
      selectBtn.addEventListener('click', function () {
        textarea.focus();
        textarea.select();
      });
      closeBtn.addEventListener('click', function () { closeCopyModal(true); });
      backdrop.addEventListener('click', function (e) {
        if (e.target === backdrop) closeCopyModal(true);
      });
      state.copyModal = { backdrop: backdrop, textarea: textarea, trigger: backupFocus };
      textarea.focus();
      textarea.select();
    }

    function copyMarkdown(trigger) {
      var markdown = buildMarkdown();
      var success = function () { ctx.showToast('已复制修改清单（Markdown）'); };
      var fallback = function () { openCopyModal(markdown, trigger); };
      try {
        if (window.navigator && window.navigator.clipboard && typeof window.navigator.clipboard.writeText === 'function') {
          var result = window.navigator.clipboard.writeText(markdown);
          if (result && typeof result.then === 'function') result.then(success, fallback);
          else success();
        } else {
          fallback();
        }
      } catch (err) {
        fallback();
      }
    }

    function isCopyModalOpen() {
      return !!state.copyModal;
    }

    function handleEscape() {
      if (state.copyModal) {
        closeCopyModal(true);
        return true;
      }
      if (state.selectedEl) {
        clearSelection();
        return true;
      }
      return false;
    }

    // ----- Panel event delegation -----
    panel.addEventListener('input', function (e) {
      var target = e.target;
      if (!target) return;
      if (target.id === 'ggReviewTextInput') {
        applyTextInput(target.value);
        return;
      }
      if (target.id === 'ggReviewAnnoInput') {
        state.newAnnoDraft = target.value;
        return;
      }
      if (target.getAttribute && target.getAttribute('data-ann-edit-input')) {
        state.editingAnnDraft = target.value;
        return;
      }
      if (target.getAttribute && target.getAttribute('data-layout-prop')) {
        applySlider(target);
      }
    });

    panel.addEventListener('change', function (e) {
      var target = e.target;
      if (target && target.id === 'ggReviewColumnsSelect') applyColumns(target.value);
    });

    panel.addEventListener('click', function (e) {
      var target = e.target;
      if (!target || !target.closest) return;

      var reviewBtn = target.closest('[data-review-act]');
      if (reviewBtn) {
        var act = reviewBtn.getAttribute('data-review-act');
        if (act === 'copy') { copyMarkdown(reviewBtn); return; }
        if (act === 'clear') { handleClearClick(); return; }
        if (act === 'deselect') { clearSelection(); return; }
      }

      if (target.closest('#ggReviewHideToggle')) {
        var el = state.selectedEl;
        if (!el) return;
        var isHidden = !!findTweak(selectorFor(el), 'display') || window.getComputedStyle(el).display === 'none';
        setHidden(!isHidden);
        return;
      }

      if (target.closest('#ggReviewAnnoSave')) {
        saveAnnotation();
        return;
      }

      var annBtn = target.closest('[data-ann-action]');
      if (annBtn) {
        var action = annBtn.getAttribute('data-ann-action');
        var annId = Number(annBtn.getAttribute('data-id'));
        if (action === 'locate') {
          locateAnnotation(annId);
        } else if (action === 'edit') {
          var ann = findAnnotation(annId);
          if (ann) {
            state.editingAnnId = ann.id;
            state.editingAnnDraft = ann.note;
            renderAnnoBlock();
            var editInput = panel.querySelector('[data-ann-edit-input="' + ann.id + '"]');
            if (editInput) { editInput.focus(); editInput.select(); }
          }
        } else if (action === 'cancel-edit') {
          state.editingAnnId = null;
          state.editingAnnDraft = '';
          renderAnnoBlock();
        } else if (action === 'save-edit') {
          var editing = findAnnotation(annId);
          if (editing) {
            var editedNote = String(state.editingAnnDraft || '').trim();
            if (editedNote) editing.note = editedNote;
          }
          state.editingAnnId = null;
          state.editingAnnDraft = '';
          saveState();
          renderAnnoBlock();
          updateCount();
        } else if (action === 'delete') {
          state.annotations = state.annotations.filter(function (item) { return item.id !== annId; });
          if (state.editingAnnId === annId) {
            state.editingAnnId = null;
            state.editingAnnDraft = '';
          }
          saveState();
          renderAnnoBlock();
          renderBadges();
          updateCount();
          syncOverlay();
        }
        return;
      }

      var restoreTextBtn = target.closest('[data-restore-text]');
      if (restoreTextBtn) {
        restoreTextById(Number(restoreTextBtn.getAttribute('data-restore-text')));
        return;
      }

      var restoreTweakBtn = target.closest('[data-restore-tweak]');
      if (restoreTweakBtn) {
        restoreTweakById(Number(restoreTweakBtn.getAttribute('data-restore-tweak')));
      }
    });

    badgesEl.addEventListener('click', function (e) {
      var badge = e.target.closest ? e.target.closest('[data-badge-id]') : null;
      if (!badge) return;
      e.preventDefault();
      e.stopPropagation();
      locateAnnotation(Number(badge.getAttribute('data-badge-id')));
    });

    // ----- Window interaction -----
    win.addEventListener('pointermove', onPointerMove, true);
    win.addEventListener('pointerleave', clearHover, true);
    win.addEventListener('click', onClickCapture, true);

    // ----- Public API -----
    function setActive(active) {
      state.active = !!active;
      if (state.active) {
        renderAll();
        startLoop();
        syncOverlay();
      } else {
        closeCopyModal(false);
        clearSelection();
        stopLoop();
        hoverBox.classList.remove('is-visible');
        hoverLabel.classList.remove('is-visible');
        selectBox.classList.remove('is-visible');
        for (var i = 0; i < badgesEl.children.length; i += 1) badgesEl.children[i].classList.remove('is-visible');
      }
    }

    function refresh() {
      if (state.active) syncOverlay();
    }

    // Load saved draft after content is ready.
    loadState();
    renderAll();

    return {
      setActive: setActive,
      refresh: refresh,
      handleEscape: handleEscape,
      isCopyModalOpen: isCopyModalOpen,
      buildMarkdown: buildMarkdown,
      clearAll: clearAll,
      getState: function () {
        return {
          active: state.active,
          selected: state.selectedEl ? labelFor(state.selectedEl) : null,
          annotations: state.annotations.slice(),
          textEdits: state.textEdits.slice(),
          tweaks: state.tweaks.slice()
        };
      }
    };
  }

  window.GGReview = { attach: attach };
})();
