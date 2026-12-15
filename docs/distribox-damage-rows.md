# Shorter damage rows for Distribox

On a replay of 114 QEMU desktop updates, Gliss used **1.5% less CPU for damage tracking through H.264 compression**. Mean time per update fell from 4.368 to 4.301 ms, taking the median of 12 paired runs. The PR used less CPU in 11 pairs. Scrolling improved in all 12, from 4.948 to 4.772 ms per update (3.6%).

The comparison starts at Gliss master `93a52d07`, which already includes the [November framebuffer optimizations](distribox-frame-processing.md). Distribox still pins Gliss beta.3. We used the launch settings from the local Distribox checkout at `56dd937c` with its environment overrides, 1920×1080 at 30 fps, an 8 Mbit/s H.264 target and eight frames in flight.

## What changed

Gliss marks the parts of a framebuffer that need to be copied or converted to I420. Previously a one-pixel change marked a 64×64 tile. A 64×16 tile cuts that work from 4,096 to 1,024 pixels and still gives the AVX2 converter a full 64-pixel row. A 1080p screen needs 30×68 tiles, which fit in the existing 2,048-bit mask. Gliss now reads up to 64 tile flags at once and skips clean runs, including when a row crosses a word boundary.

The public `DAMAGE_TILE` constant remains 64 and gives the width and maximum height. Callers should use the position and height returned by `Damage::for_each_span`. A row can now start at a multiple of 16. Displays that cannot fit the finer grid retain 64-pixel rows, including 4K. Oversized grids still use full-frame updates.

![CPU per update and pixels avoided for each desktop activity](../benchmarks/distribox-damage-rows.png)

## How much work changed

The chart isolates rectangle marking and I420 preparation. Each sample cycles four synthetic RGBA buffers over the same QEMU rectangles. The score is the geometric mean of the five activity times, giving each equal weight. The separate compression replay writes only inside each rectangle, times marking through packet creation and weights each update equally. The two percentages measure different work.

| Activity | Updates | CPU including compression, ms/update | Pairs using less CPU |
| --- | ---: | ---: | ---: |
| Typing | 6 | 3.815 → 3.782 | 6/12 |
| Terminal scroll | 32 | 4.948 → 4.772 | 12/12 |
| Window drag | 32 | 4.096 → 4.050 | 10/12 |
| Video region | 32 | 3.796 → 3.768 | 7/12 |
| Page turns | 12 | 5.474 → 5.423 | 9/12 |

Both builds produced the same 563,247 bytes of H.264 packets, including a forced reset. Each packet also matched an independent full-frame encode. A separate socket replay measured **0.4% more** RFB reader CPU, 324.9 → 326.2 µs per update across eight pairs. The reader also marks damage, so adding its time to the compression replay would count that work twice.

## Through both Distribox relays

A diskless QEMU/KVM guest streamed through Gliss and the two local Distribox forwarding functions in separate Uvicorn processes. Chromium decoded in software. Each build served its own viewer. These runs exclude the React shell, nginx, TLS and WAN delay. Gliss CPU comes from the Linux process clock. Input latency runs from a key or pointer event to the corresponding marker appearing on Canvas.

| Activity | Gliss CPU, ms/painted frame | Distinct motion fps | Input to Canvas, p50 ms |
| --- | ---: | ---: | ---: |
| Typing | 2.576 → 2.551 | — | 21.9 → 21.8 |
| Terminal scroll | 2.783 → 2.784 | 30.1 → 30.0 | 35.1 → 36.3 |
| Window drag | 2.621 → 2.644 | 30.0 → 30.0 | 35.8 → 35.8 |
| Video region | 3.267 → 3.263 | 30.0 → 30.0 | — |
| Page turns | 6.888 → 6.716 | — | 42.3 → 42.4 |

The table gives medians of three paired rounds for scrolling, video and page turns, and five for typing and dragging. The first three pairs showed 6.4% more CPU for typing and 4.0% more for dragging. Some sessions overlapped other tests, and one PR drag sent 444 of the planned 480 positions. We repeated those two activities for two pairs without other benchmark work, keeping all samples. The combined medians show 1.0% less CPU for typing and 0.9% more for dragging. The guest markers accounted for all 242 key probes and 4,764 sent drag positions. Both builds used zero measured server CPU in every five-second idle window.

Each live session captures different guest updates. For example, the median scrolling stream went from 0.87 to 1.01 Mbit/s. The live results do not establish an overall CPU or latency improvement. The deterministic replays provide the clearer estimate of the change in Gliss itself.

## Measurement details

The host was a shared Intel Core i5-13600KF running Linux with Rust 1.100.0. All comparisons reversed order each round. The native replays measured thread CPU time. The preparation replay ran on a performance core and the compression and socket replays ran on efficiency cores. Absolute times between replays are not directly comparable. The first preparation comparison overlapped a build. It measured 49.75 → 32.62 µs, but even its unchanged full-frame control varied by 4.5%. The chart uses the repeat after the live suite finished. The control then measured 378.6 → 379.2 µs (+0.2%). Both comparisons are in the archive.

The selection run kept the 64×16 grid with row masks (45.19 → 30.01 µs). A 32×32 grid scored 32.84 µs, a single-tile marking shortcut 30.25 µs and a scanner that skipped empty words 29.43 µs. The last missed the 0.6 µs minimum gain. The chart uses a separate eight-pair comparison, with the aggregate improving in all eight.

[Raw comparisons, replay drivers and reproduction instructions](../benchmarks/distribox-damage-rows-2026-12-14.tar.gz)
