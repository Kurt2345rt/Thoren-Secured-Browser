// Memory Saver ask pages, beforefrees or unload it, what ever is going on there.
(() => {
  const mark = '__thorenInUse';
  const top = window === window.top;
  const sockets = [];
  let used = false;
  // A frame inside the page (a quiz inside a school site, say tells the page itself.
  const inUse = () => {
    used = true;
    if (!top) try { window.top.postMessage(mark, '*'); } catch (e) {}
  };
  if (top) addEventListener('message', (e) => { if (e.data === mark) used = true; }, true);

  // Anything you typedudut chose now
  const search = '[type=search],[role=search],[role=searchbox],[role=combobox],[name=q],[name=search_query]';
  const typed = (e) => { if (e.isTrusted && !(e.target.closest && e.target.closest(search))) inUse(); };
  addEventListener('input', typed, true);
  addEventListener('change', typed, true);
  addEventListener('click', (e) => {

    if (e.isTrusted && e.target.closest && e.target.closest('[role=radio],[role=checkbox],[role=option],[role=switch]')) inUse();
  }, true);
  const watch = (name, made) => {
    const Real = window[name];
    if (Real) window[name] = new Proxy(Real, { construct(target, args, from) { const it = Reflect.construct(target, args, from); made(it); return it; } });
  };
  watch('WebSocket', (s) => { sockets.push(s); if (sockets.length > 40) sockets.shift(); });
  watch('RTCPeerConnection', inUse);
  const media = navigator.mediaDevices;
  for (const name of ['getUserMedia', 'getDisplayMedia']) {
    if (!media || !media[name]) continue;
    media[name] = new Proxy(media[name], { apply: (real, self, args) => Reflect.apply(real, self, args).then((stream) => { inUse(); return stream; }) });
  }

  if (top) {
    Object.defineProperty(window, '__thorenBusy', {
      value: () => used || !!window.onbeforeunload
        //live connection wow
        || sockets.some((s) => s.readyState < 2)
        || [...document.querySelectorAll('input,textarea')].some((e) => !/^(hidden|submit|button|image|reset|checkbox|radio)$/.test(e.type) && !e.closest(search) && e.value !== e.defaultValue),
    });
  }
})();
