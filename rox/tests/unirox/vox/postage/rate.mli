val valid : int -> bool
val standard : int -> int -> bool
val quote : int -> int [@@vox.requires valid] [@@vox.ensures standard]
