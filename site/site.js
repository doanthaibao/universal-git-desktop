// The page works without this script; it only adds the hero's little tour,
// the reveal on scroll, the rail's "you are here", and the download link
// straight to the latest disk image.
(() => {
  const still = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  // The hero's tour: a spotlight walks the screenshot, as the app's own
  // guided tour does. Positions are fractions of the screenshot.
  const stops = [
    { x: .405, y: .162, w: .066, h: .030, title: 'Stage just part of a file', body: 'Every block of changes has its own Stage hunk button — or press s.' },
    { x: .196, y: .946, w: .083, h: .040, title: 'Let the agent write it', body: 'Write with AI drafts the commit message from what is staged. You read it and commit.' },
    { x: .718, y: .088, w: .282, h: .912, title: 'Ask while the diff stays in view', body: 'The chat docks beside your changes. The agent asks before it runs or changes anything.' },
  ];
  const show = document.querySelector('[data-tour]');
  if (show) {
    const win = show.querySelector('.window');
    const spot = show.querySelector('.spot');
    const card = show.querySelector('.callout');
    let at = 0, timer = 0;
    const place = () => {
      const stop = stops[at];
      const W = win.offsetWidth, H = win.offsetHeight;
      const x = stop.x * W, y = stop.y * H, w = stop.w * W, h = stop.h * H;
      Object.assign(spot.style, { left: x + 'px', top: y + 'px', width: w + 'px', height: h + 'px' });
      card.querySelector('.callout-count').textContent = `${at + 1} of ${stops.length}`;
      card.querySelector('.callout-title').textContent = stop.title;
      card.querySelector('.callout-body').textContent = stop.body;
      card.classList.remove('swap'); void card.offsetWidth; card.classList.add('swap');
      const cw = card.offsetWidth, ch = card.offsetHeight, gap = 14;
      let cx, cy;
      if (x + w + gap + cw <= W) { cx = x + w + gap; cy = y; }
      else if (x - gap - cw >= 0) { cx = x - gap - cw; cy = y + h / 2 - ch / 2; }
      else { cx = x; cy = y - gap - ch; }
      cx = Math.max(8, Math.min(cx, W - cw - 8));
      cy = Math.max(8, Math.min(cy, H - ch - 8));
      Object.assign(card.style, { left: cx + 'px', top: cy + 'px' });
    };
    const next = () => { at = (at + 1) % stops.length; place(); };
    const play = () => { if (!still) { clearInterval(timer); timer = setInterval(next, 4200); } };
    show.classList.add('live');
    place();
    play();
    show.addEventListener('mouseenter', () => clearInterval(timer));
    show.addEventListener('mouseleave', play);
    window.addEventListener('resize', place);
  }

  // Sections slide in as they come into view.
  if (!still && 'IntersectionObserver' in window) {
    const seen = new IntersectionObserver((entries) => {
      for (const e of entries) if (e.isIntersecting) { e.target.classList.add('seen'); seen.unobserve(e.target); }
    }, { rootMargin: '0px 0px -10% 0px' });
    document.querySelectorAll('.feature, .keys, .trust, .faq, .support, .download').forEach((el) => {
      el.classList.add('reveal'); seen.observe(el);
    });
  }

  // The rail marks the section on screen, as the app's rail marks the screen.
  const items = [...document.querySelectorAll('.rail-item[href^="#"]')];
  if (items.length && 'IntersectionObserver' in window) {
    const spy = new IntersectionObserver((entries) => {
      for (const e of entries) {
        if (!e.isIntersecting) continue;
        items.forEach((a) => a.classList.toggle('here', a.getAttribute('href') === '#' + e.target.id));
      }
    }, { rootMargin: '-45% 0px -50% 0px' });
    items.forEach((a) => { const s = document.querySelector(a.getAttribute('href')); if (s) spy.observe(s); });
  }

  // The guide's chapter list marks the chapter being read.
  const chapters = [...document.querySelectorAll('.guide-nav a')];
  if (chapters.length && 'IntersectionObserver' in window) {
    const reading = new IntersectionObserver((entries) => {
      for (const e of entries) {
        if (e.isIntersecting) chapters.forEach((a) => a.classList.toggle('here', a.getAttribute('href') === '#' + e.target.id));
      }
    }, { rootMargin: '-10% 0px -80% 0px' });
    document.querySelectorAll('.guide-body h2[id]').forEach((h) => reading.observe(h));
  }

  // Download buttons go straight to each system's installer when GitHub
  // says which they are; otherwise they stay on the releases page. The
  // visitor's own system gets the primary button.
  const win = /Win/i.test(navigator.userAgent);
  const linux = !win && /Linux/i.test(navigator.userAgent) && !/Android/i.test(navigator.userAgent);
  const mine = win ? 'win' : linux ? 'linux' : 'mac';
  document.querySelectorAll(`[data-download-${mine}]`).forEach((a) => {
    a.classList.add('primary');
    a.parentElement?.prepend(a);
  });
  ['win', 'mac', 'linux'].filter((s) => s !== mine).forEach((s) => {
    document.querySelectorAll(`[data-download-${s}]`).forEach((a) => a.classList.remove('primary'));
  });
  const apply = (release) => {
    const pick = (suffix) => release.assets?.find((a) => a.name.endsWith(suffix));
    const setup = pick('-setup.exe'), dmg = pick('.dmg'), appimage = pick('.AppImage');
    if (setup) document.querySelectorAll('[data-download-win]').forEach((a) => { a.href = setup.browser_download_url; });
    if (dmg) document.querySelectorAll('[data-download-mac]').forEach((a) => { a.href = dmg.browser_download_url; });
    if (appimage) document.querySelectorAll('[data-download-linux]').forEach((a) => { a.href = appimage.browser_download_url; });
    const asset = { win: setup, mac: dmg, linux: appimage }[mine] || dmg || setup || appimage;
    if (asset) document.querySelectorAll('[data-download]').forEach((a) => { a.href = asset.browser_download_url; });
    if (release.tag_name) document.querySelectorAll('[data-version]').forEach((el) => { el.textContent = 'Version ' + release.tag_name.replace(/^v/, ''); });
  };
  try {
    const cached = sessionStorage.getItem('latest-release');
    if (cached) { apply(JSON.parse(cached)); return; }
  } catch (_) { /* storage may be off */ }
  fetch('https://api.github.com/repos/doanthaibao/universal-git-desktop/releases/latest')
    .then((r) => (r.ok ? r.json() : Promise.reject()))
    .then((release) => {
      const slim = { tag_name: release.tag_name, assets: release.assets.map((a) => ({ name: a.name, browser_download_url: a.browser_download_url })) };
      try { sessionStorage.setItem('latest-release', JSON.stringify(slim)); } catch (_) { /* fine */ }
      apply(slim);
    })
    .catch(() => {});
})();
