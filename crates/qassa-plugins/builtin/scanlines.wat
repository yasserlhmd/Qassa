(module
  (memory (export "memory") 1)
  (global $heap (mut i32) (i32.const 1024))
  (func (export "qassa_alloc") (param $n i32) (result i32) (local $p i32)
    (local.set $p (global.get $heap))
    (global.set $heap (i32.add (global.get $heap) (local.get $n)))
    (block $done (loop $more
      (br_if $done (i32.le_u (global.get $heap) (i32.shl (memory.size) (i32.const 16))))
      (drop (memory.grow (i32.const 1)))
      (br $more)))
    (local.get $p))
  (func (export "qassa_video") (param $ptr i32) (param $w i32) (param $h i32) (param $ms i32) (param $params i32) (param $n i32)
    (local $keep i32) (local $size i32) (local $y i32) (local $p i32) (local $end i32)
    ;; keep = (1 - amount) * 256
    (local.set $keep (i32.trunc_f32_u (f32.mul (f32.sub (f32.const 1) (f32.load (local.get $params))) (f32.const 256))))
    (local.set $size (i32.trunc_f32_u (f32.load (i32.add (local.get $params) (i32.const 4)))))
    (if (i32.lt_u (local.get $size) (i32.const 1)) (then (local.set $size (i32.const 1))))
    (local.set $y (i32.const 0))
    (block $done (loop $rows
      (br_if $done (i32.ge_u (local.get $y) (local.get $h)))
      (if (i32.and (i32.div_u (local.get $y) (local.get $size)) (i32.const 1)) (then
        (local.set $p (i32.add (local.get $ptr) (i32.shl (i32.mul (local.get $y) (local.get $w)) (i32.const 2))))
        (local.set $end (i32.add (local.get $p) (i32.shl (local.get $w) (i32.const 2))))
        (block $rdone (loop $px
          (br_if $rdone (i32.ge_u (local.get $p) (local.get $end)))
          (i32.store8 (local.get $p) (i32.shr_u (i32.mul (i32.load8_u (local.get $p)) (local.get $keep)) (i32.const 8)))
          (i32.store8 offset=1 (local.get $p) (i32.shr_u (i32.mul (i32.load8_u offset=1 (local.get $p)) (local.get $keep)) (i32.const 8)))
          (i32.store8 offset=2 (local.get $p) (i32.shr_u (i32.mul (i32.load8_u offset=2 (local.get $p)) (local.get $keep)) (i32.const 8)))
          (local.set $p (i32.add (local.get $p) (i32.const 4)))
          (br $px)))))
      (local.set $y (i32.add (local.get $y) (i32.const 1)))
      (br $rows)))))
