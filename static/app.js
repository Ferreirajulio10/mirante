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
  poll();
  setInterval(poll, 5000);
})();
