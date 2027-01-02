// The parts of the page that visitors can try: highlighting a paper, walking a citation
// network, screening papers, finding a citation style, and moving an old library.
// Without this file the page shows screenshots and fixed examples in their place.
const $ = (q, el = document) => el.querySelector(q)
const $$ = (q, el = document) => [...el.querySelectorAll(q)]
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches
const lang = document.documentElement.lang
const wait = (ms) => new Promise((done) => setTimeout(done, calm ? 0 : ms))

// Runs once, when a good part of the element is on screen.
const onView = (el, run, part = 0.45) => {
  const seen = new IntersectionObserver(([entry]) => {
    if (entry.isIntersecting) { seen.disconnect(); run() }
  }, { threshold: part })
  seen.observe(el)
}

// Swaps each screenshot for the live version and keeps the screenshot one click away.
function looks() {
  const dialog = $('.look'), img = $('img', dialog)
  for (const box of $$('.try')) {
    const shot = $('img', box.nextElementSibling)
    box.nextElementSibling.hidden = true
    box.hidden = false
    $('.real', box).addEventListener('click', () => {
      img.src = shot.src; img.alt = shot.alt; img.width = shot.width; img.height = shot.height
      dialog.showModal()
    })
  }
  dialog.addEventListener('click', (e) => { if (e.target !== img) dialog.close() })
}

function read(box) {
  const lines = $$('.leaf [role=button]', box), list = $('ol', box), count = $('output', box)
  const draw = () => {
    const on = lines.filter((l) => l.ariaPressed === 'true')
    count.textContent = on.length
    list.replaceChildren(...on.map((l) => {
      const li = document.createElement('li')
      li.style.setProperty('--ink', l.style.getPropertyValue('--ink'))
      li.textContent = l.textContent
      return li
    }))
    $('.empty', box).hidden = on.length > 0
  }
  const mark = (line) => {
    const ink = $('input:checked', box).value
    const same = line.ariaPressed === 'true' && line.style.getPropertyValue('--ink') === ink
    line.ariaPressed = String(!same)
    line.style.setProperty('--ink', ink)
    draw()
  }
  for (const line of lines) {
    line.addEventListener('click', () => mark(line))
    line.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); mark(line) } })
  }
  onView(box, async () => { await wait(350); if (!lines.some((l) => l.ariaPressed === 'true')) mark(lines[0]) })
}

async function network(box) {
  const data = await (await fetch(box.dataset.src)).json()
  const svg = $('svg', box), NS = svg.namespaceURI, { nodes, links } = data
  const make = (name, attrs, parent) => {
    const el = document.createElementNS(NS, name)
    for (const k in attrs) el.setAttribute(k, attrs[k])
    parent.append(el)
    return el
  }
  const small = matchMedia('(max-width: 600px)')
  const words = box.dataset
  let at = 0, show = 0, spots = [], lines = [], dots = []

  const pick = (i) => {
    at = i
    const n = nodes[i], near = new Set([i])
    links.forEach(([a, b], k) => {
      const on = a === i || b === i
      if (on) { near.add(a); near.add(b) }
      lines[k].classList.toggle('on', on)
    })
    dots.forEach((d, k) => { d.classList.toggle('off', !near.has(k)); d.classList.toggle('at', k === i) })
    $('.kind', box).textContent = [words.seed, words.base, words.later][n.k]
    $('.kind', box).dataset.k = n.k
    $('.name', box).textContent = n.t
    $('.by', box).textContent = `${lang === 'id' ? n.a.replace('et al.', 'dkk.') : n.a}, ${n.y}`
    $('.times', box).textContent = words.times.replace('#', n.c.toLocaleString(lang))
  }
  const draw = () => {
    svg.replaceChildren()
    svg.setAttribute('viewBox', small.matches ? '-180 -286 360 572' : '-322 -180 644 360')
    spots = nodes.map((n) => (small.matches ? [n.y2 * 1.14, n.x * 0.88] : [n.x, n.y2]))
    lines = links.map(([a, b]) => make('line', { x1: spots[a][0], y1: spots[a][1], x2: spots[b][0], y2: spots[b][1], pathLength: 1 }, svg))
    dots = nodes.map((n, i) => {
      const c = make('circle', { cx: spots[i][0], cy: spots[i][1], r: n.r, class: `k${n.k}` }, svg)
      c.style.setProperty('--i', i)
      return c
    })
    pick(at)
  }
  const filter = () => {
    show = +$('input:checked', box).value
    svg.dataset.show = show
    if (show && nodes[at].k !== show) pick(nodes.findIndex((n) => n.k === show))
  }
  const near = (e) => {
    const m = svg.getScreenCTM().inverse(), p = new DOMPoint(e.clientX, e.clientY).matrixTransform(m)
    let best = -1, far = 46
    spots.forEach(([x, y], i) => {
      const d = Math.hypot(x - p.x, y - p.y) - nodes[i].r
      if (d < far && (!show || !nodes[i].k || nodes[i].k === show)) { far = d; best = i }
    })
    if (best >= 0 && best !== at) pick(best)
  }
  svg.addEventListener('pointermove', (e) => { if (e.pointerType === 'mouse') near(e) })
  svg.addEventListener('click', near)
  for (const b of $$('[data-step]', box)) {
    b.addEventListener('click', () => {
      let i = at
      do i = (i + +b.dataset.step + nodes.length) % nodes.length
      while (show && nodes[i].k !== show)
      pick(i)
    })
  }
  for (const input of $$('input', box)) input.addEventListener('change', filter)
  small.addEventListener('change', draw)
  draw()
  onView(svg, () => svg.classList.add('grow'), 0.3)
}

