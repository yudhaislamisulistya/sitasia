// The scroll story: scattered papers become a citation network, then rows in the
// Sitasia window. One number, `s` (screens scrolled inside the section), drives
// everything, so scrolling back plays it in reverse.
// One paper, with an orange ribbon, starts behind the sheet on the first screen and
// travels through the story. The same ribbon marks it in the reader, in the second story
// and behind the first download card.
// Without this file, or with reduced motion, the section is a normal page section.

// Title, byline, group, place in the network (-1..1), row in the library window.
const PAPERS = [
  ['The PRISMA 2020 statement', 'Page 2021', 'review', 0.94, 0.3, 0],
  ['The FAIR Guiding Principles for scientific data management', 'Wilkinson 2016', 'open', 0.3, 0.95, 1],
  ['Deep learning', 'LeCun 2015', 'ml', -0.6, -0.1, 2],
  ['Long Short-Term Memory', 'Hochreiter 1997', 'ml', -0.14, -0.42, 3],
  ['Deep Residual Learning for Image Recognition', 'He 2016', 'ml', 0.28, -0.04, -1],
  ['Gradient-based learning applied to document recognition', 'LeCun 1998', 'ml', -0.94, -0.48, -1],
  ['ImageNet classification with deep convolutional neural networks', 'Krizhevsky 2017', 'ml', -0.1, 0.38, -1],
  ['U-Net: Convolutional Networks for Biomedical Image Segmentation', 'Ronneberger 2015', 'health', -0.45, -0.92, 4],
  ['BERT: Pre-training of Deep Bidirectional Transformers', 'Devlin 2019', 'ml', 0.93, -0.9, -1],
  ['Attention Is All You Need', 'Vaswani 2017', 'ml', 0.33, -0.72, 5],
  ['Highly accurate protein structure prediction with AlphaFold', 'Jumper 2021', 'health', 0.8, -0.34, -1],
  ['High-performance medicine', 'Topol 2019', 'health', 0.42, 0.5, 6],
  ['Preferred Reporting Items for Systematic Reviews', 'Moher 2009', 'review', 0.8, 0.82, -1],
  ['Rayyan, a web and mobile app for systematic reviews', 'Ouzzani 2016', 'review', -0.92, 0.9, -1],
  ['Random Forests', 'Breiman 2001', 'ml', -0.5, 0.62, -1],
  ['XGBoost: A Scalable Tree Boosting System', 'Chen 2016', 'ml', -0.95, 0.34, 7],
  ['The state of OA', 'Piwowar 2018', 'open', -0.16, 0.9, -1],
  ['Estimating the reproducibility of psychological science', 'Open Science Collaboration 2015', 'open', -0.95, -0.94, -1],
]
// Who cites whom among these papers, as recorded by OpenAlex on 2 January 2027.
const CITES = [[2, 3], [2, 5], [9, 3], [4, 3], [9, 4], [4, 6], [10, 4], [10, 9], [10, 8], [6, 14], [11, 6], [15, 14], [0, 12]]
const THREAD = 1 // the paper with the ribbon
// The app's own colours: dark-theme teal text, orange, yellow, and white.
const COLOR = { ml: [147, 231, 237], health: [240, 107, 70], review: [242, 183, 5], open: [255, 255, 255] }
// The bar above the stage, and how many screens of story one screen of scroll plays.
export const BAR = 56
const PACE = 1.45, END = 3.75
const TEAL = [14, 90, 95], CANVAS = [247, 249, 249]

const home = document.querySelector('.sheet .paper')
const section = document.querySelector('.story')
const stage = section.querySelector('.stage')
const canvas = stage.querySelector('canvas')
const g = canvas.getContext('2d')
const [capA, capB, finale] = stage.querySelectorAll('.cap')
const frame = stage.querySelector('.window')
const pass = stage.querySelector('.pass')
const covers = [...frame.querySelectorAll('i')]

export const clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v))
export const ease = (a, b, v) => { const x = clamp((v - a) / (b - a)); return x * x * x * (x * (6 * x - 15) + 10) }
const out = (a, b, v) => 1 - (1 - clamp((v - a) / (b - a))) ** 3
export const mix = (a, b, t) => a + (b - a) * t
const blend = (a, b, t) => a.map((v, i) => Math.round(mix(v, b[i], t)))
const rgb = (c, a = 1) => `rgba(${c[0]},${c[1]},${c[2]},${a})`

