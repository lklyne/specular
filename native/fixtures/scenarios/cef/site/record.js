// Records every input event the page gets into window.__log, for
// presence.sh to compare with the acts the app logged. A frame posts its
// events to the page above it, which logs them under the frame's name.
(() => {
  const log = (window.__log = []);
  const frame = window.parent !== window ? window.name || 'frame' : null;
  const kinds = ['mousemove', 'mousedown', 'mouseup', 'click', 'dblclick', 'contextmenu',
    'touchstart', 'touchmove', 'touchend', 'keydown', 'keyup', 'input', 'change', 'focusin'];
  const record = (event) => {
    const point = event.touches && event.touches[0] ? event.touches[0]
      : event.changedTouches && event.changedTouches[0] ? event.changedTouches[0] : event;
    const target = event.target;
    const entry = {
      t: event.type,
      id: (target && target.id) || (target && target.tagName) || '',
      x: point.clientX === undefined ? null : point.clientX,
      y: point.clientY === undefined ? null : point.clientY,
      at: Date.now(),
      trusted: event.isTrusted,
    };
    if (event.key !== undefined) entry.key = event.key;
    if (event.button !== undefined && event.type !== 'mousemove') entry.button = event.button;
    if (frame) {
      entry.frame = frame;
      window.parent.postMessage({ presenceLog: entry }, '*');
    }
    log.push(entry);
  };
  for (const kind of kinds) window.addEventListener(kind, record, { capture: true, passive: true });
  if (!frame) {
    window.addEventListener('message', (event) => {
      if (event.data && event.data.presenceLog) log.push(event.data.presenceLog);
    });
  }
})();