function review(box) {
  const rows = $$('li', box), cell = Object.fromEntries($$('[data-n]', box).map((el) => [el.dataset.n, el]))
  const put = (el, n) => {
    if (el.textContent === String(n)) return
    el.textContent = n
    if (!calm) el.animate([{ transform: 'scale(1.5)' }, { transform: 'scale(1)' }], { duration: 350, easing: 'cubic-bezier(.16,1,.3,1)' })
  }
  const count = () => {
    const by = (v) => rows.filter((r) => r.dataset.v === v).length
    const done = by('in') + by('maybe') + by('out')
    put(cell.done, done); put(cell.left, rows.length - done)
    for (const v of ['in', 'maybe', 'out']) put(cell[v], by(v))
  }
  const send = async (button, to) => {
    if (calm) return
    const a = button.getBoundingClientRect(), b = to.parentElement.getBoundingClientRect(), dot = document.createElement('i')
    dot.className = 'token'
    dot.style.cssText = `left:${a.left + a.width / 2}px;top:${a.top + a.height / 2}px;background:${getComputedStyle(to.parentElement).getPropertyValue('--c')}`
    document.body.append(dot)
    const x = b.left + b.width / 2 - a.left - a.width / 2, y = b.top + b.height / 2 - a.top - a.height / 2
    await dot.animate([{ transform: 'none' }, { transform: `translate(${x * 0.5}px,${y * 0.5 - 50}px) scale(1.4)` }, { transform: `translate(${x}px,${y}px) scale(.5)` }], { duration: 520, easing: 'cubic-bezier(.5,0,.3,1)' }).finished.catch(() => {})
    dot.remove()
  }
  const decide = async (row, v) => {
    const same = row.dataset.v === v
    row.dataset.v = same ? '' : v
    for (const b of $$('button', row)) b.ariaPressed = String(!same && b.value === v)
    if (!same) await send($(`[value=${v}]`, row), cell[v])
    count()
  }
  rows.forEach((row) => $$('button', row).forEach((b) => b.addEventListener('click', () => decide(row, b.value))))
  $('.again', box).addEventListener('click', () => {
    for (const row of rows) { row.dataset.v = ''; $$('button', row).forEach((b) => { b.ariaPressed = 'false' }) }
    count()
  })
}

