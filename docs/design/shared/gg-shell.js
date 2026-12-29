/* Genshin-Go shared preview shell.
   Renders control bar, true 1920x1280 stage with responsive scaling, 48px topbar,
   notification popover, collapsible 212/72 sidebar and content slot. */
(function () {
  'use strict';

  var NS = window.GGDesign = window.GGDesign || {};

  function icon(paths, size) {
    var s = size || 20;
    return '<svg width="' + s + '" height="' + s + '" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + paths + '</svg>';
  }

  var ICONS = {};
  function addIcon(name, paths, size) { ICONS[name] = icon(paths, size); }
  addIcon('compass', '<circle cx="12" cy="12" r="10"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76"/>');
  addIcon('panelClose', '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/><path d="m16 15-3-3 3-3"/>');
  addIcon('panelOpen', '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/><path d="m14 9 3 3-3 3"/>');
  addIcon('bell', '<path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/>');
  addIcon('sun', '<circle cx="12" cy="12" r="4"/><path d="M12 2v2"/><path d="M12 20v2"/><path d="m4.93 4.93 1.41 1.41"/><path d="m17.66 17.66 1.41 1.41"/><path d="M2 12h2"/><path d="M20 12h2"/><path d="m6.34 17.66-1.41 1.41"/><path d="m19.07 4.93-1.41 1.41"/>');
  addIcon('moon', '<path d="M20.98 13.32A9 9 0 0 1 10.68 3.02 9 9 0 1 0 20.98 13.32Z"/>');
  addIcon('home', '<path d="M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="M9 21v-8a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v8"/>');
  addIcon('gamepad', '<line x1="6" x2="10" y1="11" y2="11"/><line x1="8" x2="8" y1="9" y2="13"/><line x1="15" x2="15.01" y1="12" y2="12"/><line x1="18" x2="18.01" y1="10" y2="10"/><path d="M17.32 5H6.68a4 4 0 0 0-3.978 3.59c-.006.052-.01.101-.017.152C2.604 9.416 2 14.456 2 16a3 3 0 0 0 3 3c1 0 1.5-.5 2-1l1.414-1.414A2 2 0 0 1 9.828 16h4.344a2 2 0 0 1 1.414.586L17 18c.5.5 1 1 2 1a3 3 0 0 0 3-3c0-1.545-.604-6.584-.685-7.258-.007-.05-.011-.1-.017-.151A4 4 0 0 0 17.32 5z"/>');
  addIcon('users', '<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>');
  addIcon('user', '<path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/>');
  addIcon('sparkles', '<path d="m12 3-1.9 5.8a2 2 0 0 1-1.3 1.3L3 12l5.8 1.9a2 2 0 0 1 1.3 1.3L12 21l1.9-5.8a2 2 0 0 1 1.3-1.3L21 12l-5.8-1.9a2 2 0 0 1-1.3-1.3L12 3Z"/>');
  addIcon('pkg', '<path d="M11 21.73a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73z"/><path d="M12 22V12"/><path d="m3.3 7 7.703 4.734a2 2 0 0 0 1.994 0L20.7 7"/>');
  addIcon('trophy', '<path d="M6 9H4.5a2.5 2.5 0 0 1 0-5H6"/><path d="M18 9h1.5a2.5 2.5 0 0 0 0-5H18"/><path d="M4 22h16"/><path d="M10 14.66V17c0 .55-.47.98-.97 1.21C7.85 18.75 7 20.24 7 22"/><path d="M14 14.66V17c0 .55.47.98.97 1.21C16.15 18.75 17 20.24 17 22"/><path d="M18 2H6v7a6 6 0 0 0 12 0V2Z"/>');
  addIcon('database', '<ellipse cx="12" cy="5" rx="9" ry="3"/><path d="M3 5v14a9 3 0 0 0 18 0V5"/><path d="M3 12a9 3 0 0 0 18 0"/>');
  addIcon('puzzle', '<rect width="7" height="7" x="3" y="3" rx="1"/><rect width="7" height="7" x="14" y="3" rx="1"/><rect width="7" height="7" x="14" y="14" rx="1"/><rect width="7" height="7" x="3" y="14" rx="1"/>');
  addIcon('settings', '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.604.852.997 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z"/>');
  addIcon('chevronRight', '<path d="m9 18 6-6-6-6"/>', 16);
  addIcon('info', '<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>', 16);
  addIcon('alert', '<circle cx="12" cy="12" r="10"/><line x1="12" x2="12" y1="8" y2="12"/><line x1="12" x2="12.01" y1="16" y2="16"/>', 16);
  addIcon('warn', '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>', 16);
  addIcon('checkCircle', '<circle cx="12" cy="12" r="10"/><path d="m9 12 2 2 4-4"/>', 14);
  addIcon('check', '<path d="M20 6 9 17l-5-5"/>', 16);
  addIcon('play', '<polygon points="6 3 20 12 6 21 6 3"/>', 15);
  addIcon('folder', '<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>', 14);
  addIcon('close', '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>', 15);
  addIcon('refresh', '<path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16"/><path d="M16 16h5v5"/>', 16);
  addIcon('minimize', '<line x1="5" x2="19" y1="12" y2="12"/>', 14);
  addIcon('maximize', '<rect width="12" height="12" x="6" y="6" rx="1"/>', 13);
  addIcon('target', '<circle cx="12" cy="12" r="10"/><circle cx="12" cy="12" r="6"/><circle cx="12" cy="12" r="2"/>', 16);
  addIcon('sliders', '<line x1="4" x2="4" y1="21" y2="14"/><line x1="4" x2="4" y1="10" y2="3"/><line x1="12" x2="12" y1="21" y2="12"/><line x1="12" x2="12" y1="8" y2="3"/><line x1="20" x2="20" y1="21" y2="16"/><line x1="20" x2="20" y1="12" y2="3"/><line x1="2" x2="6" y1="14" y2="14"/><line x1="10" x2="14" y1="8" y2="8"/><line x1="18" x2="22" y1="16" y2="16"/>', 16);
  addIcon('copy', '<rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>', 15);
  addIcon('undo', '<path d="M3 7v6h6"/><path d="M21 17a9 9 0 0 0-9-9 9 9 0 0 0-6 2.3L3 13"/>', 15);
  addIcon('trash', '<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/>', 15);
  addIcon('edit', '<path d="M12 20h9"/><path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z"/>', 15);
  addIcon('eye', '<path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7-10-7-10-7Z"/><circle cx="12" cy="12" r="3"/>', 15);
  addIcon('eyeOff', '<path d="M9.88 9.88a3 3 0 1 0 4.24 4.24"/><path d="M10.73 5.08A10.4 10.4 0 0 1 12 5c6.5 0 10 7 10 7a13.2 13.2 0 0 1-1.67 2.68"/><path d="M6.61 6.61A13.5 13.5 0 0 0 2 12s3.5 7 10 7c1.3 0 2.5-.28 3.59-.75"/><path d="m2 2 20 20"/>', 15);
  addIcon('columns', '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/><path d="M15 3v18"/>', 15);
  addIcon('pin', '<path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16h14v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>', 15);
  addIcon('plus', '<path d="M5 12h14"/><path d="M12 5v14"/>', 15);
  addIcon('clock', '<circle cx="12" cy="12" r="10"/><polyline points="12 6 12 12 16 14"/>', 15);
  addIcon('download', '<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" x2="12" y1="15" y2="3"/>', 16);
  addIcon('resin', '<path d="M12 2.69l5.66 5.66a8 8 0 1 1-11.31 0z"/>', 16);
  addIcon('expedition', '<path d="M4 22V4"/><path d="M4 4h12l-2 4 2 4H4"/>', 15);
  addIcon('pot', '<path d="M4 10h16"/><path d="M6 10v8a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2v-8"/><path d="M9 3h6l1 7H8z"/>', 15);
  addIcon('commission', '<rect width="16" height="18" x="4" y="4" rx="2"/><path d="M8 4h8v3H8z"/><path d="m9 14 2 2 4-4"/>', 15);
  addIcon('lixing', '<path d="m3 17 6-6 4 4 8-8"/><path d="M14 7h7v7"/>', 15);
  addIcon('shieldCheck', '<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/><path d="m9 12 2 2 4-4"/>', 15);

  NS.icons = ICONS;

  NS.escapeHtml = function (value) {
    return String(value == null ? '' : value)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  };
  var esc = NS.escapeHtml;

  var DEFAULT_NAV = [
    { key: 'home', label: '首页', icon: 'home' },
    { key: 'game', label: '游戏管理', icon: 'gamepad' },
    { key: 'profile', label: '已拥有角色', icon: 'users' },
    { key: 'wishes', label: '祈愿分析', icon: 'sparkles' },
    { key: 'inventory', label: '背包仓库', icon: 'pkg' },
    { key: 'achievements', label: '成就管理', icon: 'trophy' },
    { key: 'encyclopedia', label: '游戏资料库', icon: 'database' },
    { key: 'plugins', label: '插件管理', icon: 'puzzle' }
  ];

  NS.mount = function (config) {
    config = config || {};
    var theme = config.initialTheme === 'dark' ? 'dark' : 'light';
    var zoom = config.initialZoom === 'native' ? 'native' : 'fit';

    var state = {
      theme: theme,
      zoom: zoom,
      scale: 1,
      collapsed: !!config.sidebarCollapsed,
      activeNav: config.activeNav || 'home',
      notifOpen: false,
      reviewActive: false,
      modal: null,
      toastTimer: null,
      notifications: (config.notifications || []).map(function (n, i) {
        return {
          id: n.id != null ? n.id : i + 1,
          tone: n.tone || 'neutral',
          title: n.title || '',
          message: n.message || '',
          time: n.time || '',
          unread: !!n.unread
        };
      })
    };

    var mountTarget = null;
    if (typeof config.mount === 'string') mountTarget = document.querySelector(config.mount);
    else if (config.mount && config.mount.nodeType) mountTarget = config.mount;
    if (mountTarget) mountTarget.innerHTML = '';
    else mountTarget = document.body;

    var host = document.createElement('div');
    host.className = 'gg-host';
    host.id = config.hostId || 'ggDesignHost';
    host.setAttribute('data-theme', state.theme);
    mountTarget.appendChild(host);

    host.innerHTML =
      '<div class="gg-control-bar" role="toolbar" aria-label="预览控制条">' +
        '<div class="gg-control-row">' +
          '<div class="gg-ctrl-title">' +
            '<span class="gg-ctrl-kicker">' + esc(config.kicker || 'Genshin-Go · 高保真设计预览') + '</span>' +
            '<strong class="gg-ctrl-heading">' + esc(config.title || '设计预览') + '</strong>' +
            (config.subtitle ? '<span class="gg-ctrl-sub">' + esc(config.subtitle) + '</span>' : '') +
          '</div>' +
          '<div class="gg-ctrl-group">' +
            '<span class="gg-ctrl-label">主题</span>' +
            '<div class="gg-segmented" data-seg="theme" style="--gg-seg-count:2;--gg-seg-index:' + (state.theme === 'dark' ? 1 : 0) + '">' +
              '<span class="gg-segmented-thumb"></span>' +
              '<button type="button" class="gg-segmented-item' + (state.theme === 'light' ? ' is-active' : '') + '" data-theme-value="light">浅色</button>' +
              '<button type="button" class="gg-segmented-item' + (state.theme === 'dark' ? ' is-active' : '') + '" data-theme-value="dark">深色</button>' +
            '</div>' +
          '</div>' +
          '<div class="gg-ctrl-group">' +
            '<span class="gg-ctrl-label">视口</span>' +
            '<div class="gg-segmented" data-seg="zoom" style="--gg-seg-count:2;--gg-seg-index:' + (state.zoom === 'native' ? 1 : 0) + '">' +
              '<span class="gg-segmented-thumb"></span>' +
              '<button type="button" class="gg-segmented-item' + (state.zoom === 'fit' ? ' is-active' : '') + '" data-zoom-value="fit">适配宽度</button>' +
              '<button type="button" class="gg-segmented-item' + (state.zoom === 'native' ? ' is-active' : '') + '" data-zoom-value="native">100% 原始像素</button>' +
            '</div>' +
          '</div>' +
          '<div class="gg-ctrl-spacer"></div>' +
          '<button type="button" class="gg-review-toggle" id="ggReviewToggle" aria-pressed="false" title="开启审阅批注与轻调参">' + ICONS.target + '<span>审阅批注</span></button>' +
        '</div>' +
        '<div class="gg-control-row gg-ctrl-meta">' +
          '<span class="gg-ctrl-meta-item">真实画布 1920×1280</span>' +
          '<span class="gg-ctrl-meta-item" id="ggZoomBadge">等比缩放 100%</span>' +
          '<span class="gg-ctrl-meta-item" id="ggReviewHint">纯平 · 零投影 · 零外链</span>' +
        '</div>' +
      '</div>' +
      '<div class="gg-workspace" id="ggWorkspace">' +
        '<div class="gg-stage-outer" id="ggStageOuter">' +
          '<div class="gg-stage-viewport" id="ggStageViewport">' +
            '<div class="gg-window" id="ggWindow" data-theme="' + state.theme + '" role="application">' +
              '<header class="gg-topbar">' +
                '<button type="button" class="gg-icon-btn" id="ggSidebarToggle" title="收起侧栏" aria-label="收起侧栏">' + ICONS.panelClose + '</button>' +
                '<div class="gg-brand">' + ICONS.compass + '<span>' + esc(config.brand || 'Genshin-Go') + '</span></div>' +
                '<div class="gg-spacer"></div>' +
                '<div class="gg-topbar-right">' +
                  '<button type="button" class="gg-icon-btn" id="ggNotifToggle" title="通知中心" aria-label="通知中心" aria-expanded="false">' + ICONS.bell + '</button>' +
                  '<button type="button" class="gg-icon-btn" id="ggTopThemeToggle" title="切换深色模式" aria-label="切换深色模式">' + ICONS.moon + '</button>' +
                '</div>' +
                '<div class="gg-win-controls" aria-hidden="true">' +
                  '<span class="gg-win-btn">' + ICONS.minimize + '</span>' +
                  '<span class="gg-win-btn">' + ICONS.maximize + '</span>' +
                  '<span class="gg-win-btn">' + ICONS.close + '</span>' +
                '</div>' +
                '<div class="gg-notif-popover" id="ggNotifPopover" role="dialog" aria-label="通知中心" aria-hidden="true"></div>' +
              '</header>' +
              '<div class="gg-body">' +
                '<aside class="gg-sidebar" id="ggSidebar" aria-label="主导航">' +
                  '<nav class="gg-nav-scroll" id="ggNavList"></nav>' +
                  '<div class="gg-sidebar-bottom">' +
                    '<div class="gg-hairline"></div>' +
                    '<button type="button" class="gg-account-card" id="ggAccountCard" data-nav="account" title="点击前往账号管理"></button>' +
                    '<button type="button" class="gg-nav-item" id="ggNavSettings" data-nav="settings" title="系统设置">' +
                      '<span class="gg-nav-icon">' + ICONS.settings + '</span><span class="gg-nav-label">系统设置</span>' +
                    '</button>' +
                  '</div>' +
                '</aside>' +
                '<main class="gg-content-area" aria-label="主内容">' +
                  '<div class="gg-scroll"><div class="gg-page-shell" id="ggPageShell"></div></div>' +
                  '<div class="gg-toast" id="ggToast" role="status" hidden></div>' +
                  '<div class="gg-modal-backdrop" id="ggModalBackdrop" role="dialog" aria-modal="true" hidden>' +
                    '<div class="gg-modal-card" id="ggModalCard"></div>' +
                  '</div>' +
                '</main>' +
              '</div>' +
            '</div>' +
          '</div>' +
        '</div>' +
      '</div>';

    var win = host.querySelector('#ggWindow');
    var workspace = host.querySelector('#ggWorkspace');
    var stageOuter = host.querySelector('#ggStageOuter');
    var viewport = host.querySelector('#ggStageViewport');
    var shell = host.querySelector('#ggPageShell');
    var sidebar = host.querySelector('#ggSidebar');
    var sidebarToggle = host.querySelector('#ggSidebarToggle');
    var navList = host.querySelector('#ggNavList');
    var accountCard = host.querySelector('#ggAccountCard');
    var notifBtn = host.querySelector('#ggNotifToggle');
    var notifPopover = host.querySelector('#ggNotifPopover');
    var topThemeBtn = host.querySelector('#ggTopThemeToggle');
    var reviewToggle = host.querySelector('#ggReviewToggle');
    var reviewHint = host.querySelector('#ggReviewHint');
    var zoomBadge = host.querySelector('#ggZoomBadge');
    var toast = host.querySelector('#ggToast');
    var modalBackdrop = host.querySelector('#ggModalBackdrop');
    var modalCard = host.querySelector('#ggModalCard');
    var reviewApi = null;

    function resolveIcon(ref) {
      if (!ref) return ICONS.home;
      if (typeof ref === 'string' && ICONS[ref]) return ICONS[ref];
      return ref;
    }

    function renderNav() {
      var items = Array.isArray(config.nav) && config.nav.length ? config.nav : DEFAULT_NAV;
      navList.innerHTML = items.map(function (item) {
        var active = item.key === state.activeNav ? ' is-active' : '';
        return '<button type="button" class="gg-nav-item' + active + '" data-nav="' + esc(item.key) + '" title="' + esc(item.label) + '">' +
          '<span class="gg-nav-icon">' + resolveIcon(item.icon) + '</span>' +
          '<span class="gg-nav-label">' + esc(item.label) + '</span>' +
        '</button>';
      }).join('');
    }

    function renderAccount() {
      var acc = config.account || { name: '望月旅人', statusTitle: '已授权', subtitle: 'UID 123450541', tone: 'accent' };
      var initial = acc.initial || (acc.name ? acc.name.slice(0, 1) : '?');
      if (state.collapsed) {
        accountCard.innerHTML = '<span class="gg-avatar">' + esc(initial) + '</span>';
        return;
      }
      accountCard.innerHTML =
        '<div class="gg-account-row">' +
          '<span class="gg-avatar">' + esc(initial) + '</span>' +
          '<span class="gg-account-name">' + esc(acc.name || '未登录账号') + '</span>' +
          '<span style="color:var(--gg-muted-ink);display:inline-flex">' + ICONS.chevronRight + '</span>' +
        '</div>' +
        '<div class="gg-account-sub">' +
          '<span class="gg-dot ' + esc(acc.tone || '') + '"></span>' +
          '<span style="color:var(--gg-ink);font-weight:500;flex-shrink:0">' + esc(acc.statusTitle || '') + '</span>' +
          '<span>·</span>' +
          '<span class="gg-account-sub-uid">' + esc(acc.subtitle || '') + '</span>' +
        '</div>';
    }

    function applySidebar() {
      sidebar.classList.toggle('is-collapsed', state.collapsed);
      var label = state.collapsed ? '展开侧栏' : '收起侧栏';
      sidebarToggle.innerHTML = state.collapsed ? ICONS.panelOpen : ICONS.panelClose;
      sidebarToggle.title = label;
      sidebarToggle.setAttribute('aria-label', label);
      renderAccount();
    }

    function unreadCount() {
      return state.notifications.filter(function (n) { return n.unread; }).length;
    }

    function renderNotifications() {
      var count = unreadCount();
      var hasDanger = state.notifications.some(function (n) { return n.unread && n.tone === 'danger'; });
      var badge = '';
      if (hasDanger) badge = '<span class="gg-bell-badge is-danger">' + Math.max(1, count) + '</span>';
      else if (count > 0) badge = '<span class="gg-bell-badge">' + count + '</span>';
      notifBtn.innerHTML = ICONS.bell + badge;
      notifBtn.classList.toggle('is-open', state.notifOpen);
      notifBtn.setAttribute('aria-expanded', state.notifOpen ? 'true' : 'false');
      notifBtn.title = count > 0 ? '通知中心（' + count + ' 条未读）' : '通知中心';

      notifPopover.classList.toggle('is-open', state.notifOpen);
      notifPopover.setAttribute('aria-hidden', state.notifOpen ? 'false' : 'true');

      var listHtml = state.notifications.length === 0
        ? '<div class="gg-notif-empty">暂无新通知</div>'
        : state.notifications.map(function (n) {
            var dotTone = n.tone === 'danger' ? 'danger' : n.tone === 'warning' ? 'warning' : n.tone === 'accent' ? 'accent' : '';
            return '<div class="gg-notif-item' + (n.unread ? ' is-unread' : '') + '" data-notif-id="' + esc(n.id) + '" role="button" tabindex="0">' +
              '<span class="gg-dot md ' + dotTone + '" style="margin-top:5px"></span>' +
              '<div class="gg-notif-item-body">' +
                '<div class="gg-notif-item-top">' +
                  '<span class="gg-notif-item-title">' + esc(n.title) + '</span>' +
                  '<span class="gg-notif-item-time">' + esc(n.time) + '</span>' +
                '</div>' +
                '<div class="gg-notif-item-msg">' + esc(n.message) + '</div>' +
              '</div>' +
            '</div>';
          }).join('');

      notifPopover.innerHTML =
        '<div class="gg-notif-head">' +
          '<h3 class="gg-notif-title">通知中心</h3>' +
          (count > 0 ? '<span class="gg-pill accent">' + count + ' 未读</span>' : '') +
          '<div class="gg-notif-head-actions">' +
            '<button type="button" class="gg-text-btn" data-notif-act="mark-all-read"' + (count === 0 ? ' disabled' : '') + '>全部已读</button>' +
            '<button type="button" class="gg-text-btn" data-notif-act="clear"' + (state.notifications.length === 0 ? ' disabled' : '') + '>清空</button>' +
          '</div>' +
        '</div>' +
        '<div class="gg-notif-list">' + listHtml + '</div>';
    }

    function setSeg(name, value, attr) {
      var group = host.querySelector('.gg-segmented[data-seg="' + name + '"]');
      if (!group) return;
      var items = Array.prototype.slice.call(group.querySelectorAll('.gg-segmented-item'));
      items.forEach(function (item, i) {
        var on = item.getAttribute(attr) === value;
        item.classList.toggle('is-active', on);
        if (on) group.style.setProperty('--gg-seg-index', String(i));
      });
    }

    function setTheme(next) {
      state.theme = next === 'dark' ? 'dark' : 'light';
      host.setAttribute('data-theme', state.theme);
      win.setAttribute('data-theme', state.theme);
      setSeg('theme', state.theme, 'data-theme-value');
      topThemeBtn.innerHTML = state.theme === 'dark' ? ICONS.sun : ICONS.moon;
      topThemeBtn.title = state.theme === 'dark' ? '切换浅色模式' : '切换深色模式';
      topThemeBtn.setAttribute('aria-label', topThemeBtn.title);
      if (reviewApi && reviewApi.refresh) reviewApi.refresh();
    }

    function applyZoom() {
      if (state.zoom === 'native') {
        viewport.classList.add('is-native');
        viewport.style.height = '760px';
        win.style.transform = 'none';
        state.scale = 1;
        zoomBadge.textContent = '真实画布 1920×1280 · 100% 原始像素（可滚览）';
      } else {
        viewport.classList.remove('is-native');
        var availW = Math.max(320, stageOuter.clientWidth || 960);
        state.scale = Math.min(1, availW / 1920);
        win.style.transform = 'scale(' + state.scale.toFixed(4) + ')';
        viewport.style.height = Math.round(1280 * state.scale) + 'px';
        zoomBadge.textContent = '真实画布 1920×1280 · 等比缩放 ' + Math.round(state.scale * 100) + '%';
      }
      if (reviewApi && reviewApi.refresh) reviewApi.refresh();
    }

    function setZoom(next) {
      state.zoom = next === 'native' ? 'native' : 'fit';
      setSeg('zoom', state.zoom, 'data-zoom-value');
      applyZoom();
    }

    function showToast(msg, actionLabel, onAction) {
      clearTimeout(state.toastTimer);
      toast.innerHTML = '<span>' + esc(msg) + '</span>' +
        (actionLabel ? '<button type="button" class="gg-toast-btn" id="ggToastAct">' + esc(actionLabel) + '</button>' : '');
      toast.hidden = false;
      if (actionLabel && onAction) {
        var btn = toast.querySelector('#ggToastAct');
        if (btn) btn.addEventListener('click', function () { toast.hidden = true; onAction(); });
      }
      state.toastTimer = setTimeout(function () { toast.hidden = true; }, 3600);
    }

    function closeModal(result, restoreFocus) {
      if (!state.modal) return;
      var current = state.modal;
      state.modal = null;
      modalBackdrop.hidden = true;
      modalCard.innerHTML = '';
      if (restoreFocus !== false && current.trigger && current.trigger.focus) {
        try { current.trigger.focus(); } catch (err) { /* focus target may be gone */ }
      }
      current.resolve(!!result);
    }

    function confirmDialog(opts) {
      opts = opts || {};
      return new Promise(function (resolve) {
        if (state.modal) closeModal(false, false);
        var trigger = opts.trigger || document.activeElement;
        state.modal = { resolve: resolve, trigger: trigger };
        modalCard.innerHTML =
          '<h3 class="gg-modal-title" id="ggModalTitle">' + esc(opts.title || '确认操作') + '</h3>' +
          '<p class="gg-modal-desc">' + esc(opts.description || '') + '</p>' +
          '<div class="gg-modal-actions">' +
            '<button type="button" class="gg-btn" id="ggModalCancel">' + esc(opts.cancelLabel || '取消') + '</button>' +
            '<button type="button" class="gg-btn primary" id="ggModalConfirm">' + esc(opts.confirmLabel || '确认') + '</button>' +
          '</div>';
        modalBackdrop.hidden = false;
        modalCard.setAttribute('aria-labelledby', 'ggModalTitle');
        var cancelBtn = modalCard.querySelector('#ggModalCancel');
        if (cancelBtn) cancelBtn.focus();
      });
    }

    function setReviewActive(active, focusToggle) {
      active = !!active;
      state.reviewActive = active;
      host.classList.toggle('is-reviewing', active);
      win.classList.toggle('is-reviewing', active);
      reviewToggle.classList.toggle('is-on', active);
      reviewToggle.setAttribute('aria-pressed', active ? 'true' : 'false');
      reviewHint.textContent = active ? '审阅中：悬停高亮 · 点选元素 · 批注与轻调参' : '纯平 · 零投影 · 零外链';
      if (reviewApi && reviewApi.setActive) reviewApi.setActive(active);
      requestAnimationFrame(applyZoom);
      if (!active && focusToggle) {
        try { reviewToggle.focus(); } catch (err) { /* focus best effort */ }
      }
    }

    // ----- Event wiring -----
    host.addEventListener('click', function (e) {
      var segBtn = e.target.closest ? e.target.closest('.gg-segmented-item') : null;
      if (!segBtn) return;
      var group = segBtn.closest('.gg-segmented');
      if (!group) return;
      var segName = group.getAttribute('data-seg');
      if (segName === 'theme') setTheme(segBtn.getAttribute('data-theme-value'));
      else if (segName === 'zoom') setZoom(segBtn.getAttribute('data-zoom-value'));
    });

    sidebarToggle.addEventListener('click', function () {
      state.collapsed = !state.collapsed;
      applySidebar();
    });

    topThemeBtn.addEventListener('click', function () {
      setTheme(state.theme === 'dark' ? 'light' : 'dark');
    });

    notifBtn.addEventListener('click', function (e) {
      e.stopPropagation();
      state.notifOpen = !state.notifOpen;
      renderNotifications();
    });

    notifPopover.addEventListener('click', function (e) {
      var act = e.target.closest ? e.target.closest('[data-notif-act]') : null;
      if (act) {
        var action = act.getAttribute('data-notif-act');
        if (action === 'mark-all-read') {
          state.notifications.forEach(function (n) { n.unread = false; });
        } else if (action === 'clear') {
          state.notifications = [];
        }
        renderNotifications();
        return;
      }
      var item = e.target.closest ? e.target.closest('[data-notif-id]') : null;
      if (item) {
        var id = item.getAttribute('data-notif-id');
        state.notifications.forEach(function (n) { if (String(n.id) === String(id)) n.unread = false; });
        renderNotifications();
      }
    });

    notifPopover.addEventListener('keydown', function (e) {
      if (e.key !== 'Enter' && e.key !== ' ') return;
      var item = e.target.closest ? e.target.closest('[data-notif-id]') : null;
      if (!item) return;
      e.preventDefault();
      item.click();
    });

    document.addEventListener('click', function (e) {
      if (!state.notifOpen) return;
      if (e.target.closest && (e.target.closest('#ggNotifPopover') || e.target.closest('#ggNotifToggle'))) return;
      state.notifOpen = false;
      renderNotifications();
    });

    host.querySelector('#ggNavList').addEventListener('click', function (e) {
      var btn = e.target.closest ? e.target.closest('[data-nav]') : null;
      if (!btn) return;
      handleNav(btn.getAttribute('data-nav'));
    });
    accountCard.addEventListener('click', function (e) {
      var btn = e.target.closest ? e.target.closest('[data-nav]') : null;
      if (btn) handleNav(btn.getAttribute('data-nav'));
    });
    host.querySelector('#ggNavSettings').addEventListener('click', function (e) {
      var btn = e.target.closest ? e.target.closest('[data-nav]') : null;
      if (btn) handleNav(btn.getAttribute('data-nav'));
    });

    modalBackdrop.addEventListener('click', function (e) {
      if (e.target === modalBackdrop) closeModal(false, true);
    });
    modalCard.addEventListener('click', function (e) {
      if (e.target.closest && e.target.closest('#ggModalCancel')) closeModal(false, true);
      else if (e.target.closest && e.target.closest('#ggModalConfirm')) closeModal(true, true);
    });

    reviewToggle.addEventListener('click', function () {
      setReviewActive(!state.reviewActive, false);
    });

    var ctx = {
      host: host,
      win: win,
      workspace: workspace,
      stageOuter: stageOuter,
      viewport: viewport,
      shell: shell,
      pageName: config.pageName || config.title || document.title || '设计页',
      config: config,
      icons: ICONS,
      getTheme: function () { return state.theme; },
      setTheme: setTheme,
      getZoom: function () { return state.zoom; },
      getScale: function () { return state.scale; },
      setZoom: setZoom,
      showToast: showToast,
      confirm: confirmDialog,
      closeModal: closeModal,
      openNotif: function () { state.notifOpen = true; renderNotifications(); },
      closeNotif: function (focus) {
        state.notifOpen = false;
        renderNotifications();
        if (focus) { try { notifBtn.focus(); } catch (err) { /* focus best effort */ } }
      },
      setReviewActive: setReviewActive
    };

    function handleNav(key) {
      if (typeof config.onNavigate === 'function') {
        config.onNavigate(key, ctx);
        return;
      }
      state.activeNav = key;
      renderNav();
    }

    // ----- Initial render -----
    renderNav();
    applySidebar();
    renderNotifications();
    setTheme(state.theme);
    setSeg('zoom', state.zoom, 'data-zoom-value');

    var content = config.content;
    if (typeof content === 'function') {
      var out = content(ctx);
      if (typeof out === 'string') shell.innerHTML = out;
      else if (out && out.nodeType) {
        shell.innerHTML = '';
        shell.appendChild(out);
      }
    } else if (typeof content === 'string') {
      shell.innerHTML = content;
    } else if (content && content.nodeType) {
      shell.innerHTML = '';
      shell.appendChild(content);
    }

    if (window.GGReview && typeof window.GGReview.attach === 'function') {
      reviewApi = window.GGReview.attach(ctx);
    }

    applyZoom();

    if (typeof ResizeObserver !== 'undefined') {
      var ro = new ResizeObserver(function () { applyZoom(); });
      ro.observe(stageOuter);
    }
    window.addEventListener('resize', applyZoom);

    document.addEventListener('keydown', function (e) {
      if (e.key !== 'Escape' && e.key !== 'Esc') return;
      if (reviewApi && reviewApi.isCopyModalOpen && reviewApi.isCopyModalOpen()) {
        reviewApi.handleEscape();
        e.preventDefault();
        return;
      }
      if (state.modal) {
        closeModal(false, true);
        e.preventDefault();
        return;
      }
      if (state.notifOpen) {
        state.notifOpen = false;
        renderNotifications();
        try { notifBtn.focus(); } catch (err) { /* focus best effort */ }
        e.preventDefault();
        return;
      }
      if (reviewApi && reviewApi.handleEscape && reviewApi.handleEscape()) {
        e.preventDefault();
        return;
      }
      if (state.reviewActive) {
        setReviewActive(false, true);
        e.preventDefault();
      }
    });

    if (typeof config.onReady === 'function') config.onReady(ctx);

    return {
      host: host,
      window: win,
      ctx: ctx,
      setTheme: setTheme,
      setZoom: setZoom,
      showToast: showToast,
      confirm: confirmDialog,
      setReviewActive: setReviewActive
    };
  };
})();
