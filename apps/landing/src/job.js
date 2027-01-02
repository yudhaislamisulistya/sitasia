// The second scroll story: one paper from its DOI to the reference list. Then the
// ground rises, the papers stand on it, and the platforms slide past.
// Like the first story it is driven by one number, `s`, so it also plays backwards.
// Without this file, or with reduced motion, the section is a normal page section.
import { BAR, clamp, ease, mix } from './story.js'

const section = document.querySelector('.job')
const set = section.querySelector('.set')
const pass = set.querySelector('.pass')
const $ = (q) => set.querySelector(q)
const says = [...set.querySelectorAll('.say')]
const [giant, ground, strip, card, rest, page, doc, chip, slot, list, pin, doi, add] =
  ['.giant', '.ground', '.strip', '.card', '.rest', '.page', '.doc', '.chip', '.slot', '.list', '.pin', '.doi', '.field b'].map($)
const values = [...rest.querySelectorAll('dd')]
const marks = [...page.querySelectorAll('mark')]
const plats = [...set.querySelectorAll('.plat')]
const number = doi.textContent

const WORK = 4.7 // screens for the job itself
const PACE = 1.6 // screens of work that one screen of scroll plays
const REST = 0.15 // screens of stillness at the end
const SAY = [[-0.45, -0.1, 0.72, 0.9], [1.02, 1.25, 1.85, 2.05], [2.2, 2.45, 3.02, 3.2], [3.42, 3.68, 4.2, 4.42]]
let W = 0, H = 0, narrow = false, slide = 1, size = {}, box = {}, room = {}

// Reads a table of [s, value, value...] rows, easing from one row to the next.
const track = (rows, s) => {
  let i = rows.findIndex((r) => r[0] > s)
  if (i === 0) return rows[0].slice(1)
  if (i < 0) return rows.at(-1).slice(1)
  const a = rows[i - 1], b = rows[i], t = ease(a[0], b[0], s)
  return a.slice(1).map((v, n) => mix(v, b[n + 1], t))
}
const put = (el, x, y, k, turn, alpha) => {
  el.style.transform = `translate3d(${x.toFixed(1)}px,${y.toFixed(1)}px,0) rotate(${turn.toFixed(2)}deg) scale(${k.toFixed(4)})`
  el.style.opacity = alpha.toFixed(3)
  el.style.visibility = alpha < 0.01 ? 'hidden' : 'visible'
}

function measure() {
  W = set.clientWidth; H = set.clientHeight; narrow = W < 760
  set.style.setProperty('--u', `${(narrow ? Math.min(W / 390, H / 740) : Math.min(W / 1440, H / 860)).toFixed(4)}px`)
  for (const [name, el] of Object.entries({ card, page, doc, chip })) size[name] = [el.offsetWidth, el.offsetHeight]
  size.field = card.firstElementChild.offsetHeight
  size.rest = rest.firstElementChild.offsetHeight
  const cite = slot.firstElementChild
  box = { x: cite.offsetLeft + cite.offsetWidth / 2, y: cite.offsetTop + cite.offsetHeight / 2 }
  // On phones the words are on top, so the papers get the room that is left under them.
  const free = Math.max(...says.map((el) => el.offsetTop + el.offsetHeight)) + 18
  const fit = (h) => { const k = Math.min(1, (H - free - 22) / h); return [k, (free + (h * k) / 2) / H] }
  room = { top: free / H, card: fit(size.field + size.rest)[0], page: fit(size.page[1]), doc: fit(size.doc[1]) }
  slide = strip.scrollWidth
  section.style.height = `${Math.round(H * (1 + WORK / PACE + travel() + REST))}px`
}
// The strip starts off the right edge and stops when its last card is in full view.
const travel = () => (slide / W) * (narrow ? 0.34 : 0.55)

