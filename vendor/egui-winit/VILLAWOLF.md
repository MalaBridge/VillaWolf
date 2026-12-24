This is egui-winit 0.31.1 (https://github.com/emilk/egui, MIT or Apache-2.0) with one change in
`src/lib.rs`: keys on the number pad are reported with their own `physical_key` (F20 to F35, see
`number_pad`), because egui itself has no way to tell them from the digits above the letters.
`src/keypad.rs` in VillaWolf reads them. Everything else is as published.
