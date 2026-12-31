// The three saved reports are also readable with scripts disabled.
const states = document.querySelector('.states')
const buttons = [...states.querySelectorAll('button')]
function showReport(selected) {
  for (const button of buttons) {
    const active = button === selected
    button.setAttribute('aria-pressed', String(active))
    document.getElementById(button.getAttribute('aria-controls')).hidden = !active
  }
}
for (const button of buttons) button.addEventListener('click', () => showReport(button))
showReport(states.querySelector('[aria-pressed=true]'))
states.hidden = false

// Keep the download links as a fallback. No video plays until requested.
const dialog = document.getElementById('cinema')
const player = dialog.querySelector('video')
if (typeof dialog.showModal === 'function') {
  for (const link of document.querySelectorAll('[data-play]')) {
    link.addEventListener('click', event => {
      if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return
      event.preventDefault()
      dialog.showModal()
      player.currentTime = Number(link.dataset.play)
      player.play().catch(() => { /* Leave the controls and download link available. */ })
    })
  }
  dialog.addEventListener('close', () => player.pause())
  dialog.addEventListener('click', event => {
    if (event.target !== dialog) return
    const r = dialog.getBoundingClientRect()
    if (event.clientX < r.left || event.clientX > r.right || event.clientY < r.top || event.clientY > r.bottom) dialog.close()
  })
}
