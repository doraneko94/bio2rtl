(() => {
  const one = (q, root = document) => root.querySelector(q);
  const all = (q, root = document) => Array.from(root.querySelectorAll(q));
  const nav = all('nav a');

  function current() {
    const offset = innerWidth <= 800 ? 66 : 35;
    const link = nav.filter(a => one(a.hash).getBoundingClientRect().top <= offset).pop() || nav[0];
    for (const a of nav) {
      if (a === link) a.setAttribute('aria-current', 'location');
      else a.removeAttribute('aria-current')
    }
  }
  addEventListener('scroll', current, {
    passive: true
  });
  current();
  for (const link of all('a.product')) link.addEventListener('click', () => {
    one(link.hash).open = true
  });
  const vp = one('.viewport'),
    svg = one('svg', vp);
  let scale = 1,
    drag = null;

  function zoom(factor) {
    const original = svg.getBoundingClientRect(),
      left = vp.scrollLeft + vp.clientWidth / 2,
      top = vp.scrollTop + vp.clientHeight / 2;
    scale = Math.max(.5, Math.min(5, scale * factor));
    vp.classList.remove('zoomed');
    svg.style.width = '';
    svg.style.height = '';
    const fit = svg.getBoundingClientRect();
    if (scale !== 1) {
      vp.classList.add('zoomed');
      svg.style.width = fit.width * scale + 'px';
      svg.style.height = fit.height * scale + 'px';
      vp.scrollLeft = left * fit.width * scale / original.width - vp.clientWidth / 2;
      vp.scrollTop = top * fit.height * scale / original.height - vp.clientHeight / 2;
    } else {
      vp.scrollTo(0, 0)
    }
  }
  one('#larger').onclick = () => zoom(1.3);
  one('#smaller').onclick = () => zoom(1 / 1.3);
  one('#fit').onclick = () => {
    svg.classList.add('fitted');
    scale = 1;
    zoom(1)
  };
  vp.onpointerdown = e => {
    if (e.pointerType === 'mouse' && e.button === 0) drag = [e.clientX, e.clientY, vp.scrollLeft, vp.scrollTop]
  };
  let moved = false;
  vp.addEventListener('pointerdown', () => {
    moved = false
  });
  vp.onpointermove = e => {
    if (drag && e.buttons === 1) {
      const dx = drag[0] - e.clientX,
        dy = drag[1] - e.clientY;
      if (Math.abs(dx) + Math.abs(dy) > 3) {
        moved = true;
        vp.setPointerCapture(e.pointerId);
        vp.scrollTo(drag[2] + dx, drag[3] + dy)
      }
    }
  };
  vp.onpointerup = vp.onpointercancel = () => {
    drag = null
  };

  function select(id, fromDiagram) {
    const row = document.getElementById('feature-' + id);
    if (!row) return;
    for (const e of all('[data-features]', vp)) e.classList.toggle('active', e.dataset.features.split(' ').includes(id));
    for (const e of all('tr[data-select]')) e.classList.toggle('active', e.dataset.select === id);
    if (fromDiagram) row.scrollIntoView({
      block: 'nearest'
    });
  }
  for (const e of all('tr[data-select]')) e.onclick = () => select(e.dataset.select, false);
  for (const e of all('g[data-features]', vp)) {
    const activate = () => select(e.dataset.features.split(' ')[0], true);
    e.onclick = () => {
      if (!moved) activate()
    };
    e.onkeydown = ev => {
      if (ev.key === 'Enter' || ev.key === ' ') {
        ev.preventDefault();
        activate()
      }
    };
  }
  const input = one('#rate-input'),
    unit = one('#rate-unit'),
    note = one('#rate-note'),
    original = note.textContent;
  const candidates = all('.mcu-row').map(row => ({
    row,
    sets: JSON.parse(row.dataset.grids)
  }));

  function update() {
    const hz = input.valueAsNumber * Number(unit.value),
      empty = input.value === '' && !input.validity.badInput;
    const valid = !empty && Number.isFinite(hz) && hz > 0;
    const supplied = input.defaultValue !== '' && Number(input.defaultValue) === hz;
    note.textContent = empty ? original : valid ? (supplied ? 'Source timing contract' : 'User assumption') + ' · ' + hz.toLocaleString('en-US', {
      maximumFractionDigits: 8
    }) + ' samples/s.' : 'Enter a positive sampling rate.';
    for (const {
        row,
        sets
      }
      of candidates) {
      let result = '';
      if (valid) {
        const ceiling = Number(row.dataset.ceiling);
        const conservative = Number(row.dataset.conservative);
        if (row.dataset.status === 'INSUFFICIENT') result = 'Insufficient device resources';
        else if (row.dataset.status !== 'CONDITIONAL' || !ceiling) result = 'Timing undetermined';
        else if (hz > ceiling) result = row.dataset.serviceClock && hz > Number(row.dataset.serviceClock) ? 'Insufficient throughput for evaluated clock' : 'Additional verification · above modeled throughput';
        else {
          const exact = sets.some(([clock, div, count, range, limit]) => {
            if (hz > limit || hz > range[1] || hz < clock / (div[1] * count[1])) return false;
            const ticks = clock / hz;
            if (!Number.isSafeInteger(ticks) || ticks * hz !== clock) return false;
            const first = Math.max(div[0], Math.ceil(ticks / count[1])),
              last = Math.min(div[1], Math.floor(ticks / count[0]));
            for (let d = first; d <= last; d++) {
              if (ticks % d === 0) return true
            }
            return false
          });
          result = exact ? 'Within throughput · exact timer setting' : 'Within throughput · exact period unconfirmed';
          if (conservative && hz > conservative && hz <= Number(row.dataset.preferredCeiling)) result += ' · verify register schedule';
        }
      }
      const fraction = Number(row.dataset.fraction) * hz;
      one('.rate-load', row).textContent = valid && row.dataset.fraction ? (100*fraction).toFixed(1) + '% / ' + (100*(1-fraction)).toFixed(1) + '%' : '—';
      const hide = valid && one('#rate-only').checked && !result.startsWith('Within throughput');
      row.hidden = hide;
      one(one('a.product', row).hash).hidden = hide;
      one('.rate-result', row).textContent = result;
    }
  }
  input.addEventListener('input', update);
  unit.onchange = update;
  one('#rate-only').onchange = update;
  one('#rate-reset').onclick = () => {
    input.value = input.defaultValue;
    unit.value = '1';
    one('#rate-only').checked = false;
    update()
  };
  update();
})();