// A repeatable pseudo-random number, so the scene looks the same on every visit.
const rand = (i, k) => { const x = Math.sin(i * 127.1 + k * 311.7) * 43758.5453; return x - Math.floor(x) }
const degree = PAPERS.map((_, i) => CITES.filter((c) => c.includes(i)).length)

let W = 0, H = 0, dpr = 1, narrow = false, sprites = [], win = null, sheet = 0
let courier = null, rest = null // the paper while it is outside the canvas, and where it waits

function drawSprite([title, byline], i) {
  const c = document.createElement('canvas'), w = 300, h = 392
  c.width = w * 1.4; c.height = h * 1.4
  const x = c.getContext('2d')
  x.scale(1.4, 1.4)
  x.fillStyle = '#fff'; x.fillRect(0, 0, w, h)
  x.fillStyle = '#102022'; x.font = '600 25px Newsreader, Georgia, serif'
  let y = 52, line = ''
  for (const word of title.split(' ')) {
    if (line && x.measureText(line + word).width > w - 52) { x.fillText(line.trim(), 26, y); line = ''; y += 29 }
    line += word + ' '
  }
  x.fillText(line.trim(), 26, y)
  x.fillStyle = '#65797b'; x.font = '500 15px Inter, sans-serif'; x.fillText(byline, 26, y + 28)
  y += 56
  const marked = 2 + Math.floor(rand(i, 9) * 4)
  for (let n = 0; y < h - 26; n++, y += 15) {
    const wide = (w - 52) * (n % 6 === 5 ? 0.55 : 0.9 + rand(i, n + 20) * 0.1)
    if (n === marked || n === marked + 1) { x.fillStyle = '#fbe08a'; x.fillRect(23, y - 5, wide + 6, 15) }
    x.fillStyle = '#c6d2d2'; x.fillRect(26, y, wide, 5)
  }
  if (i === THREAD) {
    x.fillStyle = '#d94e28'
    x.beginPath(); x.moveTo(w - 50, 0); x.lineTo(w - 24, 0); x.lineTo(w - 24, 66); x.lineTo(w - 37, 52); x.lineTo(w - 50, 66); x.fill()
  }
  return c
}

function measure() {
  W = stage.clientWidth; H = stage.clientHeight; narrow = W < 760
  dpr = Math.min(devicePixelRatio || 1, 1.75)
  canvas.width = Math.round(W * dpr); canvas.height = Math.round(H * dpr)
  sheet = narrow ? Math.min(W * 0.27, H * 0.15) : Math.min(W * 0.115, H * 0.2, 210)
  section.style.height = `${Math.round(H * (1 + END / PACE))}px`
  let x = 0, y = 0
  for (let el = frame; el && el !== stage; el = el.offsetParent) { x += el.offsetLeft; y += el.offsetTop }
  win = { x: x + frame.offsetWidth / 2, y, w: frame.offsetWidth, h: frame.offsetHeight }
  x = 0; y = 0
  for (let el = home; el; el = el.offsetParent) { x += el.offsetLeft; y += el.offsetTop }
  const w = Math.min(home.offsetWidth * 0.5, 250, (home.offsetHeight - 20) / 1.307)
  rest = { x: x + home.offsetWidth - 30 - w / 2, y: y - 30 + (w * 1.307) / 2, w, turn: 0.055 }
  if (courier && !courier.dataset.away) carry(0)
}

// Moves the paper from behind the sheet (0) to its place among the scattered papers (1).
function carry(t, p = null, top = 0) {
  const gone = t >= 1
  courier.dataset.away = gone || t > 0 ? '1' : ''
  courier.style.visibility = gone ? 'hidden' : 'visible'
  if (gone) return
  const x = p ? mix(rest.x, p.x, t) : rest.x, y = p ? mix(rest.y, p.y + top + scrollY, t) + Math.sin(t * Math.PI) * (narrow ? 0 : 40) : rest.y
  const w = p ? mix(rest.w, p.w, t) : rest.w, turn = p ? mix(rest.turn, p.turn, t) - Math.sin(t * Math.PI) * 0.25 : rest.turn
  courier.style.transform = `translate3d(${(x - 150).toFixed(1)}px,${(y - 196).toFixed(1)}px,0) rotate(${turn.toFixed(4)}rad) scale(${(w / 300).toFixed(4)})`
}

