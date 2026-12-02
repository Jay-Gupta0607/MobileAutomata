/*! MobileAutomata embed API — put a simulator in an iframe and drive it.
 *
 *   <script src="https://drdebmath.github.io/MobileAutomata/embed.js"></script>
 *   <div id="sim" style="height:520px"></div>
 *   <script>
 *     const sim = MobileAutomata.embed('#sim', { system: 'dma', params: { graph: 'cycle', 'graph.n': 8, budget: 'inf' } });
 *     await sim.ready;                       // the engine is loaded
 *     await sim.call('step', { count: 5 });  // every method answers with a Promise
 *     sim.on('update', (s) => console.log(s.state.cur));
 *   </script>
 *
 * Speaks the Mobility Matters unified postMessage protocol (`mm:*`) by default, and
 * accepts both `mm:*` and legacy `ma:*` responses/events for full backward compatibility:
 *   host → frame  { type: 'mm:call', id, method, params }
 *   frame → host  { type: 'mm:result', id, ok, result | error }
 *                 { type: 'mm:ready', sim, methods, state }
 *                 { type: 'mm:state', sim, event: 'update' | 'end' | 'reply', state }
 */
(function (global) {
  'use strict';
  var SYSTEMS = {
    workbench: { path: 'workbench/', title: 'Colour Exploration Workbench' },
    dma: { path: 'dma/', title: 'DMA Graph Exploration' },
    treasure: { path: 'treasure/', title: 'Treasure Hunt' },
  };
  var script = document.currentScript;
  var BASE = script && script.src ? new URL('.', script.src).href : new URL('.', location.href).href;

  function url(system, params, base) {
    var sys = SYSTEMS[system];
    if (!sys) throw new Error('unknown system ' + system + ' (' + Object.keys(SYSTEMS).join(', ') + ')');
    var u = new URL(sys.path, base || BASE);
    var q = u.searchParams;
    q.set('embed', '1');
    Object.keys(params || {}).forEach(function (k) {
      var v = params[k];
      if (v === undefined || v === null) return;
      if (Array.isArray(v)) v.forEach(function (x) { q.append(k, String(x)); });
      else q.set(k, String(v));
    });
    if (location.origin && location.origin !== 'null' && !q.has('origin')) q.set('origin', location.origin);
    return u.href;
  }

  function embed(target, opts) {
    opts = opts || {};
    var el = typeof target === 'string' ? document.querySelector(target) : target;
    if (!el) throw new Error('embed: no element ' + target);
    var src = url(opts.system || 'dma', opts.params, opts.base);
    var frameOrigin = new URL(src).origin;
    var protocol = opts.protocol === 'ma' ? 'ma' : 'mm';
    var iframe = document.createElement('iframe');
    iframe.src = src;
    iframe.title = opts.title || SYSTEMS[opts.system || 'dma'].title;
    iframe.style.cssText = 'border:0;width:' + (opts.width || '100%') + ';height:' + (opts.height || '100%') + ';display:block';
    iframe.setAttribute('loading', 'lazy');
    el.appendChild(iframe);

    var nextId = 0, waiting = {}, listeners = {}, readyResolve, isReady = false;
    var ready = new Promise(function (res) { readyResolve = res; });
    function markReady(data) {
      if (isReady) return;
      isReady = true;
      readyResolve(data);
      emit('ready', data);
    }
    function emit(event, data) { (listeners[event] || []).slice().forEach(function (fn) { try { fn(data); } catch (e) { console.error(e); } }); }
    function onMessage(e) {
      if (e.source !== iframe.contentWindow) return;
      if (frameOrigin !== 'null' && e.origin !== frameOrigin) return;
      var m = e.data;
      if (!m || typeof m !== 'object') return;
      if ((m.type === 'mm:result' || m.type === 'ma:result') && waiting[m.id]) {
        var w = waiting[m.id]; delete waiting[m.id];
        if (m.ok) w.resolve(m.result); else w.reject(new Error(m.error));
      } else if (m.type === 'mm:ready') {
        markReady({ methods: m.methods || [], state: m.state, sim: m.sim });
      } else if (m.type === 'mm:state') {
        if (m.event === 'update' || m.event === 'end') emit(m.event, m.state);
      } else if (m.type === 'mm:error' && m.id && waiting[m.id]) {
        var we = waiting[m.id]; delete waiting[m.id];
        we.reject(new Error(m.error));
      } else if (m.type === 'ma:event') {
        if (m.event === 'ready') markReady(m.data);
        else if (protocol === 'ma') emit(m.event, m.data);
      }
    }
    window.addEventListener('message', onMessage);

    return {
      iframe: iframe,
      ready: ready,
      /** Calls a method of the simulator; resolves with its result. */
      call: function (method, params) {
        return ready.then(function () {
          return new Promise(function (resolve, reject) {
            var id = ++nextId;
            waiting[id] = { resolve: resolve, reject: reject };
            iframe.contentWindow.postMessage(
              { type: protocol + ':call', id: id, method: method, params: params || {} },
              frameOrigin === 'null' ? '*' : frameOrigin
            );
          });
        });
      },
      /** Sends a direct mm:<command> message (play, pause, step, reset, set, state). */
      send: function (type, payload) {
        return ready.then(function () {
          var msg = Object.assign({ type: type.indexOf(':') >= 0 ? type : 'mm:' + type }, payload || {});
          iframe.contentWindow.postMessage(msg, frameOrigin === 'null' ? '*' : frameOrigin);
        });
      },
      /** Listens to 'ready', 'update', or 'end'; returns a function that stops listening. */
      on: function (event, fn) {
        (listeners[event] = listeners[event] || []).push(fn);
        return function () { listeners[event] = (listeners[event] || []).filter(function (f) { return f !== fn; }); };
      },
      destroy: function () {
        window.removeEventListener('message', onMessage);
        Object.keys(waiting).forEach(function (id) { waiting[id].reject(new Error('destroyed')); });
        waiting = {}; listeners = {};
        iframe.remove();
      },
    };
  }

  global.MobileAutomata = { version: '2', protocol: 'mm', systems: SYSTEMS, url: url, embed: embed };
})(typeof window !== 'undefined' ? window : this);
