# Predictions, written before the first check

"Doesn't panic" means proved with only the generated default tactic.

| Function | Safe | Doesn't panic | Why |
|---|---|---|---|
| clamp_percent, is_leap_year, largest, checksum, gcd, fahrenheit, area | yes | yes | Nothing can fail |
| latest, first_word, parse_port, count_vowels | yes | yes | Only library calls |
| withdraw, swap_ends | yes | yes | A branch rules the panic out |
| word_counts | yes | no | The count could overflow as far as the proof knows |
| average | yes | no | The sum is bounded only through the slice's length |
| find_sorted, reverse | yes | no | Need a loop invariant |
| midpoint | yes | no | Really panics if `high < low` |
| deposit | yes | no | Really overflows |
| first_byte | no | no | `unsafe` needs a proof, though the branch may be enough |

Safe: 19 of 20. Doesn't panic: 13 of 20.
