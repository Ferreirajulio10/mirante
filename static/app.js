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

  function pollSys() {
    fetch('/api/sys', { headers: { 'Accept': 'application/json' } })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (s) {
        if (!s) return;
        setText('sys-cpu', s.cpu_pct + '%');
        setText('sys-cores', s.cores + ' núcleos');
        var memPct = s.mem_total_kb > 0 ? Math.round(s.mem_used_kb / s.mem_total_kb * 100) : 0;
        setText('sys-mem', memPct + '%');
        setText('sys-mem-sub', gb(s.mem_used_kb) + ' / ' + gb(s.mem_total_kb));
        var diskPct = s.disk_total_b > 0 ? Math.round(s.disk_used_b / s.disk_total_b * 100) : 0;
        setText('sys-disk', diskPct + '%');
        setText('sys-disk-sub', (s.disk_used_b / 1e9).toFixed(0) + ' / ' + (s.disk_total_b / 1e9).toFixed(0) + ' GB');
        setText('sys-load', (s.load1 || 0).toFixed(2));
        setText('sys-uptime', uptime(s.uptime_s || 0));
        setText('sys-host', s.hostname || '');
        var hostEl = document.getElementById('sys-host');
        if (hostEl) hostEl.title = s.kernel || '';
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