// Where paper i floats while everything is scattered. The middle stays free for the words.
function scattered(i) {
  const depth = i === THREAD ? 1.36 : 0.62 + rand(i, 1) * 0.72 // the ribbon paper lies on top
  if (narrow) {
    const top = i % 2 ? 1 : -1, n = Math.floor(i / 2)
    return [W * (0.5 + ((n % 3) - 1) * 0.37 + (rand(i, 7) - 0.5) * 0.14), H * (0.5 + top * (0.25 + Math.floor(n / 3) * 0.12 + rand(i, 8) * 0.04)), depth * 0.9]
  }
  const a = (i / PAPERS.length) * Math.PI * 2 + 0.2, far = 1 + (i % 3) * 0.17
  const c = Math.cos(a), s = Math.sin(a), k = (Math.abs(c) ** 3 + Math.abs(s) ** 3) ** (-1 / 3)
  return [W * 0.5 + c * k * W * 0.335 * far, H * 0.5 + s * k * H * 0.345 * far, depth]
}

function network(i) {
  const [, , , x, y] = PAPERS[i]
  return narrow
    ? [W * (0.5 + x * 0.39), H * (0.62 + y * 0.27)]
    : [W * 0.66 + x * Math.min(W * 0.26, H * 0.52), H * 0.5 + y * H * 0.36]
}

// The window lies back and stands up. This is the same projection CSS applies to it.
const DEPTH = 1400
function project(u, v, lift, angle) {
  const x = (u - 0.5) * win.w, y = v * win.h
  const k = DEPTH / (DEPTH - y * Math.sin(angle))
  return [win.x + x * k, win.y + lift + y * Math.cos(angle) * k, k]
}

function box(x, y, w, h, r) {
  g.beginPath()
  g.roundRect(x - w / 2, y - h / 2, w, h, Math.min(r, w / 2, h / 2))
}

const show = (el, v, y) => {
  el.style.opacity = v.toFixed(3)
  el.style.visibility = v < 0.01 ? 'hidden' : 'visible'
  el.style.transform = `translate3d(0,${y.toFixed(1)}px,0)`
}

