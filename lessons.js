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

// Copy only the command. Without clipboard access leave the text selectable.
if (navigator.clipboard) {
  for (const code of document.querySelectorAll('pre.type > code')) {
    const button = document.createElement('button')
    const first = code.textContent.split(/\s/)[0]
    const label = 'Copy ' + first + ' commands'
    button.type = 'button'
    button.textContent = 'Copy'
    button.setAttribute('aria-label', label)
    button.setAttribute('aria-live', 'polite')
    let reset
    button.addEventListener('click', async () => {
      clearTimeout(reset)
      try {
        await navigator.clipboard.writeText(code.textContent)
        button.textContent = 'Copied'
      } catch {
        window.getSelection()?.selectAllChildren(code)
        button.textContent = 'Selected'
      }
      button.setAttribute('aria-label', button.textContent)
      reset = setTimeout(() => {
        button.textContent = 'Copy'
        button.setAttribute('aria-label', label)
      }, 2000)
    })
    code.after(button)
  }
}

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
