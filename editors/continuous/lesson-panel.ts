import {randomBytes} from 'node:crypto'
import {actions, guide, steps} from './lessons.ts'
import type {Lesson, Step} from './lessons.ts'
import type {Result} from './lesson-run.ts'

interface Display {
  done: number
  busy?: string
  error?: string
  blocked?: string
  result?: Result
  next: string
}

function escape(text: string) {
  return text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;')
}

const css = `
  :root {
    --ink:var(--vscode-foreground); --muted:var(--vscode-descriptionForeground);
    --rule:var(--vscode-panel-border); --ok:var(--vscode-testing-iconPassed);
    --bad:var(--vscode-errorForeground); --accent:var(--vscode-textLink-foreground);
    --panel:var(--vscode-textBlockQuote-background);
  }
  * {box-sizing:border-box}
  body {margin:0 auto;padding:clamp(18px,5vw,46px);max-width:840px;color:var(--ink);line-height:1.45;font-size:clamp(14px,2.5vw,18px)}
  header,footer,nav,.row {display:flex;align-items:center;justify-content:space-between;gap:12px}
  header,.label,.tag {color:var(--muted);font-size:.86em;font-weight:600}
  .label {display:block;text-transform:uppercase;letter-spacing:.09em;margin-bottom:4px}
  nav {padding:12px 0 22px;gap:5px}
  nav span {background:var(--rule);height:4px;flex:1;border-radius:4px}
  nav .done {background:var(--ok)}
  nav .now {background:var(--accent)}
  h1,h2,p,pre,dl {margin:0}
  h1 {font-size:1.75em;line-height:1.18;font-weight:600;margin:0 0 12px}
  h2 {font-size:1.32em;font-weight:600}
  p {margin:6px 0 12px}
  .question {font-size:1.12em}
  .intro {margin:18px 0}
  .tag {font-family:var(--vscode-editor-font-family);font-weight:400}
  .card {margin:20px 0;padding:16px 18px 12px;background:var(--panel);border-left:4px solid var(--accent);border-radius:2px}
  .proved {border-color:var(--ok)}
  .proved h2 {color:var(--ok)}
  .refuted,.panic,.error {border-color:var(--bad)}
  .refuted h2,.panic h2,.error h2 {color:var(--bad)}
  .unknown {border-color:var(--vscode-editorWarning-foreground)}
  dl {margin:12px 0;display:grid;grid-template-columns:auto 1fr;gap:4px 18px}
  dt {color:var(--muted)}
  dd {margin:0;font-size:1.1em;text-align:right}
  pre,code,dd {font-family:var(--vscode-editor-font-family);white-space:pre-wrap;overflow-wrap:anywhere}
  code,pre {color:var(--vscode-textPreformat-foreground)}
  section {margin-top:18px}
  .actions {display:flex;gap:10px;flex-wrap:wrap;margin:16px 0}
  button {padding:.57em 1.05em;border-radius:4px;border:1px solid var(--vscode-contrastBorder,transparent);
    font:inherit;color:var(--vscode-button-foreground);background:var(--vscode-button-background);cursor:pointer;font-weight:550}
  button:hover {background:var(--vscode-button-hoverBackground)}
  button.secondary {color:var(--vscode-button-secondaryForeground);background:var(--vscode-button-secondaryBackground)}
  button.secondary:hover {background:var(--vscode-button-secondaryHoverBackground)}
  button:focus-visible,summary:focus-visible {outline:2px solid var(--vscode-focusBorder);outline-offset:3px}
  footer {border-top:1px solid var(--rule);margin-top:22px;padding-top:14px}
  footer,details,.hint {font-size:.9em;color:var(--muted)}
  summary {cursor:pointer;color:var(--accent)}
  pre {margin:10px 0;font-size:.96em}
  .edit {padding:10px 14px;border:1px solid var(--rule);border-radius:5px;display:flex;flex-wrap:wrap;align-items:center;gap:12px}
  .edit span {color:var(--muted)}
  code {display:inline-block}
  @media (max-height:720px) {
    body {padding:14px 22px;font-size:14px;line-height:1.32}
    nav {padding:8px 0 12px}
    h1 {font-size:1.55em;margin-bottom:4px}
    p {margin:4px 0 8px}
    .intro,dl,.actions {margin:10px 0}
    .card {margin:12px 0;padding:10px 14px}
    section {margin-top:10px}
    .edit {padding:6px 10px}
    footer {margin-top:12px;padding-top:9px}
  }
  @media (max-width:370px){.row,footer {display:block}.tag{display:block;margin-top:4px}dd{font-size:1em}}
`

