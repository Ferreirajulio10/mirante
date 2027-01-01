(function () {
  var root = document.documentElement;

  function applyTheme(name) {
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

  function drawSpark(id, hist) {
    var el = document.getElementById(id);
    if (!el || !hist || !hist.length) return;
    var W = 80, H = 24, pad = 1;
    var off = W - hist.length - 1;
    var y = function (v) { return H - pad - Math.round(v / 100 * (H - 2 * pad)); };
    var d = 'M' + off + ',' + (H - pad);
    for (var i = 0; i < hist.length; i++) {
      var yy = y(hist[i]);
      d += ' L' + (off + i) + ',' + yy;
      d += ' L' + (off + i + 1) + ',' + yy;
    }
    d += ' L' + (W - 1) + ',' + (H - pad) + ' Z';
    el.innerHTML = '<path d="' + d + '" fill="var(--accent)" fill-opacity="0.55" stroke="var(--accent)" stroke-width="1"/>';
  }

  function pollSys() {
    fetch('/api/sys', { headers: { 'Accept': 'application/json' } })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (s) {
        if (!s) return;
        setText('sys-cpu', s.cpu_pct + '%');
        setText('sys-cores', (s.cores || 0) + ' núcleos');
        var memPct = s.mem_total_kb > 0 ? Math.round(s.mem_used_kb / s.mem_total_kb * 100) : 0;
        setText('sys-mem', memPct + '%');
        setText('sys-mem-sub', gb(s.mem_used_kb) + ' / ' + gb(s.mem_total_kb));
        var diskPct = s.disk_total_b > 0 ? Math.round(s.disk_used_b / s.disk_total_b * 100) : 0;
        setText('sys-load', (s.load1 || 0).toFixed(2));
        setText('sys-extra', 'disco ' + diskPct + '% · uptime ' + uptime(s.uptime_s || 0) + ' · ' + (s.hostname || ''));
        drawSpark('spark-cpu', s.cpu_hist);
        drawSpark('spark-mem', s.mem_hist);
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
  poll();
  setInterval(poll, 5000);
})();
