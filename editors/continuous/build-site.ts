// Render the pages that share their text with the book and the film.
import assert from 'node:assert/strict'
import {execFileSync} from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import {read, root, sha256, version} from './release-editor.ts'
import {sections} from './lesson-setup.ts'

const site = path.join(root, 'site')
const check = process.argv.includes('--check')
const source = read(path.join(root, 'INSTALL.md'))
const guide = read(path.join(root, 'GUIDE.md'))
assert.equal(guide.split(source).length, 2, 'Update the installation chapter in GUIDE.md')
const index = read(path.join(site, 'index.html'))
const escape = (text: string) => text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;')

function page(file: string, title: string, prefix: string, contents: string, origin: string) {
  const body = `<!doctype html>
<!-- Generated with editors/continuous/build-site.ts. Source SHA-256 ${sha256(origin)} -->
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>${title} · Rox</title>
  <meta name="theme-color" content="#081c2a">
  <link rel="canonical" href="https://querygraph.github.io/rox/${file}">
  <link rel="icon" type="image/svg+xml" href="${prefix}rox-mark.svg">
  <link rel="stylesheet" href="${prefix}style.css">
</head>
<body>
<a class="skip" href="#content">Skip to the text</a>
<header>
  <nav class="wrap bar" aria-label="Main">
    <a class="brand" href="${prefix || './'}"><img src="${prefix}rox-logo.svg" width="42" height="42" alt="">Rox</a>
    <a href="${prefix || './'}#lessons">Lessons</a>
    <a href="${prefix || './'}#film">Film</a>
    <a href="${prefix || './'}#files">Downloads</a>
  </nav>
</header>
<main class="wrap reading tools">
${contents}
</main>
<footer>
  <div class="wrap">
    <p><a href="${prefix || './'}">← Back to Rox</a></p>
    <a href="https://github.com/querygraph/rox/blob/v${version}/GUIDE.md">The Rox Guide</a>
    <a href="https://github.com/querygraph/rox">GitHub</a>
  </div>
</footer>
</body>
</html>
`
  const out = path.join(site, file)
  if (check) assert.equal(read(out), body, 'Regenerate ' + file)
  else fs.writeFileSync(out, body)
  console.log(file, sha256(body))
}

const rendered = execFileSync('pandoc', ['-f', 'gfm', '-t', 'html5', '--wrap=none', '--syntax-highlighting=none'], {
  input: source, encoding: 'utf8'
}).trimEnd()
const headings = [...rendered.matchAll(/<h2 id="([^"]+)">([^<]+)<\/h2>/g)]
assert.deepEqual(headings.map(m => m[2]), Object.values(sections))
for (const [, id] of headings) assert.ok(rendered.includes('href="#' + id + '"'), id)
for (const [, id] of index.matchAll(/href="install\.html#([^"]+)"/g)) assert.ok(headings.some(m => m[1] === id), id)
const nav = (label: string, links: string[]) =>
  '<nav class="index" aria-label="On this page">\n  <p class="label">' + label + '</p>\n  ' + links.join('\n  ') + '\n</nav>'
page('install.html', 'Install the four toolchains', '',
  nav('Install', headings.map(([, id, text]) => '<a href="#' + id + '">' + text + '</a>'))
  + '\n<article id="content">\n' + rendered + '\n</article>', source)

const captions = read(path.join(site, 'film/rox.vtt'))
const [header, ...blocks] = captions.trim().split(/\r?\n\r?\n/)
assert.equal(header, 'WEBVTT')
const time = (clock: string) => clock.split(':').reduce((elapsed, n) => elapsed * 60 + Number(n), 0)
const lessons = [...index.matchAll(/data-play="([\d.]+)"[^>]+aria-label="Watch (.+?) at /g)]
assert.equal(lessons.length, 4)
const chapters = new Map<number, string>(lessons.map(([, start, title]) => [Number(start), title]))
chapters.set(0.28, 'Introduction')
chapters.set(232.12, 'What the proof covers')
const anchors: string[] = []
const transcript: string[] = ['<article id="content" class="transcript">', '<h1>Rox film transcript</h1>',
  '<p>Each time opens the film at the corresponding sentence. <a href="rox.vtt" download>Download English captions</a>.</p>']
let last = 0
for (const block of blocks) {
  const [timing, ...text] = block.split(/\r?\n/)
  const [from, to] = timing.split(' --> ')
  const start = time(from), end = time(to)
  assert.ok(start >= last && end > start && text.length, 'Check caption ' + timing)
  last = end
  const chapter = chapters.get(start)
  if (chapter) {
    const id = 'at-' + Math.floor(start)
    anchors.push('<a href="#' + id + '">' + chapter + '</a>')
    transcript.push('<h2 id="' + id + '">' + chapter + '</h2>')
  }
  transcript.push('<p><a href="rox.mp4#t=' + start + '"><time datetime="PT' + start + 'S">' + from.slice(4, 8)
    + '</time></a> <span>' + escape(text.join(' ')) + '</span></p>')
}
assert.equal(anchors.length, chapters.size, 'Align the film chapters and the four lesson links with the new captions')
const seconds = Math.ceil(last)
assert.ok(index.includes('<small>' + Math.floor(seconds / 60) + ':' + String(seconds % 60).padStart(2, '0') + '</small>'))
transcript.push('</article>')
page('film/transcript.html', 'Film transcript', '../', nav('Film', anchors) + '\n' + transcript.join('\n'), captions)
