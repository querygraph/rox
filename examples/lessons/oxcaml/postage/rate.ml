let valid subtotal = 0 <= subtotal

let standard subtotal fee =
  if subtotal >= 5000 then fee = 0 else fee = 499

let quote subtotal =
  if subtotal < 5000 then 499 else 0
  [@@vox.requires valid]
  [@@vox.ensures standard]
