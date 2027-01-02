(function () {
  var root = document.documentElement;

  var ALLOWED = ['grafite', 'papel'];
  function applyTheme(name) {
    if (ALLOWED.indexOf(name) < 0) name = 'grafite';
    root.dataset.theme = name;
    try { localStorage.setItem('mirante-theme', name); } catch (e) {}
    document.querySelectorAll('.sw').forEach(function (b) {
      b.setAttribute('aria-pressed', String(b.dataset.theme === name));
    });
  }

  document.querySelectorAll('.sw').forEach(function (b) {
    b.addEventListener('click', function () { applyTheme(b.dataset.theme); });
  });
  applyTheme(root.dataset.theme);

  function setText(id, text) {
    var el = document.getElementById(id);
    if (el) el.textContent = text;
  }

  function uptime(s) {
    var d = Math.floor(s / 86400);
    var h = Math.floor((s % 86400) / 3600);
    var m = Math.floor((s % 3600) / 60);
    if (d > 0) return d + 'd ' + h + 'h';
    if (h > 0) return h + 'h ' + m + 'm';
    return m + 'm';
  }

  function rate(bps) {
    if (!bps) return '0 B/s';
    if (bps >= 1048576) return (bps / 1048576).toFixed(1) + ' MB/s';
    if (bps >= 1024) return (bps / 1024).toFixed(1) + ' KB/s';
    return Math.round(bps) + ' B/s';
  }

  // ---------- gráficos de histórico (degraus em SVG, estilo pixel) ----------
  var W = 80, PAD = 1;

  function stepPath(data, ymax, close, H) {
    if (!data || !data.length) return '';
    var n = data.length;
    var bw = W / n;
    var y = function (v) { return H - PAD - Math.round(Math.max(0, Math.min(v, ymax)) / ymax * (H - 2 * PAD)); };
    var d = '';
    for (var i = 0; i < n; i++) {
      var x0 = +(i * bw).toFixed(2), x1 = +((i + 1) * bw).toFixed(2);
      var yy = y(data[i]);
      d += (i === 0 ? 'M' + x0 + ',' + yy : ' L' + x0 + ',' + yy) + ' L' + x1 + ',' + yy;
    }
    if (close) d += ' L' + W + ',' + (H - PAD) + ' L0,' + (H - PAD) + ' Z';
    return d;
  }

  function drawChart(id, series, ymax, H) {
    var el = document.getElementById(id);
    if (!el) return;
    H = H || 24;
    var html = '';
    series.forEach(function (s) {
      if (!s.data || !s.data.length) return;
      html += '<path d="' + stepPath(s.data, ymax, s.fill, H) + '" fill="' + (s.fill ? 'var(--accent)' : 'none') +
        '" fill-opacity="' + (s.fill ? '0.3' : '0') + '" stroke="var(' + (s.color || '--accent') + ')" stroke-width="' + (s.width || 1) +
        '" stroke-opacity="' + (s.opacity || 1) + '"/>';
    });
    el.innerHTML = html;
  }

  function maxOf(arrs) {
    var m = 0;
    arrs.forEach(function (a) { (a || []).forEach(function (v) { if (v > m) m = v; }); });
    return m;
  }

  function stats(a) {
    if (!a || !a.length) return null;
    var mn = Infinity, mx = 0, sum = 0;
    a.forEach(function (v) { if (v < mn) mn = v; if (v > mx) mx = v; sum += v; });
    return { min: mn, max: mx, avg: sum / a.length };
  }

  var currentRange = '1h';
  var lastHist = null;

  var CHARTS = {
    'ch-cpu': {
      title: 'cpu', fmt: function (v) { return (v || 0).toFixed(0) + '%'; },
      ymax: function () { return 100; },
      series: function (h) { return [{ data: h.cpu, fill: true }]; }
    },
    'ch-mem': {
      title: 'memória', fmt: function (v) { return (v || 0).toFixed(0) + '%'; },
      ymax: function () { return 100; },
      series: function (h) { return [{ data: h.mem, fill: true }]; }
    },
    'ch-load': {
      title: 'carga', fmt: function (v) { return Number(v || 0).toFixed(2); },
      ymax: function (h) { return Math.max(1, maxOf([h.load1])); },
      series: function (h) { return [{ data: h.load1, fill: true }]; }
    },
    'ch-net': {
      title: 'rede (rx/tx)', fmt: function (v) { return rate(v || 0); },
      ymax: function (h) { return Math.max(1, maxOf([h.net_rx, h.net_tx])); },
      series: function (h) {
        return [
          { data: h.net_rx, fill: true },
          { data: h.net_tx, opacity: 0.45 }
        ];
      }
    }
  };

  function renderHistory() {
    if (!lastHist) return;
    var h = lastHist;
    var last = function (a) { return a && a.length ? a[a.length - 1] : 0; };
    Object.keys(CHARTS).forEach(function (id) {
      var c = CHARTS[id];
      drawChart(id, c.series(h), c.ymax(h), 24);
    });
    setText('c-cpu', (last(h.cpu) || 0).toFixed(0) + '%');
    setText('c-mem', (last(h.mem) || 0).toFixed(0) + '%');
    setText('c-load', Number(last(h.load1)).toFixed(2));
    setText('c-net', rate(last(h.net_rx)) + ' ↓ ' + rate(last(h.net_tx)) + ' ↑');
    if (modalChartId) fillModal(modalChartId);
  }

  // ---------- gráfico expandido (modal) ----------
  var modalEl = null, modalChartId = null;

  function ensureModal() {
    if (modalEl) return modalEl;
    modalEl = document.createElement('div');
    modalEl.className = 'modal';
    modalEl.innerHTML = '<div class="modal-box" role="dialog" aria-modal="true">' +
      '<div class="modal-head"><span id="modal-title"></span><button type="button" id="modal-close" aria-label="Fechar">✕</button></div>' +
      '<svg class="modal-chart" id="modal-chart" viewBox="0 0 80 40" preserveAspectRatio="none"></svg>' +
      '<div class="modal-stats" id="modal-stats"></div></div>';
    document.body.appendChild(modalEl);
    modalEl.addEventListener('click', function (ev) {
      if (ev.target === modalEl || ev.target.id === 'modal-close') closeModal();
    });
    document.addEventListener('keydown', function (ev) {
      if (ev.key === 'Escape' && modalChartId) closeModal();
    });
    return modalEl;
  }

  function closeModal() {
    modalChartId = null;
    if (modalEl) modalEl.classList.remove('open');
  }

  function fillModal(id) {
    var c = CHARTS[id];
    if (!c || !lastHist) return;
    var h = lastHist;
    var series = c.series(h);
    var ymax = c.ymax(h);
    setText('modal-title', c.title + ' · ' + currentRange);
    drawChart('modal-chart', series, ymax, 40);
    var s = stats(series[0].data);
    var extra = '';
    if (series.length > 1) {
      var s2 = stats(series[1].data);
      if (s2) extra = ' · tx máx ' + c.fmt(s2.max) + ' méd ' + c.fmt(s2.avg);
    }
    if (s) {
      setText('modal-stats',
        'agora ' + c.fmt(series[0].data[series[0].data.length - 1] || 0) +
        ' · mín ' + c.fmt(s.min) + ' · méd ' + c.fmt(s.avg) + ' · máx ' + c.fmt(s.max) + extra +
        ' · ' + (series[0].data.length) + ' pontos');
    }
  }

  function openModal(id) {
    if (!CHARTS[id]) return;
    modalChartId = id;
    ensureModal().classList.add('open');
    fillModal(id);
  }

  document.querySelectorAll('.charts figure').forEach(function (fig) {
    var svg = fig.querySelector('svg');
    if (!svg) return;
    fig.addEventListener('click', function () { openModal(svg.id); });
  });

  function loadHistory(range) {
    currentRange = range;
    document.querySelectorAll('.rng').forEach(function (b) {
      b.setAttribute('aria-pressed', String(b.dataset.range === range));
    });
    fetch('/api/sys/history?range=' + encodeURIComponent(range), { headers: { 'Accept': 'application/json' } })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (h) {
        if (!h) return;
        lastHist = h;
        renderHistory();
      })
      .catch(function () {});
  }

  document.querySelectorAll('.rng').forEach(function (b) {
    b.addEventListener('click', function () { loadHistory(b.dataset.range); });
  });

  function pollSys() {
    fetch('/api/sys', { headers: { 'Accept': 'application/json' } })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (s) {
        if (!s) return;
        setText('sys-cpu', s.cpu_pct + '%');
        var memPct = s.mem_total_kb > 0 ? Math.round(s.mem_used_kb / s.mem_total_kb * 100) : 0;
        setText('sys-mem', memPct + '%');
        var diskPct = s.disk_total_b > 0 ? Math.round(s.disk_used_b / s.disk_total_b * 100) : 0;
        setText('sys-disk', diskPct + '%');
        if (s.disk_total_b > 0) {
          var freeGb = (s.disk_avail_b || (s.disk_total_b - s.disk_used_b)) / 1e9;
          var totalGb = s.disk_total_b / 1e9;
          setText('sys-disk-sub', freeGb.toFixed(0) + ' GB livres de ' + totalGb.toFixed(0));
        }
        var l = s.load || [0, 0, 0];
        setText('sys-load', l[0].toFixed(2));
        setText('sys-extra', 'uptime ' + uptime(s.uptime_s || 0) + ' · ' + (s.hostname || ''));
      })
      .catch(function () {});
  }

  function pct(v) {
    if (v == null) return null;
    if (v >= 99.95) return '100%';
    return v.toFixed(1).replace('.', ',') + '%';
  }

  function poll() {
    fetch('/api/status', { headers: { 'Accept': 'application/json' } })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (arr) {
        if (!arr) return;
        arr.forEach(function (st, i) {
          var dot = document.getElementById('dot-' + i);
          var meta = document.getElementById('meta-' + i);
          if (!dot) return;
          dot.classList.toggle('up', st.up === true);
          dot.classList.toggle('down', st.up === false);
          var u = pct(st.up24);
          var ut = u ? ' · ' + u + ' 24h' : '';
          if (st.container_state) {
            var run = st.container_state === 'running';
            dot.classList.toggle('up', run);
            dot.classList.toggle('down', !run);
            dot.title = 'contêiner ' + st.container_state;
            if (meta) meta.textContent = 'contêiner ' + st.container_state + ut;
            return;
          }
          if (st.up === true) {
            dot.title = 'online';
            if (meta) meta.textContent = (st.ms != null ? 'online · ' + st.ms + ' ms' : 'online') + ut;
          } else if (st.up === false) {
            dot.title = 'offline';
            if (meta) meta.textContent = 'offline' + ut;
          } else {
            dot.title = 'local';
            if (meta) meta.textContent = 'local';
          }
        });
      })
      .catch(function () {});
  }

  function escHtml(s) {
    return String(s == null ? '' : s).replace(/[&<>"]/g, function (c) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c];
    });
  }

  function pollDocker() {
    var grid = document.getElementById('docker-grid');
    if (!grid) return;
    fetch('/api/docker', { headers: { 'Accept': 'application/json' } })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (d) {
        if (!d || !d.enabled) return;
        var msgEl = document.getElementById('docker-msg');
        if (!d.available) {
          grid.innerHTML = '';
          if (msgEl) msgEl.textContent = 'Docker indisponível' + (d.error ? ' — ' + d.error : '');
          return;
        }
        if (msgEl) msgEl.textContent = d.containers.length ? '' : 'nenhum contêiner';
        grid.innerHTML = d.containers.map(function (c) {
          var up = c.state === 'running';
          var meta = up
            ? (c.cpu ? c.cpu.toFixed(1) + '% cpu' : '') + (c.mem ? ' · ' + Math.round(c.mem / 1048576) + ' MB' : '')
            : (c.status || c.state);
          return '<div class="card docker-card"><span class="badge"><span class="glyph">▣</span></span>' +
            '<span class="info"><span class="card-name">' + escHtml(c.name) + '</span>' +
            '<span class="card-desc">' + escHtml(c.image) + '</span>' +
            '<span class="card-meta">' + escHtml(meta) + '</span></span>' +
            '<span class="dot ' + (up ? 'up' : 'down') + '"></span></div>';
        }).join('');
      })
      .catch(function () {});
  }

  pollSys();
  setInterval(pollSys, 3000);
  pollDocker();
  setInterval(pollDocker, 5000);
  loadHistory(currentRange);
  setInterval(function () { loadHistory(currentRange); }, 60000);
  poll();
  setInterval(poll, 5000);
})();
