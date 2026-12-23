'use strict'

// The five verdicts, and how an editor shows each. COMMON.md says what they mean.
const verdicts = {
  proved: {icon: 'verified-filled'},
  partial: {icon: 'warning'},
  refuted: {icon: 'error'},
  open: {icon: 'circle-slash'},
  unknown: {icon: 'question'}
}

// Refuse what an adapter gives unless every part of it has a known meaning.
function checked(result, id) {
  for (const [name, found] of Object.entries(result.functions)) {
    if (!Object.hasOwn(verdicts, found.verdict) || typeof found.sentence !== 'string') throw Error('There is no clear verdict for ' + name + '.')
  }
  if (!Object.hasOwn(result.functions, id)) throw Error('The check gave no verdict for ' + id + '.')
  return result
}

module.exports = {verdicts, checked}
