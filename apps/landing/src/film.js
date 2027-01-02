// The short films of the writing section: they play while they are on screen, the steps next to
// them follow along and jump to their part. Without this file the steps are links to the video.
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches
const saving = navigator.connection?.saveData
const phone = matchMedia('(max-width: 759px)')

function film(box) {
  const video = box.querySelector('video'), steps = [...box.querySelectorAll('[data-at]')]
  const toggle = box.querySelector('.toggle'), full = box.querySelector('.full')
  const files = JSON.parse(video.dataset.files)
  let times = [], wide = null, seen = false, stopped = calm || saving

  // Phones get an upright version, filmed closer, with its own times.
  const load = () => {
    if (wide === !phone.matches) return
    wide = !phone.matches
    const set = wide || !files.tall ? files.wide : files.tall
    times = set.at
    video.replaceChildren(...set.src.map(([src, type]) => Object.assign(document.createElement('source'), { src, type })))
    video.load()
  }
  const play = () => { load(); video.hidden = false; return video.play().catch(() => {}) }
  const label = () => {
    const on = !video.paused
    toggle.lastElementChild.textContent = on ? toggle.dataset.pause : toggle.dataset.play
    toggle.classList.toggle('on', on)
  }
  const draw = () => {
    if (!times.length) return
    const now = times.findLastIndex((t) => video.currentTime >= t - 0.05), end = times[now + 1] ?? video.duration
    steps.forEach((step, i) => {
      i === now ? step.setAttribute('aria-current', 'step') : step.removeAttribute('aria-current')
      step.style.setProperty('--p', i === now ? Math.min(1, (video.currentTime - times[i]) / (end - times[i])).toFixed(3) : 0)
    })
  }
  toggle.hidden = full.hidden = false
  label()
  toggle.addEventListener('click', () => { stopped = !video.paused; stopped ? video.pause() : play() })
  steps.forEach((step, i) => step.addEventListener('click', async (e) => {
    if (e.ctrlKey || e.metaKey || e.shiftKey) return
    e.preventDefault()
    load()
    stopped = false
    if (video.readyState < 1) await new Promise((done) => { video.addEventListener('loadedmetadata', done, { once: true }); play() })
    video.currentTime = times[i]
    play()
    const r = video.getBoundingClientRect()
    if (r.top < 56 || r.bottom > innerHeight) box.scrollIntoView({ block: 'start', behavior: calm ? 'instant' : 'smooth' })
  }))
  full.addEventListener('click', () => {
    play()
    if (video.requestFullscreen) video.requestFullscreen().catch(() => {})
    else video.webkitEnterFullscreen?.()
  })
  document.addEventListener('fullscreenchange', () => { video.controls = document.fullscreenElement === video })
  for (const name of ['play', 'pause']) video.addEventListener(name, label)
  video.addEventListener('playing', () => box.classList.add('running'))
  video.addEventListener('timeupdate', draw)
  phone.addEventListener('change', () => { if (wide !== null) { const on = !video.paused; load(); if (on) play() } })
  new IntersectionObserver(([entry]) => {
    seen = entry.isIntersecting
    if (seen && !stopped) play()
    else if (!seen && !video.paused && document.fullscreenElement !== video) video.pause()
  }, { threshold: 0.4 }).observe(video.parentElement)
}

export function films() {
  for (const box of document.querySelectorAll('.film')) film(box)
  // One anonymous number per file and day: the server keeps the file's name and the date, nothing else.
  for (const link of document.querySelectorAll('[data-count]')) {
    link.addEventListener('click', () => navigator.sendBeacon?.(`/sitasia/count/${link.dataset.count}`))
  }
}