function render(s) {
  put(pass, 0, 0, 1, 0, ease(-0.1, 0.1, s) * (1 - ease(WORK - 0.45, WORK - 0.2, s)))
  const edge = H * (narrow ? 0.46 : 0.5)
  says.forEach((el, i) => {
    const [a, b, c, d] = SAY[i], on = ease(a, b, s), off = ease(c, d, s)
    put(el, 0, (1 - on) * 44 - off * 44, 1, 0, on * (1 - off))
  })

  // 1. The DOI is typed, the button is pressed, and the field opens into a record.
  const typed = Math.round(ease(-0.15, 0.55, s) * number.length)
  doi.textContent = number.slice(0, typed)
  doi.classList.toggle('typing', s < 0.78)
  add.style.transform = `scale(${1 - 0.1 * Math.max(0, 1 - Math.abs(s - 0.74) / 0.07)})`
  const open = ease(0.8, 1.2, s)
  rest.style.height = `${(size.rest * open).toFixed(1)}px`
  values.forEach((el, i) => el.style.setProperty('--on', ease(1.08 + i * 0.11, 1.34 + i * 0.11, s).toFixed(3)))

  const top = room.top, small = room.card, cardH = (size.field + size.rest) / H
  const [cx, cy, ck, cr, ca] = track(narrow
    ? [[-0.5, 0.5, 0.62, 1, 0, 0], [-0.15, 0.5, 0.46, 1, 0, 1], [0.8, 0.5, 0.46, 1, 0, 1], [1.2, 0.5, top, small, 0, 1], [2.05, 0.5, top, small, 0, 1], [2.45, 0.34, 0.36, 0.8, -9, 1], [3.05, 0.34, 0.36, 0.8, -9, 1], [3.4, -1, 0.4, 0.7, -24, 1]]
    : [[-0.5, 0.5, 0.7, 1, 0, 0], [-0.15, 0.5, 0.56, 1, 0, 1], [0.8, 0.5, 0.56, 1, 0, 1], [1.2, 0.3, 0.5 - cardH / 2, 1, 0, 1], [2.05, 0.3, 0.5 - cardH / 2, 1, 0, 1], [2.45, 0.56, 0.3, 0.86, -8, 1], [3.05, 0.56, 0.3, 0.86, -8, 1], [3.4, 0.9, 1.1, 0.7, 14, 1]], s)

  // 2. The PDF comes out from behind the record and gets its highlights.
  const [px, py, pk, pr, pa] = track(narrow
    ? [[2.02, 0.5, 0.55, 0.5, 0, 0], [2.12, 0.5, 0.56, 0.6, 2, 1], [2.48, 0.5, room.page[1], room.page[0], 2, 1], [3.1, 0.5, room.page[1], room.page[0], 2, 1], [3.5, 1.7, 0.6, 0.9, 16, 1]]
    : [[2.02, 0.34, 0.5, 0.5, 0, 0], [2.12, 0.38, 0.5, 0.6, 1, 1], [2.48, 0.71, 0.5, 1, 2, 1], [3.1, 0.71, 0.5, 1, 2, 1], [3.5, 1.35, 0.42, 0.9, 14, 1]], s)
  marks.forEach((el, i) => el.style.setProperty('--on', `${(ease(2.5 + i * 0.2, 2.72 + i * 0.2, s) * 100).toFixed(1)}%`))
  const note = ease(2.76, 2.9, s)
  pin.style.opacity = note.toFixed(3); pin.style.transform = `rotate(-3deg) scale(${(0.6 + 0.4 * note).toFixed(3)})`

  // 3. The citation flies from the highlight into the manuscript, and the list follows.
  const back = ease(4.3, 4.75, s), dk = mix(narrow ? room.doc[0] : 1, Math.min(1, (edge - (narrow ? 0.1 : 0.11) * H) / size.doc[1]), back)
  const arrive = ease(3.0, 3.48, s)
  const dx = mix(narrow ? W * 0.5 : W * 0.33, narrow ? W * 0.5 : W * 0.38, back)
  const dy = mix(mix(H * 1.6, narrow ? H * room.doc[1] : H * 0.5, arrive), edge - (size.doc[1] * dk) / 2, back)
  const turn = (1 - arrive) * -7
  put(doc, dx - size.doc[0] / 2, dy - size.doc[1] / 2, dk, turn, arrive > 0 ? 1 : 0)
  const fly = ease(3.3, 3.86, s)
  const from = [px * W, py * H - size.page[1] * 0.12], to = [dx + (box.x - size.doc[0] / 2) * dk, dy + (box.y - size.doc[1] / 2) * dk]
  put(chip, mix(from[0], to[0], fly) - size.chip[0] / 2, mix(from[1], to[1], fly) - Math.sin(fly * Math.PI) * H * 0.14 - size.chip[1] / 2,
    1 + Math.sin(fly * Math.PI) * 0.25, Math.sin(fly * Math.PI) * -6, ease(3.2, 3.32, s) * (fly < 1 ? 1 : 0))
  slot.style.opacity = fly < 1 ? 0 : 1
  const wrote = ease(3.86, 4.2, s)
  list.style.clipPath = `inset(0 0 ${((1 - wrote) * 100).toFixed(1)}% 0)`

  // 4. The ground rises. Record and PDF come back up and stand beside the manuscript.
  const up = ease(4.45, 4.95, s), lean = narrow ? 0.62 : 0.8
  ground.style.transform = `translate3d(0,${(mix(H, edge, ease(4.25, 4.7, s))).toFixed(1)}px,0)`
  if (s < 4.3) {
    page.style.zIndex = ''
    put(card, cx * W - size.card[0] / 2, cy * H, ck, cr, ca)
    put(page, px * W - size.page[0] / 2, py * H - size.page[1] / 2, pk, pr, s > 3.5 ? 0 : pa)
  } else {
    page.style.zIndex = 0
    const k = dk * lean, gap = (size.doc[0] * dk) / 2
    const side = narrow ? gap : Math.min(gap * 1.5, dx - (size.page[0] * k) / 2 - 24)
    put(page, dx - side - size.page[0] / 2, edge - (size.page[1] * k) / 2 * mix(-1, 0.97, up) - size.page[1] / 2, k, -5, up > 0 ? 1 : 0)
    const ch = size.field + size.rest
    put(card, dx + side - size.card[0] / 2, edge - ch * k * mix(-0.2, 0.98, up), k, 4, up > 0 ? 1 : 0)
  }

  const r = clamp((s - WORK) / travel()), x = W - r * slide
  strip.style.transform = `translate3d(${x.toFixed(1)}px,0,0)`
  giant.style.transform = `translate3d(${(W - r * (giant.scrollWidth + W)).toFixed(1)}px,${(edge).toFixed(1)}px,0) translateY(-86%)`
  giant.style.visibility = r > 0 ? 'visible' : 'hidden'
  plats.forEach((el) => {
    const at = clamp((0.98 - (x + el.offsetLeft) / W) / 0.3, -0.4, 1.6) * 100
    el.style.setProperty('--sweep', `${at.toFixed(1)}%`)
  })
}