function styles(box) {
  const input = $('input[type=search]', box), list = $('ul', box), sample = $('.sample')
  box.hidden = false
  let all = [], loaded = false
  const load = async () => {
    if (loaded) return
    loaded = true
    all = await (await fetch(box.dataset.src)).json()
    list.replaceChildren(...all.map(([id, name], i) => {
      const li = document.createElement('li'), label = document.createElement('label'), radio = document.createElement('input'), text = document.createElement('span')
      Object.assign(radio, { type: 'radio', name: 'find', value: i, checked: id === box.dataset.first })
      text.textContent = name
      label.append(radio, text); li.append(label)
      return li
    }))
  }
  new IntersectionObserver((e, me) => { if (e[0].isIntersecting) { me.disconnect(); load() } }, { rootMargin: '900px' }).observe(box)
  list.addEventListener('change', (e) => {
    const [id, name, cite, entry] = all[e.target.value], text = $('.entry', sample), old = [...places($('mark', sample)), ...places(text)]
    sample.classList.toggle('code', id.startsWith('latex'))
    $('.which', sample).textContent = name
    $('mark', sample).innerHTML = cite
    $('.gap', sample).textContent = cite.startsWith('<sup>') ? '' : ' '
    text.innerHTML = entry.replaceAll('\n', '<br>') || box.dataset.only
    delete text.dataset.split; delete $('mark', sample).dataset.split
    if (calm) return
    $('mark', sample).animate([{ backgroundSize: '0 100%' }, { backgroundSize: '100% 100%' }], { duration: 450, easing: 'ease-out' })
    travel(old, text)
  })
  const plain = (s) => s.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '')
  input.addEventListener('input', async () => {
    await load()
    const words = plain(input.value).split(/\s+/).filter(Boolean)
    let n = 0
    ;[...list.children].forEach((li, i) => {
      const text = plain(`${all[i]?.[0]} ${all[i]?.[1]}`)
      li.hidden = !words.every((w) => text.includes(w))
      if (!li.hidden) n++
    })
    $('.hits', box).textContent = n ? box.dataset.hits.replace('#', n) : box.dataset.none
    list.scrollTop = 0
  })
}

// Each row starts where it was in the old app and travels to its place in Sitasia.
function move(box) {
  const from = $$('.from li', box), to = $$('.to li', box), file = $('.file', box)
  const play = () => {
    if (calm) return
    const ease = 'cubic-bezier(.6,0,.2,1)'
    to.forEach((row, i) => {
      const a = from[i].getBoundingClientRect(), b = row.getBoundingClientRect(), f = file.getBoundingClientRect()
      const x = a.left - b.left, y = a.top - b.top
      const mx = f.left + f.width / 2 - (b.left + b.width / 2), my = f.top + f.height / 2 - (b.top + b.height / 2)
      row.getAnimations().forEach((m) => m.cancel())
      row.animate([
        { transform: `translate(${x}px,${y}px)`, opacity: 1 },
        { transform: `translate(${mx}px,${my}px) scale(.16)`, opacity: 1, offset: 0.48 },
        { transform: `translate(${mx}px,${my}px) scale(.16)`, opacity: 1, offset: 0.52 },
        { transform: 'none', opacity: 1 },
      ], { duration: 1250, delay: 250 + i * 150, easing: ease, fill: 'backwards' })
    })
    file.animate([{ transform: 'scale(1)' }, { transform: 'scale(1.12)' }, { transform: 'scale(1)' }], { duration: 700, delay: 800, iterations: 2, easing: 'ease-in-out' })
  }
  for (const input of $$('[name=old]')) input.addEventListener('change', play)
  onView(box, play, 0.5)
}

// Lets each word of a citation travel from where it was in the old style to its place in the new one.
function split(root) {
  if (root.dataset.split) return [...root.querySelectorAll('.w')]
  root.dataset.split = '1'
  const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT), texts = []
  while (walk.nextNode()) texts.push(walk.currentNode)
  for (const text of texts) {
    text.replaceWith(...text.data.split(/(\s+)/).filter(Boolean).map((part) => {
      if (!part.trim()) return part
      const word = document.createElement('span')
      word.className = 'w'
      word.textContent = part
      return word
    }))
  }
  return [...root.querySelectorAll('.w')]
}
const key = (word) => word.textContent.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '') || word.textContent
export const places = (root) => split(root).map((w) => { const r = w.getBoundingClientRect(); return [key(w), r.left, r.top] })
export function travel(old, root) {
  if (calm) return
  const words = split(root), pool = new Map()
  for (const [k, x, y] of old) pool.set(k, [...(pool.get(k) || []), [x, y]])
  // Read every position first, then write, so the browser lays the text out once.
  const moves = words.map((w) => {
    const rects = w.getClientRects(), from = pool.get(key(w))?.shift()
    return [w, rects.length === 1, from && rects.length ? [from[0] - rects[0].left, from[1] - rects[0].top] : null]
  })
  moves.forEach(([w, whole, d], i) => {
    w.getAnimations().forEach((a) => a.cancel())
    const timing = { duration: d ? 620 : 420, delay: d ? Math.min(i, 30) * 5 : 180 + Math.min(i, 30) * 8, easing: 'cubic-bezier(.16,1,.3,1)', fill: 'backwards' }
    if (!whole) { w.animate([{ opacity: 0 }, { opacity: 1 }], timing); return }
    if (d && !d[0] && !d[1]) return
    w.style.display = 'inline-block'
    const a = w.animate(d ? [{ transform: `translate(${d[0]}px,${d[1]}px)` }, { transform: 'none' }] : [{ opacity: 0, transform: 'translateY(.5em)' }, { opacity: 1, transform: 'none' }], timing)
    a.onfinish = a.oncancel = () => { w.style.display = '' }
  })
}
// For a group of stacked sheets with one radio button each.
function sheets(root) {
  const inputs = $$('input', root), panels = [...$('.paper', root).children]
  let at = inputs.findIndex((i) => i.checked)
  root.addEventListener('change', () => {
    const to = inputs.findIndex((i) => i.checked)
    if (to === at) return
    const old = places(panels[at])
    at = to
    root.classList.add('moved')
    travel(old, panels[to])
  })
}