export function panel(l: Lesson, state: Display) {
  const nonce = randomBytes(16).toString('hex')
  const e = escape
  const {done, result, busy, error, blocked} = state
  const button = (key: Step | 'next' | 'cancel' | 'reserved' | 'again' | 'source', label: string, secondary = false) =>
    '<button type="button" data-action="' + key + '"' + (secondary ? ' class="secondary"' : '') + '>' + e(label) + '</button>'
  const step: Step | undefined = steps.at(done)
  const bars = steps.map((_, i) => '<span class="' + (done > i ? 'done' : done === i ? 'now' : '') + '"></span>').join('')
  let status = ''
  if (busy) {
    status = '<div class="card" role="status"><h2>' + e(busy) + '…</h2><p>Rox is checking this version. An edit cancels the run.</p></div>'
  } else if (blocked || error) {
    status = '<div class="card error" role="alert"><h2>' + (blocked ? 'Another edit' : 'No result') +
      '</h2><p>' + e(blocked || error || '') + '</p></div>'
  } else if (result) {
    const details = result.facts.map(([k, v]) => '<dt>' + e(k) + '</dt><dd>' + e(v) + '</dd>').join('')
    status = '<div class="card ' + result.verdict + '" role="status"><h2>' + e(result.heading) +
      '</h2>' + (details ? '<dl>' + details + '</dl>' : '') + '<p>' + e(result.explanation) + '</p><span class="label">' +
      e(result.checked) + '</span></div>'
  }
  const prompt = step ? guide(l, step) : undefined
  const edit = step === 'change' || step === 'repair'
    ? '<div class="edit"><code>' + e(l.edit[step === 'change' ? 0 : 1]) + '</code><span>→</span><code>' +
      e(l.edit[step === 'change' ? 1 : 0]) + '</code></div>' : ''
  const main = busy ? button('cancel', 'Cancel check', true) : blocked ? button('source', 'Return to source', true)
    : step ? button(step, actions(l)[step]) : button('next', 'Next · ' + state.next) + button('again', 'Start again', true)
  const extra = !busy && !blocked && l.id === 'blood' && done === steps.length && result?.operation !== 'reserved'
    ? button('reserved', 'Try reserved', true) : ''
  const question = result?.operation === 'reserved' ? result.statement : step === 'witness' ? l.why : l.question
  const given = result?.operation === 'reserved' ? 'A string passed to reserved. The index claim covers only next.' : l.given
  return `<!doctype html>
  <html lang="en"><head><meta charset="utf-8">
  <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'nonce-${nonce}'; script-src 'nonce-${nonce}'">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <style nonce="${nonce}">${css}</style></head><body>
  <header><span>ROX &nbsp; / &nbsp; ${e(l.language)}</span><span>${done} of ${steps.length} complete</span></header>
  <nav aria-label="Progress">${bars}</nav>
  <div class="row"><h1>${e(l.title)}</h1></div>
  <p class="question">${e(question)}</p>
  <div class="intro"><span class="label">Given</span>${e(given)}</div>
  ${status}
  ${!busy && !blocked && prompt ? '<section><span class="label">' + e(prompt.title) + '</span><p>' + e(prompt.text) + '</p>' + edit + '</section>' : ''}
  <div class="actions">${main}${extra}</div>
  ${result && !busy && !blocked && !error ? '<details><summary>Statement and assumptions</summary><pre>' +
      e([result.statement, ...result.given].join('\n\n')) + '</pre></details>' : ''}
  <footer><span>${e(l.engine)}</span><span class="tag">${e(result?.operation === 'reserved' ? 'ring.reserved' : l.claim)}</span></footer>
  <p class="hint">${e(l.scope)}</p>
  <script nonce="${nonce}">
    const vscode = acquireVsCodeApi()
    for (const button of document.querySelectorAll('button')) button.addEventListener('click', () => {
      vscode.postMessage({action: button.dataset.action})
    })
  </script></body></html>`
}