export function work() {
  section.classList.add('on')
  measure()
  document.fonts.ready.then(measure)

  let s = null, last = 0, running = false
  const tick = (now) => {
    if (!running) return
    const dt = Math.min(64, now - last); last = now
    const raw = (BAR - section.getBoundingClientRect().top) / H
    const to = raw < 0 ? raw : raw < WORK / PACE ? raw * PACE : WORK + raw - WORK / PACE
    s = s === null || Math.abs(to - s) > 2.5 ? to : s + (to - s) * (1 - Math.exp(-dt / 120))
    render(s)
    requestAnimationFrame(tick)
  }
  new IntersectionObserver(([entry]) => {
    if (entry.isIntersecting && !running) { running = true; last = performance.now(); s = null; requestAnimationFrame(tick) }
    else if (!entry.isIntersecting) running = false
  }, { rootMargin: '10% 0px' }).observe(section)
  new ResizeObserver(measure).observe(set)

  // Keyboard: a link that gets focus while it is off screen brings its card into view.
  strip.addEventListener('focusin', (e) => {
    const plat = e.target.closest('.plat')
    if (!plat || !e.target.matches(':focus-visible')) return
    const r = clamp((W - (W - plat.offsetWidth) * 0.6 + plat.offsetLeft) / slide)
    scrollTo({ top: section.offsetTop - BAR + H * (WORK / PACE + r * travel()), behavior: 'instant' })
  })
}