let px = 0, py = 0, tx = 0, ty = 0
function render(s, time) {
  show(pass, ease(-0.1, 0.1, s) * (1 - ease(2.9, 3.15, s)), 0)
  const ground = ease(2.6, 3.15, s)
  stage.style.backgroundColor = rgb(blend(TEAL, CANVAS, ground))

  const a = ease(-0.25, 0.15, s) * (1 - ease(0.85, 1.12, s))
  const b = ease(1.3, 1.6, s) * (1 - ease(2.4, 2.65, s))
  const c = ease(3.1, 3.42, s)
  show(capA, a, (1 - ease(-0.25, 0.15, s)) * 40 - ease(0.85, 1.12, s) * 60)
  show(capB, b, (1 - ease(1.3, 1.6, s)) * 40 - ease(2.4, 2.65, s) * 60)
  show(finale.firstElementChild, c, (1 - c) * 36)

  const rise = out(2.55, 3.5, s), angle = (1 - rise) * 0.84, lift = (1 - rise) * H * 0.62
  frame.style.opacity = ease(2.55, 2.85, s).toFixed(3)
  frame.style.setProperty('--tag', ease(3.3, 3.55, s).toFixed(3))
  frame.style.transform = `translate3d(0,${lift.toFixed(1)}px,0) perspective(${DEPTH}px) rotateX(${angle.toFixed(4)}rad)`

  g.setTransform(dpr, 0, 0, dpr, 0, 0)
  g.clearRect(0, 0, W, H)
  if (s > 3.65) { covers.forEach((el) => { el.style.opacity = 0 }); return }

  const at = PAPERS.map(([, , group, , , row], i) => {
    const order = row < 0 ? 2 + (i % 5) : row
    const arrive = out(-0.75 + rand(i, 2) * 0.35, 0.2 + rand(i, 2) * 0.35, s)
    const join = ease(0.98 + rand(i, 3) * 0.16, 1.5 + rand(i, 3) * 0.16, s)
    const land = ease(2.6 + order * 0.035, 3.16 + order * 0.035, s)
    const drift = (1 - land) * (narrow ? 4 : 7)
    const wave = [Math.sin(time / 2600 + i * 1.7) * drift, Math.cos(time / 3100 + i * 2.3) * drift]

    // Papers come in from past the camera and settle around the words.
    let [x, y, depth] = scattered(i)
    const near = 1 + (1 - arrive) * 1.7, spread = 1 + Math.max(0, s) * 0.05
    x = W / 2 + (x - W / 2) * near * spread + px * 34 * depth
    y = H / 2 + (y - H / 2) * near * spread + py * 22 * depth
    let w = sheet * depth * (1 + (1 - arrive) * 1.1), h = w * 1.307
    let turn = (rand(i, 4) - 0.5) * 0.5 + (1 - arrive) * (rand(i, 5) - 0.5) * 1.6

    const [nx, ny] = network(i), r = (narrow ? 5 : 8) + degree[i] * (narrow ? 1.6 : 3) + (i === THREAD ? 3 : 0)
    const arc = Math.sin(join * Math.PI) * (rand(i, 6) - 0.5) * H * 0.22
    x = mix(x, nx + px * 14, join); y = mix(y, ny + py * 10, join) + arc
    w = mix(w, r * 2, join); h = mix(h, r * 2, join); turn *= 1 - join

    if (land > 0) {
      const inRow = row >= 0
      const [u, v, rw, rh] = inRow
        ? (narrow ? [0.5, 0.148 + row * 0.113 + 0.056, 0.99, 0.11] : [0.45, 0.192 + row * 0.1043 + 0.052, 0.54, 0.1])
        : [narrow ? 0.1 + (i % 5) * 0.2 : 0.09, narrow ? 0.05 : 0.49 + (i % 5) * 0.042, 0.02, 0.01]
      const [lx, ly, k] = project(u, v, lift, angle)
      const hop = Math.sin(land * Math.PI) * -H * 0.05
      x = mix(x, lx, land); y = mix(y, ly, land) + hop
      const grow = ease(0.35, 1, land)
      w = mix(w, rw * win.w * k, grow); h = mix(h, rh * win.h * Math.cos(angle) * k, grow)
      if (inRow) covers[row].style.opacity = (1 - ease(0.8, 1, land)).toFixed(3)
    } else if (row >= 0) covers[row].style.opacity = 1
    return { i, x: x + wave[0], y: y + wave[1], w, h, turn, depth, join, land, arrive, color: COLOR[group], r: row }
  })

  // Until the section has settled, the ribbon paper is an element above the page, not a drawing.
  const from = Math.max(-0.72, (BAR - section.offsetTop) / H + 0.04), trip = ease(from, narrow ? -0.12 : 0.12, s)
  const top = section.getBoundingClientRect().top
  carry(trip, at[THREAD], Math.max(BAR, top))

  // Citations: each line grows from the newer paper to the one it cites.
  const fade = 1 - ease(2.45, 2.7, s)
  if (fade > 0 && s > 1.4) {
    g.lineCap = 'round'
    CITES.forEach(([from, to], n) => {
      const t = ease(1.5 + n * 0.035, 1.78 + n * 0.035, s)
      if (!t) return
      const p = at[from], q = at[to], ex = mix(p.x, q.x, t), ey = mix(p.y, q.y, t)
      g.strokeStyle = `rgba(255,255,255,${0.5 * fade})`; g.lineWidth = narrow ? 1.25 : 1.75
      g.beginPath(); g.moveTo(p.x, p.y); g.lineTo(ex, ey); g.stroke()
      if (t < 1) { g.fillStyle = rgb(COLOR.review, fade); g.beginPath(); g.arc(ex, ey, narrow ? 2.5 : 4, 0, 7); g.fill() }
    })
  }

  for (const p of at.sort((m, n) => m.depth - n.depth)) {
    const gone = p.r >= 0 ? 1 - ease(0.86, 1, p.land) : 1 - ease(0.6, 0.95, p.land)
    // While the section is still sliding in, papers fade before its top edge instead of being cut.
    const edge = mix(1, clamp((p.y - p.h * 0.6) / 110), ease(0, -0.14, s))
    const seen = clamp(p.arrive * 2.5) * gone * edge
    if (seen < 0.01 || (p.i === THREAD && trip < 1)) continue
    g.save()
    g.globalAlpha = seen
    g.translate(p.x, p.y); g.rotate(p.turn)
    const page = 1 - ease(0.35, 0.8, p.join)
    if (page > 0) { // one flat shadow, offset the same way for every sheet
      g.fillStyle = `rgba(4,36,40,${0.26 * page})`
      box(p.w * 0.05, p.h * 0.06, p.w, p.h, 4); g.fill()
    }
    const tint = ease(0.25, 0.8, p.join) * (p.r >= 0 ? 1 - ease(0.1, 0.4, p.land) : 1)
    g.fillStyle = rgb(blend([255, 255, 255], p.color, tint))
    box(0, 0, p.w, p.h, mix(mix(3, p.w / 2, ease(0.3, 0.9, p.join)), 4, ease(0.1, 0.4, p.land))); g.fill()
    if (p.land > 0.2 && p.r >= 0) { g.strokeStyle = 'rgba(14,90,95,.35)'; g.lineWidth = 1; g.stroke() }
    if (page > 0 && sprites[p.i]) {
      g.globalAlpha = seen * page; g.clip()
      g.drawImage(sprites[p.i], -p.w / 2, -p.h / 2, p.w, p.h)
    }
    g.restore()
    const label = ease(0.85, 1, p.join) * fade * (narrow && degree[p.i] < 2 && p.i !== THREAD ? 0 : 1)
    if (p.i === THREAD && label > 0) { // the ribbon becomes a ring
      g.globalAlpha = label; g.strokeStyle = '#f06b46'; g.lineWidth = narrow ? 2.5 : 3.5
      g.beginPath(); g.arc(p.x, p.y, p.w / 2 + (narrow ? 5 : 7), 0, 7); g.stroke(); g.globalAlpha = 1
    }
    if (label > 0) {
      g.globalAlpha = label; g.fillStyle = '#fff'; g.textAlign = 'center'
      g.font = `550 ${narrow ? 12 : 14}px Inter, sans-serif`
      const name = PAPERS[p.i][1].replace('Open Science Collaboration', 'OSC'), base = p.y + p.h / 2 + (narrow ? 16 : 20)
      g.strokeStyle = rgb(TEAL); g.lineWidth = 6; g.lineJoin = 'round'
      g.strokeText(name, p.x, base); g.fillText(name, p.x, base)
      g.globalAlpha = 1
    }
  }
}

