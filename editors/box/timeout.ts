// Box records a stopped kernel as an unanswered check. Translate only its
// diagnostic, leaving the verdict, evidence and other reasons unchanged.
export function boxTimeout(message: unknown): string | undefined {
  if (typeof message !== 'string') return
  const hit = /(?:^|[\s/:·])docker exceeded ([0-9]{1,20}) seconds(?=$|[.,:)\s"]|\\n)/.exec(message)
  if (!hit) return
  return 'The check was stopped after ' + hit[1] + ' seconds, so nothing is said about this claim. Try again when the computer is less busy.'
}
