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

  function gb(kb) {
    return (kb / 1024 / 1024).toFixed(1) + ' GB';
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

  // ---------- gráficos de histórico (degraus em SVG 80x24, estilo pixel) ----------
  var W = 80, H = 24, PAD = 1;

  function stepPath(data, ymax, close) {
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

  function drawChart(id, series, ymax) {
    var el = document.getElementById(id);
    if (!el) return;
    var html = '';
    series.forEach(function (s) {
      if (!s.data || !s.data.length) return;
      html += '<path d="' + stepPath(s.data, ymax, s.fill) + '" fill="' + (s.fill ? 'var(--accent)' : 'none') +
        '" fill-opacity="' + (s.fill ? '0.45' : '0') + '" stroke="var(' + s.color + ')" stroke-width="1" stroke-opacity="' + (s.opacity || 1) + '"/>';
    });
    el.innerHTML = html;
  }

  function maxOf(arrs) {
    var m = 0;
    arrs.forEach(function (a) { (a || []).forEach(function (v) { if (v > m) m = v; }); });
    return m;
  }

  var currentRange = '1h';
  var lastHist = null;

  function renderHistory() {
    if (!lastHist) return;
    var h = lastHist;
    var last = function (a) { return a && a.length ? a[a.length - 1] : 0; };
    drawChart('ch-cpu', [{ data: h.cpu, color: '--accent', fill: true }], 100);
    drawChart('ch-mem', [{ data: h.mem, color: '--accent', fill: true }], 100);
    var lm = Math.max(1, maxOf([h.load1]));
    drawChart('ch-load', [{ data: h.load1, color: '--accent', fill: true }], lm);
    var nm = Math.max(1, maxOf([h.net_rx, h.net_tx]));
    drawChart('ch-net', [
      { data: h.net_rx, color: '--accent', fill: true },
      { data: h.net_tx, color: '--accent', opacity: 0.45 }
    ], nm);
    setText('c-cpu', (last(h.cpu) || 0).toFixed(0) + '%');
    setText('c-mem', (last(h.mem) || 0).toFixed(0) + '%');
    setText('c-load', Number(last(h.load1)).toFixed(2));
    setText('c-net', rate(last(h.net_rx)) + ' ↓ ' + rate(last(h.net_tx)) + ' ↑');
  }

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
        var l = s.load || [0, 0, 0];
        setText('sys-load', l[0].toFixed(2));
        setText('sys-extra', 'uptime ' + uptime(s.uptime_s || 0) + ' · ' + (s.hostname || ''));
      })
      .catch(function () {});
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
          if (st.up === true) {
            dot.title = 'online';
            if (meta) meta.textContent = st.ms != null ? 'online · ' + st.ms + ' ms' : 'online';
          } else if (st.up === false) {
            dot.title = 'offline';
            if (meta) meta.textContent = 'offline';
          } else {
            dot.title = 'local';
            if (meta) meta.textContent = 'local';
          }
        });
      })
      .catch(function () {});
  }

  pollSys();
  setInterval(pollSys, 3000);
  loadHistory(currentRange);
  setInterval(function () { loadHistory(currentRange); }, 60000);
  poll();
  setInterval(poll, 5000);
})();