export function start() {
  section.classList.add('on')
  courier = document.createElement('canvas')
  courier.className = 'courier'; courier.width = 420; courier.height = 549
  courier.setAttribute('aria-hidden', 'true')
  document.body.append(courier)
  measure()
  const ready = () => {
    sprites = PAPERS.map(drawSprite)
    courier.getContext('2d').drawImage(sprites[THREAD], 0, 0)
  }
  ready()
  document.fonts.load('600 25px Newsreader').then(() => document.fonts.load('500 15px Inter')).then(ready)

  let s = null, last = 0, running = false
  const goal = () => { const r = (BAR - section.getBoundingClientRect().top) / H; return r > 0 ? r * PACE : r }
  const tick = (now) => {
    if (!running) return
    const dt = Math.min(64, now - last); last = now
    const to = goal()
    s = s === null || Math.abs(to - s) > 2.5 ? to : s + (to - s) * (1 - Math.exp(-dt / 120))
    const k = 1 - Math.exp(-dt / 220)
    px += (tx - px) * k; py += (ty - py) * k
    render(s, now)
    requestAnimationFrame(tick)
  }
  // Nothing runs while the section is off screen.
  new IntersectionObserver(([entry]) => {
    if (entry.isIntersecting && !running) { running = true; last = performance.now(); s = null; requestAnimationFrame(tick) }
    else if (!entry.isIntersecting) { running = false; carry(entry.boundingClientRect.top > 0 ? 0 : 1) }
  }, { rootMargin: '10% 0px' }).observe(section)
  new ResizeObserver(measure).observe(stage)
  new ResizeObserver(measure).observe(home.closest('.hero'))
  new ResizeObserver(measure).observe(frame)
  if (matchMedia('(hover: hover) and (pointer: fine)').matches) {
    addEventListener('pointermove', (e) => { tx = e.clientX / innerWidth - 0.5; ty = e.clientY / innerHeight - 0.5 }, { passive: true })
  }
}
