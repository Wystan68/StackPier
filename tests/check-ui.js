// Executed only for --check-ui. Wait for actual frames and check hit testing,
// not just the presence of elements in the embedded HTML.
(() => {
  const finish = id => window.ipc.postMessage(JSON.stringify({action:'uiCheck', id}));
  const visible = id => {
    const el = document.getElementById(id);
    if (!el) return false;
    const rect = el.getBoundingClientRect();
    const hit = document.elementFromPoint(rect.left + rect.width/2, rect.top + rect.height/2);
    return rect.width > 30 && rect.height > 10 && getComputedStyle(el).visibility === 'visible' && el.contains(hit);
  };
  const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
  (async () => {
    for (let i = 0; i < 90; ++i) {
      await frame();
      if (!document.documentElement.style.getPropertyValue('--ui-size')) continue;
      if (!['host','connect','configure'].every(visible)) continue;
      document.getElementById('configure').click();
      await frame();
      await frame();
      return finish(document.getElementById('settings').open && visible('savePrefs') ? 0 : 1);
    }
    finish(2);
  })().catch(() => finish(3));
})();
