// mdplay look prototype: the window, its parts and the tweaks panel. Plain script, no library.
'use strict';
(() => {
  const W = 1100, H = 700;
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const h = (tag, cls, html) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (html != null) e.innerHTML = html;
    return e;
  };
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  const fmt = (s) => {
    s = Math.max(0, Math.floor(s));
    const hh = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), x = s % 60;
    return (hh ? hh + ':' + String(m).padStart(2, '0') : m) + ':' + String(x).padStart(2, '0');
  };
  const win = $('#win'), stage = $('#stage'), scaler = $('#scaler'), tw = $('#tw');

  // ---- icons ----
  const svg = (vb, body, cls = '') =>
    `<svg viewBox="0 0 ${vb} ${vb}" class="${cls}" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`;
  const F = 'fill="currentColor" stroke="none"';
  const I = {
    stop: svg(16, `<rect x="4" y="4" width="8" height="8" rx="1.6" ${F}/>`),
    play: svg(16, `<path d="M5 3.3v9.4a.6.6 0 0 0 .9.5l7.6-4.7a.6.6 0 0 0 0-1L5.9 2.8a.6.6 0 0 0-.9.5z" ${F}/>`),
    pause: svg(16, `<rect x="3.8" y="3.2" width="3" height="9.6" rx="1" ${F}/><rect x="9.2" y="3.2" width="3" height="9.6" rx="1" ${F}/>`),
    prev: svg(16, `<rect x="3" y="3.5" width="1.8" height="9" rx=".8" ${F}/><path d="M12.6 3.9v8.2a.5.5 0 0 1-.8.4L6.2 8.4a.5.5 0 0 1 0-.8l5.6-4.1a.5.5 0 0 1 .8.4z" ${F}/>`),
    next: svg(16, `<rect x="11.2" y="3.5" width="1.8" height="9" rx=".8" ${F}/><path d="M3.4 3.9v8.2a.5.5 0 0 0 .8.4l5.6-4.1a.5.5 0 0 0 0-.8L4.2 3.5a.5.5 0 0 0-.8.4z" ${F}/>`),
    shuffle: svg(16, '<path d="M1.8 4.5h2.4c3.6 0 3.8 7 7.6 7h2.4M12.3 9.6l1.9 1.9-1.9 1.9M1.8 11.5h2.4c1.3 0 2.2-.8 2.8-1.9M9 6.4c.6-1.1 1.5-1.9 2.8-1.9h2.4M12.3 2.6l1.9 1.9-1.9 1.9"/>'),
    ham: svg(16, '<path d="M2.5 4.5h11M2.5 8h11M2.5 11.5h11"/>', 'ham'),
    down: svg(16, '<path d="M4 6l4 4 4-4"/>', 'chev'),
    check: svg(16, '<path d="M3.2 8.6l3 3 6.6-7.2"/>'),
    right: svg(16, '<path d="M6 3.8l4.2 4.2L6 12.2"/>'),
    power: svg(16, '<path d="M8 2.5v5M4.6 4.6a5 5 0 1 0 6.8 0"/>'),
    min: svg(10, '<path d="M1 5h8" stroke-width="1"/>'),
    max: svg(10, '<rect x="1" y="1" width="8" height="8" rx="1.2" stroke-width="1"/>'),
    close: svg(10, '<path d="M1.2 1.2l7.6 7.6M8.8 1.2L1.2 8.8" stroke-width="1"/>'),
    note: svg(16, `<path d="M6 12.5V4l7-1.5v8.5" stroke-width="2"/><circle cx="4.5" cy="12.5" r="2" ${F}/><circle cx="11.5" cy="11" r="2" ${F}/>`),
  };

  // ---- the library (the Rust mockup's, data.rs) ----
  const T = (title, secs, artist) => ({ title, secs, artist });
  const ALBUMS = [
    { artist: 'Harbour Lights', title: 'Slow Tide', year: 2019, genre: 'Ambient', c1: 0x1f4e5f, c2: 0xd9a441,
      tracks: [T('Low Water', 312), T('Salt Marsh', 268), T('The Lighthouse Keeper', 401), T('Fog Bank', 227), T('Ebb', 355), T('Moorings', 290)] },
    { artist: 'Nadia Ferreira Quartet', title: 'Night Shift', year: 2016, genre: 'Jazz', c1: 0x3b1d3a, c2: 0xe07a5f,
      tracks: [T('Blue Room', 383), T('After Hours', 452), T('Taxi Rank', 298, 'Nadia Ferreira & Tom Okafor'), T('Neon Rain', 341), T('Last Tram Home', 509)] },
    { artist: 'Copperline', title: 'Static Gardens', year: 2022, genre: 'Electronic', c1: 0x0f3d2e, c2: 0x9be564,
      tracks: [T('Photosynth', 244), T('Greenhouse Effect', 287), T('Pollen Count', 199), T('Signal Bloom', 330), T('Trellis', 262), T('Compost Heap', 305), T('Wilting Point', 276), T('Seed Bank', 218)] },
    { artist: 'Various Artists', title: 'Midnight Radio Vol. 2', year: 2021, genre: 'Compilation', c1: 0x14213d, c2: 0xfca311,
      tracks: [T('Station Identification', 184, 'The Dials'), T('Long Wave', 251, 'Marisol Vega'), T('Interference', 229, 'Copperline'), T('Request Line', 303, 'Harbour Lights'), T('Sign-Off', 197, 'Ondes')] },
    { artist: 'Ondes', title: 'Continuous Mix 04', year: 2023, genre: 'House', c1: 0x5a189a, c2: 0xff6d00,
      tracks: [T('Continuous Mix 04 (Full Set)', 3486)] },
    { artist: 'The Dials', title: 'Frequency Modulation', year: 2014, genre: 'Indie rock', c1: 0x6b0f1a, c2: 0xf2e8cf,
      tracks: [T('Carrier Wave', 214), T('Sideband', 187), T('Squelch', 243), T('Tuning Fork', 201), T('Dead Air', 268), T('Crossfade', 232), T('Overmodulated', 179)] },
    { artist: 'Marisol Vega', title: 'Cartografía', year: 2020, genre: 'Folk', c1: 0x8c5e34, c2: 0xf4e3b2,
      tracks: [T('Norte', 256), T('Río Abajo', 301), T('Mapa de Sal', 278), T('Las Islas', 334)] },
  ];
  const CHAPTERS = [[0, 'Intro: Warm Up'], [412, 'Ondes - Sunday Mood'], [781, 'Copperline - Photosynth (Ondes Edit)'],
    [1190, 'Marisol Vega - Norte (Dub)'], [1566, 'Ondes - Low Sun'], [1975, 'The Dials - Carrier Wave (Rework)'],
    [2402, 'Ondes - Afterglow'], [2880, 'Outro: Night Bus']];
  const ORDERS = ['Default', 'Repeat (playlist)', 'Repeat (track)', 'Random', 'Shuffle (tracks)', 'Shuffle (albums)', 'Shuffle (folders)'];
  const TITLES = ['File', 'Edit', 'View', 'Playback', 'Library', 'Help'];
  const PL = [];
  ALBUMS.forEach((a, ai) => a.tracks.forEach((t, ti) => PL.push({ ai, ti })));
  const album = (i) => ALBUMS[PL[i].ai];
  const track = (i) => ALBUMS[PL[i].ai].tracks[PL[i].ti];

  // ---- colours ----
  const arr = (c) => [(c >> 16) & 255, (c >> 8) & 255, c & 255];
  const hexArr = (s) => arr(parseInt(s.replace('#', ''), 16));
  const css = (a) => `rgb(${a.map((v) => Math.round(v)).join(' ')})`;
  const mixc = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
  const lum = (c) => {
    const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
    return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]);
  };
  const contrast = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  const legible = (c, bg, ratio) => {
    const to = lum(bg) < 0.5 ? [255, 255, 255] : [0, 0, 0];
    for (let t = 0; t <= 1.001; t += 0.03) { const m = mixc(c, to, t); if (contrast(m, bg) >= ratio) return m; }
    return to;
  };
  const PAGE = { dark: '#141414', light: '#ffffff', warm: '#fbf8f3', cool: '#f9fbfd' };

  // ---- covers (covers.rs, painted the same way) ----
  const COVERS = ALBUMS.map((a, index) => {
    const n = 200, c = document.createElement('canvas');
    c.width = c.height = n;
    const g = c.getContext('2d'), img = g.createImageData(n, n);
    const A = arr(a.c1), B = arr(a.c2);
    const [cx, cy] = [[0.68, 0.36], [0.30, 0.62], [0.50, 0.50], [0.72, 0.70]][index % 4];
    const radius = 0.18 + 0.04 * (index % 3);
    for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
      const fx = x / n, fy = y / n;
      let col = mixc(A, mixc(A, B, 0.35), fy);
      const d = Math.hypot(fx - cx, fy - cy);
      if (d < radius) col = mixc(B, A, (d / radius) ** 3 * 0.5);
      else if (d < radius + 0.012) col = mixc(col, B, 0.5);
      if (Math.abs(fy - 0.82) < 0.025 + 0.01 * (index % 2)) col = mixc(col, [235, 235, 235], 0.55);
      const k = (y * n + x) * 4;
      img.data[k] = col[0]; img.data[k + 1] = col[1]; img.data[k + 2] = col[2]; img.data[k + 3] = 255;
    }
    g.putImageData(img, 0, 0);
    return c.toDataURL();
  });

  // ---- settings ----
  // The owner's default (D-024).
  const DEF = { theme: 'dark', accent: 'art', accentc: '#4fa3a5', backdrop: 'acrylic', reach: 'side', menumat: 'solid', wall: 'bloom',
    radius: 6, shadow: 60, depth: 'tones-shadows', join: 'on', mrow: 26, motion: 'fluent', entrance: 'unfold', subdelay: 200,
    titlebar: 'custom', menubar: 'alt', seek: 'row', transport: 'toggle', rows: 'bar', scroll: 'thin' };
  const S = Object.assign({}, DEF);
  try { Object.assign(S, JSON.parse(localStorage.getItem('mdplay-look') || '{}')); } catch (e) { /* no storage */ }
  // Only what differs from the default is kept, so a changed default reaches the next load.
  const save = () => {
    const diff = {};
    for (const k in S) if (S[k] !== DEF[k]) diff[k] = S[k];
    try { localStorage.setItem('mdplay-look', JSON.stringify(diff)); } catch (e) { /* no storage */ }
  };
  const K = () => ({ off: 0, snappy: 0.66, fluent: 1, soft: 1.5 }[S.motion] ?? 1);

  // ---- easing and tweens (the shared anim's curves) ----
  const bez = (x1, y1, x2, y2) => (t) => {
    if (t <= 0) return 0;
    if (t >= 1) return 1;
    const c = (a, b, u) => 3 * (1 - u) * (1 - u) * u * a + 3 * (1 - u) * u * u * b + u * u * u;
    let lo = 0, hi = 1, u = t;
    for (let i = 0; i < 24; i++) { u = (lo + hi) / 2; if (c(x1, x2, u) < t) lo = u; else hi = u; }
    return c(y1, y2, u);
  };
  const P2P = bez(0.55, 0.55, 0, 1);
  const tweens = new Map();
  function tween(key, from, to, ms, ease, step) {
    const old = tweens.get(key);
    if (old) cancelAnimationFrame(old.raf);
    const dur = ms * K();
    if (dur <= 0 || from === to) { step(to); tweens.delete(key); return; }
    const t0 = performance.now();
    const rec = {};
    const frame = (now) => {
      const p = clamp((now - t0) / dur, 0, 1);
      step(from + (to - from) * ease(p));
      if (p < 1) rec.raf = requestAnimationFrame(frame); else tweens.delete(key);
    };
    rec.raf = requestAnimationFrame(frame);
    tweens.set(key, rec);
  }
  const after = (ms, f) => setTimeout(f, Math.max(0, ms * K()) + 20);

  // ---- playback ----
  const P = { idx: PL.findIndex((p) => p.ai === 4), pos: 812, playing: true, paused: false, order: 0, vol: -6, stopAfter: false };
  const len = () => (P.playing ? track(P.idx).secs : 0);
  const selected = new Set([P.idx]);
  let focusIdx = P.idx, anchorIdx = P.idx;
  const collapsed = new Set();

  // ---- the window's parts ----
  win.innerHTML = `
  <div class="tb chrome" id="tb">
    <div class="appicon">${I.note}</div>
    <div id="tbtitles"></div>
    <div class="center"><span class="wtitle" id="wtitle"></span></div>
    <div class="caps"><div class="cap">${I.min}</div><div class="cap">${I.max}</div><div class="cap close">${I.close}</div></div>
  </div>
  <div class="mbrow chrome" id="mbrow"></div>
  <div class="tool chrome" id="tool">
    <div id="tooltitles" style="display:contents"></div>
    <div class="btn" id="b-stop" title="Stop">${I.stop}</div>
    <div class="btn" id="b-play" title="Play">${I.play}</div>
    <div class="btn" id="b-pause" title="Pause">${I.pause}</div>
    <div class="btn" id="b-toggle" title="Play/Pause"><div class="swap">${I.play}${I.pause}</div></div>
    <div class="btn" id="b-prev" title="Previous">${I.prev}</div>
    <div class="btn" id="b-next" title="Next">${I.next}</div>
    <div class="btn" id="b-rand" title="Random">${I.shuffle}</div>
    <div id="toolseek" style="display:contents"></div>
    <div class="field" id="order"><span class="lbl"></span>${I.down}</div>
    <div class="knobw"><div class="knob" id="knob"></div><div class="voltext" id="voltext"></div></div>
    <div class="spacer"></div>
    <div class="btn" id="b-menu" title="Menu">${I.ham}</div>
  </div>
  <div class="seekrow chrome" id="seekrow">
    <div class="npstrip" id="npstrip"><img alt=""><div class="t"></div></div>
    <div class="seekblk" id="seekblk">
      <div class="time" id="tl"></div>
      <div class="seek" id="seek"><div class="segs"></div><div class="fill"></div><div class="thumb"></div><div class="tip"></div></div>
      <div class="time r" id="tr"></div>
    </div>
  </div>
  <div class="main" id="main">
    <div class="pane left" id="left"><div class="art"><img class="big" id="artimg" alt=""><div><div class="t1" id="art1"></div><div class="t2" id="art2"></div></div></div></div>
    <div class="div v" id="dv"></div>
    <div class="right">
      <div class="pane pl" id="pl"><div class="scroller" id="scroller"></div><div class="sb" id="sb"><div class="trk"></div><div class="th"></div></div></div>
      <div class="div h" id="dh"></div>
      <div class="pane tabs" id="tabs">
        <div class="strip" id="strip"><div class="tabhover"></div><div class="ind"></div></div>
        <div class="panels">
          <div class="panel np on" id="p-np"><img alt=""><div class="info"><div class="t1"></div><div class="t2"></div><div class="t3"></div><div class="t4"></div><canvas id="wave"></canvas></div></div>
          <div class="panel spec" id="p-spec"><canvas id="spec"></canvas></div>
          <div class="panel console" id="p-con"></div>
        </div>
      </div>
    </div>
  </div>
  <div class="status chrome" id="status"></div>
  <div id="layer"></div>`;
  const layer = $('#layer');

  // The menu bar's titles, moved between the title bar, their own row and the toolbar.
  const titles = h('div', 'titles');
  titles.id = 'titles';
  TITLES.forEach((t, i) => { const m = h('div', 'mt', `<span>${t}</span>`); m.dataset.i = i; titles.append(m); });
  const vsep = h('div', 'vsep');

  function placeChrome() {
    closeAll(true);
    const custom = S.titlebar === 'custom';
    const where = S.menubar === 'toolbar' ? 'tool' : custom && S.menubar === 'row' ? 'tb' : 'mb';
    if (where === 'tool') $('#tooltitles').append(titles, vsep);
    else if (where === 'tb') $('#tbtitles').append(titles);
    else $('#mbrow').append(titles);
    vsep.style.display = where === 'tool' ? '' : 'none';
    const mbShown = where === 'mb' && (S.menubar === 'row' || altShown);
    $('#mbrow').classList.toggle('gone', !mbShown);
    $('.tb .center').style.justifyContent = custom ? 'center' : 'flex-start';
    $('.tb .center').style.paddingLeft = custom ? '' : '0';
    if (S.seek === 'toolbar') { $('#toolseek').append($('#seekblk')); $('#seekrow').style.display = 'none'; }
    else { $('#seekrow').append($('#seekblk')); $('#seekrow').style.display = ''; }
    const toggle = S.transport === 'toggle';
    $('#b-play').style.display = toggle ? 'none' : '';
    $('#b-pause').style.display = toggle ? 'none' : '';
    $('#b-toggle').style.display = toggle ? '' : 'none';
  }
  let altShown = false;
  function showAltBar(on) {
    if (S.menubar !== 'alt' || S.titlebar === 'custom' && false) return;
    altShown = on;
    $('#mbrow').classList.toggle('gone', !on);
  }

  // ---- toolbar ----
  function refreshTransport() {
    const on = P.playing && !P.paused;
    $('#b-play').classList.toggle('on', on);
    $('#b-pause').classList.toggle('on', P.playing && P.paused);
    $('#b-stop').classList.toggle('dis', !P.playing);
    $('#b-pause').classList.toggle('dis', !P.playing);
    const [pl, pa] = $$('#b-toggle .swap svg');
    pl.classList.toggle('off', on);
    pa.classList.toggle('off', !on);
    $('#order .lbl').textContent = ORDERS[P.order];
  }
  function play(i, at = 0) {
    P.idx = i; P.pos = at; P.playing = true; P.paused = false;
    nowPlayingChanged();
  }
  function stop() { P.playing = false; P.paused = false; P.pos = 0; nowPlayingChanged(); }
  function pause() { if (P.playing) { P.paused = !P.paused; refreshTransport(); updateTime(); kickSpectrum(); } }
  function next(d = 1) {
    const i = P.order === 3 ? Math.floor(Math.random() * PL.length) : (P.idx + d + PL.length) % PL.length;
    play(i);
  }
  $('#b-stop').onclick = stop;
  $('#b-play').onclick = () => { if (!P.playing) play(focusIdx); else if (P.paused) pause(); };
  $('#b-pause').onclick = pause;
  $('#b-toggle').onclick = () => { if (!P.playing) play(focusIdx); else pause(); };
  $('#b-prev').onclick = () => next(-1);
  $('#b-next').onclick = () => next(1);
  $('#b-rand').onclick = () => play(Math.floor(Math.random() * PL.length));

  // knob: mdplay's volume curve, a vertical drag, the wheel, a double click for 0 dB
  const volT = (db) => 1 - Math.sqrt(-clamp(db, -100, 0) / 100);
  const tVol = (t) => (t <= 0 ? -100 : -100 * (1 - t) * (1 - t));
  let knobShown = volT(P.vol);
  const knob = $('#knob');
  const kp = (a, r) => [19 + r * Math.sin(a * Math.PI / 180), 19 - r * Math.cos(a * Math.PI / 180)];
  const arc = (a0, a1, r) => {
    const [x0, y0] = kp(a0, r), [x1, y1] = kp(a1, r);
    return `M${x0.toFixed(2)} ${y0.toFixed(2)}A${r} ${r} 0 ${a1 - a0 > 180 ? 1 : 0} 1 ${x1.toFixed(2)} ${y1.toFixed(2)}`;
  };
  function drawKnob(t) {
    const a = -135 + 270 * clamp(t, 0, 1);
    const [px0, py0] = kp(a, 4), [px1, py1] = kp(a, 9);
    knob.innerHTML = `<svg viewBox="0 0 38 38"><path class="ring" d="${arc(-135, 135, 16)}"/>${t > 0.004 ? `<path class="val" d="${arc(-135, a, 16)}"/>` : ''}
      <circle class="face" cx="19" cy="19" r="11.5"/><line class="ptr" x1="${px0}" y1="${py0}" x2="${px1}" y2="${py1}"/></svg>`;
    $('#voltext').textContent = (P.vol <= -99.9 ? '-inf' : P.vol.toFixed(1)) + ' dB';
  }
  function setVol(db, glide) {
    P.vol = clamp(db, -100, 0);
    const to = volT(P.vol);
    if (glide) tween('knob', knobShown, to, 167, P2P, (v) => { knobShown = v; drawKnob(v); });
    else { tweens.delete('knob'); knobShown = to; drawKnob(to); }
  }
  knob.addEventListener('pointerdown', (e) => {
    knob.setPointerCapture(e.pointerId);
    const y0 = e.clientY, t0 = volT(P.vol);
    const move = (ev) => setVol(tVol(clamp(t0 + (y0 - ev.clientY) / scale / 200 * (ev.shiftKey ? 0.25 : 1), 0, 1)), false);
    const up = () => { knob.removeEventListener('pointermove', move); knob.removeEventListener('pointerup', up); };
    knob.addEventListener('pointermove', move);
    knob.addEventListener('pointerup', up);
  });
  knob.addEventListener('wheel', (e) => { e.preventDefault(); setVol(tVol(clamp(volT(P.vol) - Math.sign(e.deltaY) * 0.03, 0, 1)), true); }, { passive: false });
  knob.addEventListener('dblclick', () => setVol(0, true));

  // ---- seek bar ----
  const seek = $('#seek'), tip = $('.tip', seek);
  function seekSegs() {
    const L = len(), mix = P.playing && L > 3000;
    const edges = mix ? CHAPTERS.map((c) => c[0] / L).concat([1]) : [0, 1];
    const html = edges.slice(0, -1).map((a, i) => {
      const b = edges[i + 1];
      return `<div class="seg" style="left:calc(${a * 100}% + ${i ? 1 : 0}px);width:calc(${(b - a) * 100}% - ${i ? 2 : 1}px)"></div>`;
    }).join('');
    $('.segs', seek).innerHTML = html;
    $('.fill', seek).innerHTML = html;
  }
  const chapterAt = (s) => { let c = null; if (len() > 3000) for (const x of CHAPTERS) if (x[0] <= s) c = x; return c; };
  function seekFrac(e) { const r = seek.getBoundingClientRect(); return clamp((e.clientX - r.left) / r.width, 0, 1); }
  seek.addEventListener('pointermove', (e) => {
    if (!P.playing) return;
    const f = seekFrac(e), s = f * len(), c = chapterAt(s);
    tip.innerHTML = `<b>${fmt(s)}</b>${c ? `<i>${esc(c[1])}</i>` : ''}`;
    tip.style.left = f * seek.offsetWidth + 'px';
    tip.classList.add('show');
  });
  seek.addEventListener('pointerleave', () => tip.classList.remove('show'));
  seek.addEventListener('pointerdown', (e) => {
    if (!P.playing) return;
    seek.setPointerCapture(e.pointerId);
    seek.classList.add('drag', 'glide');
    P.pos = seekFrac(e) * len();
    updateTime();
    after(167, () => seek.classList.remove('glide'));
    const move = (ev) => { seek.classList.remove('glide'); P.pos = seekFrac(ev) * len(); updateTime(); };
    const up = () => { seek.classList.remove('drag'); seek.removeEventListener('pointermove', move); seek.removeEventListener('pointerup', up); };
    seek.addEventListener('pointermove', move);
    seek.addEventListener('pointerup', up);
  });

  function updateTime() {
    const L = len();
    $('#tl').textContent = fmt(P.playing ? P.pos : 0);
    $('#tr').textContent = P.playing ? fmt(L) : '';
    seek.classList.toggle('off', !P.playing);
    seek.style.setProperty('--p', (P.playing && L ? (P.pos / L) * 100 : 0) + '%');
    const a = album(P.idx), t = track(P.idx);
    $('#status').textContent = P.playing ? `FLAC | 880 kbps | 44100 Hz | stereo | ${fmt(P.pos)} / ${fmt(L)}${P.paused ? ' | paused' : ''}` : 'Stopped.';
    const c = chapterAt(P.pos);
    $('#p-np .t4').textContent = P.playing ? (c ? `Chapter ${CHAPTERS.indexOf(c) + 1}: ${c[1]}` : `Track ${PL[P.idx].ti + 1} of ${a.tracks.length}`) : '';
    drawWave();
    void t;
  }
  setInterval(() => {
    if (P.playing && !P.paused) {
      P.pos += 0.2;
      if (P.pos >= len()) { if (P.stopAfter) { P.stopAfter = false; stop(); } else next(1); }
      updateTime();
    }
  }, 200);

  function nowPlayingChanged() {
    const a = album(P.idx), t = track(P.idx), ai = PL[P.idx].ai;
    $('#wtitle').textContent = P.playing ? `${a.artist} - ${t.title} [mdplay]` : 'mdplay';
    const img = $('#artimg');
    if (img.dataset.ai !== String(ai)) {
      img.style.opacity = '0';
      after(120, () => { img.src = COVERS[ai]; img.dataset.ai = ai; img.style.opacity = '1'; });
      if (!img.src) { img.src = COVERS[ai]; img.dataset.ai = ai; img.style.opacity = '1'; }
    }
    $('#art1').textContent = a.title;
    $('#art2').textContent = a.artist;
    $('#p-np img').src = COVERS[ai];
    $('#p-np .t1').textContent = t.title;
    $('#p-np .t2').textContent = t.artist || a.artist;
    $('#p-np .t3').textContent = `${a.title}  ·  ${a.year}  ·  ${a.genre}`;
    $('#npstrip img').src = COVERS[ai];
    $('#npstrip .t').innerHTML = `${esc(t.title)} <i>· ${esc(t.artist || a.artist)}</i>`;
    waveFor = -1;
    seekSegs();
    refreshTransport();
    updateRows();
    updateAccent();
    updateTime();
    kickSpectrum();
  }

  // ---- playlist ----
  const scroller = $('#scroller');
  function renderPlaylist() {
    scroller.innerHTML = '';
    let i = 0;
    ALBUMS.forEach((a, ai) => {
      const total = a.tracks.reduce((s, t) => s + t.secs, 0);
      const g = h('div', 'grp' + (collapsed.has(ai) ? ' shut' : ''));
      g.dataset.ai = ai;
      const gh = h('div', 'gh', `<div class="cv">${I.down}</div><span>${esc(a.artist)} - [${a.year}] ${esc(a.title)}</span><span class="cnt">${a.tracks.length} track${a.tracks.length > 1 ? 's' : ''} · ${fmt(total)}</span><div class="ln"></div>`);
      const body = h('div', 'gbody'), gin = h('div', 'gin');
      gin.append(Object.assign(h('img', 'cov'), { src: COVERS[ai], alt: '' }));
      a.tracks.forEach((t, ti) => {
        const r = h('div', 'row', `<div class="c">${esc(a.artist)} - ${esc(a.title)}</div><div class="c n">${String(ti + 1).padStart(2, '0')}</div><div class="c ti">${esc(t.title)}${t.artist ? ` <i>// ${esc(t.artist)}</i>` : ''}</div><div class="c d">${fmt(t.secs)}</div>`);
        r.dataset.i = i++;
        gin.append(r);
      });
      body.append(gin);
      if (collapsed.has(ai)) body.style.height = '0px';
      g.append(gh, body);
      scroller.append(g);
    });
    updateRows();
  }
  function updateRows() {
    $$('.row', scroller).forEach((r) => {
      const i = +r.dataset.i;
      r.classList.toggle('sel', selected.has(i));
      r.classList.toggle('playing', P.playing && i === P.idx);
      r.classList.toggle('focus', i === focusIdx);
    });
  }
  function toggleGroup(g) {
    const ai = +g.dataset.ai, b = $('.gbody', g);
    const shut = g.classList.toggle('shut');
    const full = $('.gin', b).offsetHeight;
    if (shut) {
      collapsed.add(ai);
      b.style.height = full + 'px';
      void b.offsetHeight;
      b.style.height = '0px';
    } else {
      collapsed.delete(ai);
      b.style.height = full + 'px';
      after(250, () => { if (!g.classList.contains('shut')) b.style.height = ''; updateSb(); });
    }
    after(260, updateSb);
  }
  scroller.addEventListener('pointerdown', (e) => {
    const cv = e.target.closest('.cv');
    if (cv) { toggleGroup(cv.closest('.grp')); return; }
    const r = e.target.closest('.row');
    if (!r || e.button !== 0) return;
    const i = +r.dataset.i;
    if (e.ctrlKey) { if (selected.has(i)) selected.delete(i); else selected.add(i); anchorIdx = i; }
    else if (e.shiftKey) { selected.clear(); for (let k = Math.min(anchorIdx, i); k <= Math.max(anchorIdx, i); k++) selected.add(k); }
    else { selected.clear(); selected.add(i); anchorIdx = i; }
    focusIdx = i;
    updateRows();
  });
  scroller.addEventListener('dblclick', (e) => {
    const gh = e.target.closest('.gh');
    if (gh && !e.target.closest('.cv')) { toggleGroup(gh.closest('.grp')); return; }
    const r = e.target.closest('.row');
    if (r) play(+r.dataset.i);
  });
  scroller.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    const r = e.target.closest('.row');
    if (!r) return;
    const i = +r.dataset.i;
    if (!selected.has(i)) { selected.clear(); selected.add(i); anchorIdx = i; }
    focusIdx = i;
    updateRows();
    const p = pointIn(e);
    openMenu('ctx', ctxItems(), { point: p });
  });

  // overlay scrollbar
  const sb = $('#sb'), th = $('.th', sb);
  let scrollTimer = 0;
  function updateSb() {
    const ch = scroller.scrollHeight, vh = scroller.clientHeight, top = scroller.scrollTop;
    sb.style.display = ch > vh + 1 ? '' : 'none';
    const tr = sb.clientHeight, hgt = Math.max(28, (tr * vh) / ch);
    th.style.height = hgt + 'px';
    th.style.top = ((tr - hgt) * top) / Math.max(1, ch - vh) + 'px';
  }
  scroller.addEventListener('scroll', () => {
    updateSb();
    $('#pl').classList.add('scrolling');
    clearTimeout(scrollTimer);
    scrollTimer = setTimeout(() => $('#pl').classList.remove('scrolling'), 900);
  });
  sb.addEventListener('pointerdown', (e) => {
    sb.setPointerCapture(e.pointerId);
    sb.classList.add('drag');
    const r = sb.getBoundingClientRect(), tr = th.getBoundingClientRect();
    if (e.clientY < tr.top || e.clientY > tr.bottom) {
      scroller.scrollBy({ top: (e.clientY < tr.top ? -1 : 1) * scroller.clientHeight * 0.9, behavior: K() ? 'smooth' : 'auto' });
    }
    const y0 = e.clientY, s0 = scroller.scrollTop;
    const move = (ev) => {
      const range = r.height - tr.height;
      scroller.scrollTop = s0 + ((ev.clientY - y0) / Math.max(1, range)) * (scroller.scrollHeight - scroller.clientHeight);
    };
    const up = () => { sb.classList.remove('drag'); sb.removeEventListener('pointermove', move); sb.removeEventListener('pointerup', up); };
    sb.addEventListener('pointermove', move);
    sb.addEventListener('pointerup', up);
  });

  // ---- tab stack ----
  const strip = $('#strip'), ind = $('.ind', strip), thov = $('.tabhover', strip);
  const TABS = [['Now playing', 'p-np'], ['Spectrum', 'p-spec'], ['Console', 'p-con']];
  let activeTab = 0;
  TABS.forEach(([name], i) => {
    const t = h('div', 'tab' + (i === 0 ? ' on' : ''), name);
    t.dataset.i = i;
    t.onclick = () => setTab(i);
    t.onmouseenter = () => {
      if (i === activeTab) { thov.style.opacity = '0'; return; }
      thov.style.left = t.offsetLeft + 3 + 'px';
      thov.style.width = t.offsetWidth - 6 + 'px';
      thov.style.opacity = '1';
    };
    strip.append(t);
  });
  strip.onmouseleave = () => { thov.style.opacity = '0'; };
  function placeInd() {
    const t = $$('.tab', strip)[activeTab];
    ind.style.left = t.offsetLeft + 'px';
    ind.style.width = t.offsetWidth + 'px';
  }
  function setTab(i) {
    activeTab = i;
    thov.style.opacity = '0';
    $$('.tab', strip).forEach((t, k) => t.classList.toggle('on', k === i));
    TABS.forEach(([, id], k) => $('#' + id).classList.toggle('on', k === i));
    placeInd();
    kickSpectrum();
    drawWave();
  }
  $('#p-con').innerHTML = ['foobar2000 v2.25 (x64)', 'Components loaded in: 0:00.081', 'mdplay (mockup): user interface started in 6.1 ms', 'Playlist loaded: 36 items', 'Opening track for playback: "Continuous Mix 04 (Full Set).flac"'].map((l) => `<div>${esc(l)}</div>`).join('');

  // waveform of the playing track, made up but steady for each track
  let waveFor = -1, wavePeaks = [];
  function rng(seed) { return () => { seed |= 0; seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; }
  function drawWave() {
    const c = $('#wave');
    if (activeTab !== 0 || !c.clientWidth) return;
    const dpr = window.devicePixelRatio || 1, w = c.clientWidth, hh = c.clientHeight;
    if (c.width !== Math.round(w * dpr)) { c.width = Math.round(w * dpr); c.height = Math.round(hh * dpr); }
    const n = Math.floor(w / 3);
    if (waveFor !== P.idx || wavePeaks.length !== n) {
      const r = rng(P.idx * 7919 + 13);
      let v = 0.5;
      wavePeaks = Array.from({ length: n }, (_, i) => { v = clamp(v + (r() - 0.5) * 0.35, 0.18, 1); const env = Math.min(1, i / 6, (n - i) / 6); return v * (0.55 + 0.45 * r()) * env; });
      waveFor = P.idx;
    }
    const g = c.getContext('2d');
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, hh);
    const cs = getComputedStyle(win), played = P.playing && len() ? P.pos / len() : 0;
    const acc = cs.getPropertyValue('--accent').trim(), rest = S.theme === 'dark' ? 'rgb(255 255 255/.28)' : 'rgb(0 0 0/.22)';
    wavePeaks.forEach((p, i) => {
      const bh = Math.max(1, p * hh);
      g.fillStyle = i / n < played ? acc : rest;
      g.fillRect(i * 3, (hh - bh) / 2, 2, bh);
    });
  }
  $('#wave').addEventListener('pointerdown', (e) => {
    if (!P.playing) return;
    const r = e.target.getBoundingClientRect();
    P.pos = clamp((e.clientX - r.left) / r.width, 0, 1) * len();
    updateTime();
  });

  // spectrum: 48 bars with held peaks and a stereo meter; wakes only while visible and moving
  const NB = 48, bars = new Float32Array(NB), peaks = new Float32Array(NB), hold = new Float32Array(NB);
  const meters = [0, 0], mpk = [0, 0];
  let specRaf = 0, lastT = 0;
  function kickSpectrum() { if (!specRaf && activeTab === 1) { lastT = performance.now(); specRaf = requestAnimationFrame(specFrame); } }
  function specFrame(now) {
    specRaf = 0;
    const dt = Math.min(0.05, (now - lastT) / 1000);
    lastT = now;
    const live = P.playing && !P.paused, t = P.pos;
    let moving = false;
    for (let b = 0; b < NB; b++) {
      let target = 0;
      if (live) {
        const f = b / NB;
        target = 0.78 - f * 0.42 + 0.14 * Math.sin(t * 2.1 + b * 0.37) + 0.09 * Math.sin(t * 5.3 + b * 0.9) + (Math.random() - 0.5) * 0.08;
        if (b < 8) target += 0.22 * Math.max(0, Math.sin(t * Math.PI * 4.1)) ** 8;
        target = clamp(target, 0, 1);
      }
      bars[b] = target > bars[b] ? bars[b] + (target - bars[b]) * 0.6 : Math.max(target, bars[b] - 1.6 * dt);
      if (bars[b] >= peaks[b]) { peaks[b] = bars[b]; hold[b] = 0.5; }
      else if (hold[b] > 0) hold[b] -= dt;
      else peaks[b] = Math.max(0, peaks[b] - 0.7 * dt);
      if (bars[b] > 0.001 || peaks[b] > 0.001) moving = true;
    }
    for (let k = 0; k < 2; k++) {
      const v = live ? clamp(0.72 + 0.16 * Math.sin(t * 3.7 + k) + (Math.random() - 0.5) * 0.1, 0, 1) : 0;
      meters[k] = v > meters[k] ? v : Math.max(v, meters[k] - 1.2 * dt);
      mpk[k] = Math.max(meters[k], mpk[k] - 0.4 * dt);
      if (meters[k] > 0.001 || mpk[k] > 0.001) moving = true;
    }
    drawSpec();
    if ((live || moving) && activeTab === 1) specRaf = requestAnimationFrame(specFrame);
  }
  function drawSpec() {
    const c = $('#spec');
    if (!c.clientWidth) return;
    const dpr = window.devicePixelRatio || 1, w = c.clientWidth, hh = c.clientHeight;
    if (c.width !== Math.round(w * dpr) || c.height !== Math.round(hh * dpr)) { c.width = Math.round(w * dpr); c.height = Math.round(hh * dpr); }
    const g = c.getContext('2d');
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, hh);
    const cs = getComputedStyle(win), acc = cs.getPropertyValue('--accent').trim(), muted = cs.getPropertyValue('--muted').trim();
    const mw = 40, bw = (w - mw - 14) / NB, base = hh - 14;
    const r = Math.min(3, S.radius / 2);
    g.font = '10px "Segoe UI", sans-serif';
    g.fillStyle = muted;
    [[0, '30'], [0.25, '100'], [0.55, '1k'], [0.85, '10k']].forEach(([f, l]) => g.fillText(l, f * NB * bw, hh - 2));
    for (let b = 0; b < NB; b++) {
      const x = b * bw, bh = bars[b] * (base - 4);
      g.fillStyle = acc;
      g.globalAlpha = 0.9;
      roundRect(g, x + 1, base - bh, bw - 2, bh, r);
      g.globalAlpha = 0.75;
      g.fillStyle = muted;
      g.fillRect(x + 1, base - peaks[b] * (base - 4) - 2, bw - 2, 2);
    }
    g.globalAlpha = 1;
    const mx = w - mw + 6;
    for (let k = 0; k < 2; k++) {
      const x = mx + k * 14, bh = meters[k] * (base - 4);
      g.fillStyle = S.theme === 'dark' ? 'rgb(255 255 255/.06)' : 'rgb(0 0 0/.06)';
      roundRect(g, x, 4, 9, base - 4, r);
      g.fillStyle = acc;
      roundRect(g, x, base - bh, 9, bh, r);
      g.fillStyle = muted;
      g.fillRect(x, base - mpk[k] * (base - 4) - 2, 9, 2);
      g.fillText(k ? 'R' : 'L', x + 1, hh - 2);
    }
  }
  function roundRect(g, x, y, w, hh, r) {
    if (hh <= 0.5) return;
    r = Math.min(r, w / 2, hh / 2);
    g.beginPath();
    g.moveTo(x + r, y); g.arcTo(x + w, y, x + w, y + hh, r); g.arcTo(x + w, y + hh, x, y + hh, 0);
    g.arcTo(x, y + hh, x, y, 0); g.arcTo(x, y, x + w, y, r); g.closePath(); g.fill();
  }

  // ---- dividers ----
  function dragDivider(el, axis) {
    el.addEventListener('pointerdown', (e) => {
      el.setPointerCapture(e.pointerId);
      el.classList.add('drag');
      const main = $('#main'), cs = getComputedStyle(main);
      const start = axis === 'x' ? parseFloat(cs.getPropertyValue('--leftw')) : parseFloat(cs.getPropertyValue('--tabsh'));
      const p0 = axis === 'x' ? e.clientX : e.clientY;
      const move = (ev) => {
        const d = ((axis === 'x' ? ev.clientX : ev.clientY) - p0) / scale;
        if (axis === 'x') main.style.setProperty('--leftw', clamp(start + d, 170, 440) + 'px');
        else main.style.setProperty('--tabsh', clamp(start - d, 100, 380) + 'px');
        updateSb(); drawWave(); drawSpec();
      };
      const up = () => { el.classList.remove('drag'); el.removeEventListener('pointermove', move); el.removeEventListener('pointerup', up); };
      el.addEventListener('pointermove', move);
      el.addEventListener('pointerup', up);
    });
  }
  dragDivider($('#dv'), 'x');
  dragDivider($('#dh'), 'y');

  // ---- accent ----
  function updateAccent() {
    const dark = S.theme === 'dark', page = hexArr(PAGE[S.theme]);
    let c;
    if (S.accent === 'system') c = dark ? [0x60, 0xcd, 0xff] : [0x00, 0x5f, 0xb8];
    else if (S.accent === 'art') c = arr(album(P.idx).c2);
    else if (S.accent === 'custom') c = hexArr(S.accentc);
    else c = dark ? [0x4f, 0xa3, 0xa5] : [0x2a, 0x7c, 0x7e];
    c = legible(c, page, 3);
    win.style.setProperty('--accent', css(c));
    win.style.setProperty('--onaccent', lum(c) > 0.4 ? '#111' : '#fff');
    const tint = mixc(page, arr(album(P.idx).c1), dark ? 0.3 : 0.1);
    $('#p-np').style.setProperty('--nptint', css(tint));
    drawWave();
    drawSpec();
  }

  // ---- menus ----
  let scale = 1;
  const winRect = () => win.getBoundingClientRect();
  function rectIn(el) {
    const w = winRect(), r = el.getBoundingClientRect();
    return { x: (r.left - w.left) / scale, y: (r.top - w.top) / scale, w: r.width / scale, h: r.height / scale,
      get right() { return this.x + this.w; }, get bottom() { return this.y + this.h; } };
  }
  function pointIn(e) { const w = winRect(); return { x: (e.clientX - w.left) / scale, y: (e.clientY - w.top) / scale }; }

  const ck = (label, on, act, more) => Object.assign({ l: label, ck: !!on, act }, more || {});
  function barItems(i) {
    const off = (l, more) => Object.assign({ l, dis: true }, more || {});
    switch (i) {
      case 0: return [off('Open...'), off('Add files...'), off('Add folder...'), off('Add location...'), { l: 'New playlist', hk: 'Ctrl+N', sep: 1 },
        { l: 'Load playlist...' }, { l: 'Save playlist...' }, { l: 'Preferences', hk: 'Ctrl+P', sep: 1 }, { l: 'Exit', sep: 1 }];
      case 1: return [off('Undo', { hk: 'Ctrl+Z' }), off('Redo', { hk: 'Ctrl+Y' }), { l: 'Clear', sep: 1 },
        { l: 'Select all', hk: 'Ctrl+A', act: () => { PL.forEach((_, k) => selected.add(k)); updateRows(); } },
        { l: 'Sort', sep: 1, sub: [{ l: 'Sort by artist' }, { l: 'Sort by album' }, { l: 'Sort by track number' }, { l: 'Randomize' }, { l: 'Reverse' }] },
        { l: 'Remove duplicates' }, { l: 'Search', hk: 'Ctrl+F' }];
      case 2: return [ck('Edit layout', false), { l: 'Playlist view', sep: 1, sub: [ck("mdplay's rows", true), ck('Sections, columns, sideways scroll', false)] },
        { l: 'Visualisations', sub: [ck('Spectrum in meter zones', false)] },
        ck('Accent from album art', S.accent === 'art', () => { S.accent = S.accent === 'art' ? 'teal' : 'art'; apply(); }),
        off('Console', { sep: 1 })];
      case 3: return [{ l: 'Stop', dis: !P.playing, act: stop }, { l: P.paused ? 'Resume' : 'Pause', dis: !P.playing, act: pause },
        { l: 'Play', act: () => play(focusIdx) }, { l: 'Previous', act: () => next(-1) }, { l: 'Next', act: () => next(1) },
        { l: 'Random', act: () => play(Math.floor(Math.random() * PL.length)) },
        { l: 'Order', sep: 1, sub: ORDERS.map((o, k) => ck(o, k === P.order, () => { P.order = k; refreshTransport(); })) },
        ck('Stop after current', P.stopAfter, () => { P.stopAfter = !P.stopAfter; }, { sep: 1 }), ck('Playback follows cursor', false), ck('Cursor follows playback', true)];
      case 4: return [{ l: 'Album List' }, { l: 'Search' }, { l: 'Configure', sep: 1 }];
      default: return [{ l: 'Contents' }, { l: 'Components' }, { l: 'About mdplay (mockup)', sep: 1 }];
    }
  }
  const orderItems = () => ORDERS.map((o, k) => ck(o, k === P.order, () => { P.order = k; refreshTransport(); }));
  const mainItems = () => [ck('Edit layout', false), { l: 'Preferences...' }, { l: 'Switch to Default UI...' }, { l: 'Exit', sep: 1, ic: I.power }];
  const ctxItems = () => [{ l: 'Play', act: () => play(Math.min(...selected)) }, { l: 'Remove', hk: 'Del', sep: 1 }, { l: 'Crop' },
    { l: 'Sort', sub: [{ l: 'Sort by artist' }, { l: 'Sort by album' }, { l: 'Sort by track number' }, { l: 'Sort by title' }, { l: 'Randomize' }, { l: 'Reverse' }] },
    { l: 'Edit other', sub: [{ l: 'Cut', hk: 'Ctrl+X' }, { l: 'Copy', hk: 'Ctrl+C' }, { l: 'Paste', hk: 'Ctrl+V', dis: true }] },
    { l: 'Add to playback queue', sep: 1 },
    { l: 'Convert', sub: [{ l: 'Quick convert' }, { l: 'Convert...' }] },
    { l: 'File operations', sub: [{ l: 'Copy to...' }, { l: 'Move to...' }, { l: 'Rename to...' }] },
    { l: 'Utilities', sub: [{ l: 'ReplayGain', sub: [{ l: 'Scan per-file track gain' }, { l: 'Scan selection as albums (by tags)' }, { l: 'Remove ReplayGain info from files' }] }, { l: 'Reload info' }, { l: 'Optimize file layout' }] },
    { l: 'Open containing folder' }, { l: 'Properties', hk: 'Alt+Enter', sep: 1 }];

  // The open menu: what opened it, and its levels (the root first).
  let M = null;
  const gapPx = () => (S.radius > 0 ? 2 : 0);
  function buildLevel(items) {
    const m = h('div', 'menu');
    m.tabIndex = -1;
    const lead = items.some((it) => 'ck' in it || it.ic);
    if (!lead) m.classList.add('nolead');
    const rows = [];
    items.forEach((it, i) => {
      if (it.sep && i > 0) m.append(h('div', 'msep'));
      const r = h('div', 'mi' + (it.dis ? ' dis' : ''),
        `<span class="ck">${it.ck ? I.check : it.ic || ''}</span><span class="lb">${esc(it.l)}</span>${it.hk ? `<span class="hk">${esc(it.hk)}</span>` : ''}${it.sub ? `<span class="ar">${I.right}</span>` : ''}`);
      r.dataset.i = i;
      m.append(r);
      rows.push(r);
    });
    return { el: m, items, rows, hot: -1, sub: -1 };
  }
  function measure(lv) {
    lv.el.style.visibility = 'hidden';
    lv.el.style.left = '0px';
    lv.el.style.top = '0px';
    layer.append(lv.el);
    const w = lv.el.offsetWidth, hh = lv.el.offsetHeight;
    lv.el.style.visibility = '';
    return [w, hh];
  }
  function enter(el, cls) {
    if (!K()) return;
    el.classList.add(cls);
    void el.offsetWidth;
    requestAnimationFrame(() => requestAnimationFrame(() => {
      el.classList.remove(cls);
      if (cls === 'from-unfold') el.classList.add('unfolded');
    }));
  }
  function openMenu(kind, items, o) {
    closeAll(o.instant ? true : false);
    const lv = buildLevel(items);
    const [w, hh] = measure(lv);
    let x, y, flipped = false, join = null;
    if (o.point) {
      x = o.point.x; y = o.point.y;
      if (x + w > W - 4) x = Math.max(4, x - w);
      if (y + hh > H - 4) { y = Math.max(4, y - hh); flipped = true; }
    } else {
      const a = o.anchor;
      x = o.right ? a.right - w : a.x;
      const flush = S.join === 'on' || kind === 'bar';
      y = flush ? a.bottom : a.bottom + 4;
      if (y + hh > H - 4) { if (a.y - hh >= 4) { y = a.y - hh; flipped = true; } else y = Math.max(4, H - 4 - hh); }
      x = clamp(x, 4, W - 4 - w);
      if (S.join === 'on' && !flipped && a.x >= x - 0.5 && a.right <= x + w + 0.5 && Math.abs(y - a.bottom) < 0.5) join = a;
    }
    lv.el.style.left = x + 'px';
    lv.el.style.top = y + 'px';
    M = { kind, levels: [lv], focus: 0, ctrl: o.ctrl || null, bar: o.bar, tab: null, shadow: null, fil: [], timer: 0 };
    if (o.ctrl) o.ctrl.classList.add('open');
    if (join) {
      if (Math.abs(join.x - x) < 0.5) lv.el.classList.add('join-l');
      if (Math.abs(join.right - (x + w)) < 0.5) lv.el.classList.add('join-r');
      const place = (e) => Object.assign(e.style, { left: join.x + 'px', top: join.y + 'px', width: join.w + 'px', height: join.h + 'px' });
      M.shadow = h('div', 'jshadow'); place(M.shadow);
      M.tab = h('div', 'jtab', o.tabHtml || ''); place(M.tab);
      M.tab.addEventListener('pointerdown', (e) => { e.stopPropagation(); closeAll(); });
      if (kind === 'bar') M.tab.addEventListener('pointerenter', () => {});
      layer.append(M.shadow, M.tab);
      const f = Math.min(8, S.radius);
      if (f > 0 && S.menumat === 'solid') {
        const fil = (side) => {
          const e = h('div', 'jfil ' + side);
          Object.assign(e.style, { left: (side === 'l' ? join.x - f : join.right) + 'px', top: join.bottom - f + 'px',
            width: f + 'px', height: f + 1 + 'px' });
          e.style.setProperty('--f', f + 'px');
          layer.append(e);
          M.fil.push(e);
        };
        if (!lv.el.classList.contains('join-l')) fil('l');
        if (!lv.el.classList.contains('join-r')) fil('r');
      }
    }
    wireLevel(lv, 0);
    if (!o.instant) enter(lv.el, join && S.entrance === 'unfold' ? 'from-unfold' : flipped ? 'from-up' : S.entrance === 'unfold' && !o.point ? 'from-unfold' : 'from-drop');
    if (o.keyboard) step(0, 1);
    return M;
  }
  function wireLevel(lv, k) {
    lv.rows.forEach((r, i) => {
      r.addEventListener('pointerenter', () => pointerRow(k, i));
      r.addEventListener('click', () => activate(k, i));
    });
    lv.el.addEventListener('pointerleave', () => {
      if (!M || M.levels[k] !== lv) return;
      if (lv.sub < 0) setHot(k, -1);
      clearTimeout(M.timer);
    });
    lv.el.addEventListener('contextmenu', (e) => e.preventDefault());
  }
  function setHot(k, i) {
    const lv = M.levels[k];
    lv.hot = i;
    lv.rows.forEach((r, j) => r.classList.toggle('hot', j === i || j === lv.sub));
  }
  function pointerRow(k, i) {
    if (!M) return;
    M.focus = k;
    const lv = M.levels[k], it = lv.items[i];
    clearTimeout(M.timer);
    for (let j = 0; j < k; j++) setHot(j, M.levels[j].sub);
    if (it.dis) { setHot(k, -1); return; }
    setHot(k, i);
    if (lv.sub === i) { closeAfter(k + 1); return; }
    const d = S.subdelay;
    const go = () => { if (!M || M.levels[k] !== lv) return; if (it.sub) openSub(k, i); else closeAfter(k); };
    if (it.sub || lv.sub >= 0) { if (d <= 0) go(); else M.timer = setTimeout(go, d); }
  }
  function closeAfter(k) {
    // keep levels 0..k-1 ... and level k's own submenu goes
    while (M.levels.length > k + 1) M.levels.pop().el.remove();
    if (M.levels[k]) { M.levels[k].sub = -1; setHot(k, M.levels[k].hot); }
    M.focus = Math.min(M.focus, M.levels.length - 1);
  }
  function openSub(k, i, keyboard) {
    closeAfter(k);
    const parent = M.levels[k], it = parent.items[i];
    const lv = buildLevel(it.sub);
    const [w, hh] = measure(lv);
    const px = parseFloat(parent.el.style.left), py = parseFloat(parent.el.style.top), pw = parent.el.offsetWidth;
    const rowY = py + 1 + parent.rows[i].offsetTop;
    const pad = parseFloat(getComputedStyle(lv.el).paddingTop);
    let x = px + pw + gapPx(), left = parent.leftward || false;
    if (left || x + w > W - 4) { x = px - gapPx() - w; left = true; if (x < 4) { x = px + pw + gapPx(); left = false; } }
    const y = clamp(rowY - 1 - pad, 4, H - 4 - hh);
    lv.leftward = left;
    lv.el.style.left = x + 'px';
    lv.el.style.top = y + 'px';
    parent.sub = i;
    setHot(k, i);
    M.levels.push(lv);
    wireLevel(lv, k + 1);
    if (left) lv.el.classList.add('leftward');
    enter(lv.el, 'from-side');
    if (keyboard) { M.focus = k + 1; step(k + 1, 1); }
  }
  function activate(k, i) {
    if (!M) return;
    const it = M.levels[k].items[i];
    if (it.dis) return;
    if (it.sub) { if (M.levels[k].sub !== i) openSub(k, i, true); else { M.focus = k + 1; if (M.levels[k + 1].hot < 0) step(k + 1, 1); } return; }
    closeAll();
    if (it.act) it.act();
  }
  function step(k, d) {
    const lv = M.levels[k], n = lv.items.length;
    let i = lv.hot;
    for (let s = 0; s < n; s++) {
      i = i < 0 ? (d > 0 ? 0 : n - 1) : (i + d + n) % n;
      if (!lv.items[i].dis) break;
    }
    closeAfter(k);
    setHot(k, i);
    lv.rows[i].scrollIntoView({ block: 'nearest' });
  }
  function closeAll(instant) {
    if (!M) return;
    const m = M;
    M = null;
    clearTimeout(m.timer);
    if (m.ctrl) m.ctrl.classList.remove('open');
    $$('.mt', titles).forEach((t) => t.classList.remove('hot'));
    const gone = [...m.levels.map((l) => l.el), m.tab, m.shadow, ...m.fil].filter(Boolean);
    if (instant || !K()) { gone.forEach((e) => e.remove()); }
    else {
      m.levels.slice(1).forEach((l) => l.el.remove());
      [m.levels[0].el, m.tab, m.shadow, ...m.fil].filter(Boolean).forEach((e) => { e.classList.add('leaving'); after(167, () => e.remove()); });
    }
    if (S.menubar === 'alt' && m.kind === 'bar') showAltBar(false);
  }

  // what opens them
  function openBar(i, o = {}) {
    if (S.menubar === 'alt') showAltBar(true);
    const t = $$('.mt', titles)[i];
    const tabHtml = `<span style="font-size:12.5px">${TITLES[i]}</span>`;
    openMenu('bar', barItems(i), Object.assign({ anchor: rectIn(t), ctrl: t, bar: i, tabHtml }, o));
    t.classList.add('hot');
  }
  titles.addEventListener('pointerdown', (e) => {
    const t = e.target.closest('.mt');
    if (!t) return;
    e.stopPropagation();
    const i = +t.dataset.i;
    if (M && M.kind === 'bar' && M.bar === i) closeAll(); else openBar(i, { instant: !!(M && M.kind === 'bar') });
  });
  titles.addEventListener('pointerover', (e) => {
    const t = e.target.closest('.mt');
    if (!t || !M || M.kind !== 'bar') return;
    const i = +t.dataset.i;
    if (M.bar !== i) openBar(i, { instant: true });
  });
  const order = $('#order'), bmenu = $('#b-menu');
  order.addEventListener('pointerdown', (e) => {
    e.stopPropagation();
    if (M && M.kind === 'order') { closeAll(); return; }
    openMenu('order', orderItems(), { anchor: rectIn(order), ctrl: order,
      tabHtml: `<div class="field open"><span class="lbl">${esc(ORDERS[P.order])}</span>${I.down}</div>` });
  });
  bmenu.addEventListener('pointerdown', (e) => {
    e.stopPropagation();
    if (M && M.kind === 'main') { closeAll(); return; }
    openMenu('main', mainItems(), { anchor: rectIn(bmenu), right: true, ctrl: bmenu, tabHtml: I.ham });
  });
  document.addEventListener('pointerdown', (e) => {
    if (!M) { if (S.menubar === 'alt' && altShown && !e.target.closest('.mbrow')) showAltBar(false); return; }
    if (e.target.closest('.menu') || e.target.closest('.jtab')) return;
    closeAll();
  }, true);
  window.addEventListener('blur', () => closeAll());

  let altAlone = false;
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Alt') { altAlone = true; e.preventDefault(); return; }
    altAlone = false;
    if (e.key === 'F10') { e.preventDefault(); if (M) closeAll(); else openBar(0, { keyboard: true }); return; }
    if (!M) return;
    const k = M.focus, lv = M.levels[k];
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); step(k, e.key === 'ArrowDown' ? 1 : -1); }
    else if (e.key === 'ArrowRight') {
      e.preventDefault();
      const it = lv.items[lv.hot];
      if (it && it.sub && !it.dis) openSub(k, lv.hot, true);
      else if (M.kind === 'bar') openBar((M.bar + 1) % TITLES.length, { instant: true, keyboard: true });
    } else if (e.key === 'ArrowLeft') {
      e.preventDefault();
      if (k > 0) { closeAfter(k - 1); M.focus = k - 1; }
      else if (M.kind === 'bar') openBar((M.bar + TITLES.length - 1) % TITLES.length, { instant: true, keyboard: true });
    } else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); if (lv.hot >= 0) activate(k, lv.hot); }
    else if (e.key === 'Escape') { e.preventDefault(); if (M.levels.length > 1) { closeAfter(M.levels.length - 2); M.focus = M.levels.length - 1; } else closeAll(); }
  });
  document.addEventListener('keyup', (e) => {
    if (e.key === 'Alt' && altAlone) {
      altAlone = false;
      if (M) closeAll();
      else if (S.menubar === 'alt') showAltBar(!altShown);
    }
  });

  // ---- fit the window to the stage ----
  function fit() {
    const r = stage.getBoundingClientRect();
    scale = Math.min(1, (r.width - 32) / W, (r.height - 32) / H);
    scaler.style.transform = `translate(-50%,-50%) scale(${scale})`;
  }
  window.addEventListener('resize', () => { closeAll(true); fit(); });
  // For looking at it 1:1 from a console: __at(x, y) puts the window's (x, y) at the page's corner.
  window.__at = (x, y, z = 1) => {
    closeAll(true);
    scale = z;
    Object.assign(scaler.style, { left: '0', top: '0', transformOrigin: '0 0', transform: `scale(${z}) translate(${-x}px, ${-y}px)` });
  };
  window.__set = (o) => { Object.assign(S, o); apply(); return S; };

  // ---- apply the settings ----
  function apply() {
    const k = K();
    Object.assign(win.dataset, { theme: S.theme, backdrop: S.backdrop, reach: S.reach, menumat: S.menumat, depth: S.depth,
      rows: S.rows, scroll: S.scroll, titlebar: S.titlebar, seek: S.seek, menubar: S.menubar });
    document.body.dataset.dark = S.theme === 'dark' ? '1' : '0';
    document.body.dataset.wall = S.wall;
    const st = win.style;
    st.setProperty('--r', S.radius + 'px');
    st.setProperty('--sh', S.shadow / 100);
    st.setProperty('--mrow', S.mrow + 'px');
    st.setProperty('--minset', S.radius > 0 ? '4px' : '0px');
    st.setProperty('--mrr', Math.max(0, S.radius - 2) + 'px');
    [['--t-fade', 83], ['--t-fast', 167], ['--t-normal', 250], ['--t-slow', 333]].forEach(([n, ms]) => st.setProperty(n, ms * k + 'ms'));
    if (S.menubar !== 'alt') altShown = false;
    placeChrome();
    updateAccent();
    refreshTransport();
    save();
    panelState();
    requestAnimationFrame(() => { placeInd(); seekSegs(); updateSb(); drawWave(); drawSpec(); });
  }

  // ---- the tweaks panel ----
  const PANEL = [
    ['Colour'],
    { k: 'theme', label: 'Theme', opts: [['dark', 'Dark'], ['light', 'Light'], ['warm', 'Warm'], ['cool', 'Cool']] },
    { k: 'accent', label: 'Accent', opts: [['teal', 'Teal'], ['system', 'System'], ['art', 'Album art'], ['custom', 'Custom']], note: 'Every accent is made readable on the page (3:1) before it is used.' },
    { k: 'accentc', label: 'Custom accent', color: true, show: () => S.accent === 'custom' },
    ['Material'],
    { k: 'backdrop', label: 'Backdrop behind the bars', opts: [['off', 'Off'], ['mica', 'Mica'], ['acrylic', 'Acrylic']], note: 'DWM draws it behind the window (Windows 11 22H2 and later; the shared frost module keys mdplay’s bars over it). Wine and older Windows: shown as Off.' },
    { k: 'reach', label: 'Backdrop reaches', opts: [['chrome', 'Bars'], ['side', 'Bars + art pane']], show: () => S.backdrop !== 'off' },
    { k: 'menumat', label: 'Menus', opts: [['solid', 'Solid'], ['acrylic', 'Acrylic']], note: 'Acrylic menus are new work: mdplay paints its menus into its own picture, so DWM cannot reach them; mdplay would blur its own pixels under each menu once as it opens.', warn: true },
    { k: 'wall', label: 'Desktop behind the window', opts: [['bloom', 'Bloom'], ['sunset', 'Sunset'], ['plain', 'Plain']], note: 'Only here to judge Mica and Acrylic.' },
    ['Shape and depth'],
    { k: 'radius', label: 'Corners', range: [0, 10, 1], unit: ' px' },
    { k: 'shadow', label: 'Shadows', range: [0, 100, 5], unit: '%', note: '100% is the Rust mockup’s raised style; 50% is half of it.' },
    { k: 'depth', label: 'Depth', opts: [['tones-shadows', 'Tones + shadows'], ['tones', 'Tones'], ['cards', 'Cards']], note: 'No gradients on the chrome: flat tones, and one smooth shadow where the bars meet the panes.' },
    { k: 'join', label: 'Menus and their control', opts: [['on', 'Joined'], ['off', 'Apart']] },
    { k: 'mrow', label: 'Menu row height', range: [24, 34, 1], unit: ' px' },
    ['Motion'],
    { k: 'motion', label: 'Speed', opts: [['off', 'Off'], ['snappy', 'Snappy'], ['fluent', 'Fluent'], ['soft', 'Soft']], note: 'Fluent is the shared toolkit’s own: 83 ms fades, 167 ms changes, 250 ms pages. Everything stops when nothing moves.' },
    { k: 'entrance', label: 'Menus enter', opts: [['unfold', 'Unfold'], ['drop', 'Fade + drop']] },
    { k: 'subdelay', label: 'Submenu delay', range: [0, 600, 50], unit: ' ms', note: 'Windows uses 400 ms.' },
    ['Layout'],
    { k: 'titlebar', label: 'Title bar', opts: [['windows', 'Windows'], ['custom', 'Drawn by mdplay']], note: 'Drawn by mdplay: the shim must hit-test the caption, keep snap layouts, and it needs checking on Wine.', warn: true },
    { k: 'menubar', label: 'Menu bar', opts: [['row', 'Own row'], ['toolbar', 'In toolbar'], ['alt', 'Hidden (Alt)']] },
    { k: 'seek', label: 'Seek bar', opts: [['row', 'Own row'], ['toolbar', 'In toolbar'], ['np', 'Row + now playing']] },
    { k: 'transport', label: 'Transport', opts: [['mdplay', 'Play + Pause'], ['toggle', 'One Play/Pause']] },
    { k: 'rows', label: 'Playlist rows', opts: [['tint', 'Tint'], ['bar', 'Tint + bar'], ['rounded', 'Rounded']] },
    { k: 'scroll', label: 'Scrollbars', opts: [['thin', 'Thin, grow'], ['full', 'Full']] },
  ];
  function buildPanel() {
    tw.append(h('h1', null, 'mdplay: the look'),
      h('div', 'sub', 'Every open choice, to compare by eye. Try: the menu bar and the order field, a right click on the playlist, the knob (drag or wheel), the seek bar, a group’s chevron, the tabs, the dividers, Alt and F10. Choices are kept in this browser; Copy choices gives them to paste back.'));
    PANEL.forEach((o) => {
      if (Array.isArray(o)) { tw.append(h('h2', null, o[0])); return; }
      const box = h('div', 'opt');
      box.append(h('label', null, `${o.label}${o.range ? ' <b></b>' : ''}`));
      if (o.opts) {
        const sg = h('div', 'seg2');
        o.opts.forEach(([v, t]) => { const b = h('button', null, t); b.dataset.v = v; b.onclick = () => { S[o.k] = v; apply(); }; sg.append(b); });
        box.append(sg);
      } else if (o.range) {
        const inp = h('input');
        inp.type = 'range'; [inp.min, inp.max, inp.step] = o.range; inp.value = S[o.k];
        inp.oninput = () => { S[o.k] = +inp.value; apply(); };
        box.append(inp);
      } else if (o.color) {
        const inp = h('input');
        inp.type = 'color'; inp.value = S[o.k];
        inp.oninput = () => { S[o.k] = inp.value; apply(); };
        box.append(inp);
      }
      if (o.note) box.append(h('div', 'note' + (o.warn ? ' warn' : ''), o.note));
      o.box = box;
      tw.append(box);
    });
    const btns = h('div', 'row2');
    const copy = h('button', null, 'Copy choices'), reset = h('button', null, 'Reset');
    const out = h('textarea');
    out.id = 'twout';
    out.readOnly = true;
    copy.onclick = () => {
      out.value = JSON.stringify(S, null, 1);
      out.style.display = 'block';
      out.select();
      try { navigator.clipboard.writeText(out.value); } catch (e) { /* select is enough */ }
    };
    reset.onclick = () => { Object.assign(S, DEF); apply(); };
    btns.append(copy, reset);
    tw.append(btns, out);
  }
  function panelState() {
    PANEL.forEach((o) => {
      if (!o.box) return;
      o.box.style.display = o.show && !o.show() ? 'none' : '';
      $$('.seg2 button', o.box).forEach((b) => b.classList.toggle('on', b.dataset.v === String(S[o.k])));
      const inp = $('input', o.box);
      if (inp && document.activeElement !== inp) inp.value = S[o.k];
      const b = $('label b', o.box);
      if (b) b.textContent = S[o.k] + (o.unit || '');
    });
  }
  $('#twtoggle').onclick = () => { tw.classList.toggle('collapsed'); fit(); };

  // ---- start ----
  buildPanel();
  renderPlaylist();
  setVol(P.vol, false);
  fit();
  apply();
  nowPlayingChanged();
  setTab(0);
  requestAnimationFrame(() => {
    const r = $('.row.playing', scroller);
    if (r) scroller.scrollTop = Math.max(0, r.offsetTop - 120);
    updateSb();
  });
})();