function themes(box) {
  const files = JSON.parse(box.dataset.files), figure = $('#themes .shot')
  box.hidden = false
  let turn = 0
  box.addEventListener('change', async (e) => {
    const mine = ++turn, img = $('img', figure).cloneNode()
    img.loading = 'eager'
    img.src = files[`${$('[name=skin]:checked', box).value}-${$('[name=mode]:checked', box).value}`]
    await img.decode().catch(() => {})
    if (mine !== turn) return
    const old = $('img', figure), f = figure.getBoundingClientRect(), b = e.target.closest('label').getBoundingClientRect()
    figure.append(img)
    if (!calm) {
      const x = Math.max(0, Math.min(f.width, b.left + b.width / 2 - f.left)), y = Math.max(0, Math.min(f.height, b.top + b.height / 2 - f.top))
      await img.animate([{ clipPath: `circle(0 at ${x}px ${y}px)` }, { clipPath: `circle(${Math.hypot(f.width, f.height)}px at ${x}px ${y}px)` }], { duration: 750, easing: 'cubic-bezier(.5,0,.2,1)' }).finished.catch(() => {})
    }
    for (const el of $$('img', figure)) if (el !== img && (el === old || el.compareDocumentPosition(img) & 4)) el.remove()
  })
}

function cinema(dialog) {
  const video = $('video', dialog), steps = $$('[data-at]', dialog)
  const open = (at) => { if (!dialog.open) { video.poster = video.dataset.poster; dialog.showModal() } if (at !== undefined) video.currentTime = at; video.play().catch(() => {}) }
  $('#watch').addEventListener('click', (e) => { if (e.ctrlKey || e.metaKey || e.shiftKey) return; e.preventDefault(); open() })
  steps.forEach((b) => b.addEventListener('click', () => open(+b.dataset.at)))
  video.addEventListener('timeupdate', () => {
    const now = steps.findLast((b) => video.currentTime >= +b.dataset.at - 0.05)
    for (const b of steps) b === now ? b.setAttribute('aria-current', 'step') : b.removeAttribute('aria-current')
  })
  dialog.addEventListener('close', () => video.pause())
  dialog.addEventListener('click', (e) => { if (e.target === dialog || e.target === dialog.firstElementChild) dialog.close() })
}

// Touch has no hover, so a tap plays the icon, and each icon also plays once when it arrives.
function icons() {
  if (calm) return
  const play = (svg) => { svg.classList.remove('play'); void svg.getBoundingClientRect(); svg.classList.add('play') }
  for (const svg of $$('svg.live')) {
    const host = svg.closest('.button, li, .plat, .server')
    host.addEventListener('pointerenter', () => play(svg))
    host.addEventListener('pointerdown', () => play(svg))
    onView(svg, () => setTimeout(() => play(svg), 350), 1)
  }
}

export function demos() {
  sheets($('.sheet'))
  sheets($('.duo'))
  themes($('.skins'))
  cinema($('.cinema'))
  icons()
  looks()
  read($('.try.read'))
  review($('.try.review'))
  styles($('.finder'))
  move($('.haul'))
  const net = $('.try.network')
  new IntersectionObserver((e, me) => { if (e[0].isIntersecting) { me.disconnect(); network(net) } }, { rootMargin: '900px' }).observe(net)
}
