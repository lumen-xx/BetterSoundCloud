# iced_wgpu 0.14.0 with one change

This is [iced_wgpu](https://crates.io/crates/iced_wgpu) 0.14.0 by Héctor Ramón and the Iced
contributors, under the MIT license.

The only change is in `src/window/compositor.rs`: the window's image may also be copied from,
where the system allows it. `src/widgets/frost.rs` needs that to blur what lies behind the
player bar.
