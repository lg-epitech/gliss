# Encoding only what changed

Typing one character touches about 17 of the 8,160 blocks in a 1080p frame, and Gliss still spent 3.8 ms of CPU encoding it. It now spends **1.9 ms, 49% less**. Across typing, scrolling, dragging, video and page turns the replay needs **31% less CPU** (geometric mean, 5.48 → 3.80 ms per update). The packets are byte for byte the same.

![CPU per update and per live frame before and after, and how many macroblocks the encoder still works on](../benchmarks/distribox-static-macroblocks.png)

The comparison is Gliss master `cc73fe99` (beta.4, which Distribox pins at `7423692`) against `1c263344`, with the local Distribox launch settings: 1920×1080 at 30 fps, an 8 Mbit/s H.264 target and eight frames in flight.

## What changed

H.264 divides a 1080p frame into 8,160 macroblocks of 16×16 pixels. For every one of them OpenH264 compared the source with the previous picture, predicted it, compared that with the source and often ran a transform, only to conclude that nothing needed coding. Gliss already knew which macroblocks had been written since the last frame but had no way to say so.

OpenH264 calls two function tables that Gliss can now stand in for, in [`static_skip.cpp`](../crates/gliss-video/native/static_skip.cpp). One supplies the picture difference that rate control uses, which is zero wherever nothing was written. The other is asked first about each macroblock. It answers from an earlier frame when the encoder would have repeated the same steps on the same pixels, and otherwise leaves the macroblock to OpenH264.

An earlier answer stays valid in three cases:

- The skipped macroblock's difference from its reference is remembered, because neither side changed.
- If the residual quantized to nothing at one quantizer, it does so at every higher one. OpenH264's quantizer thresholds never decrease from QP 3 up, and Gliss uses 28 to 46.
- If intra prediction lost to skipping, it loses again while the neighbouring pixels it reads are the same and its bits cost at least as much.

While typing, 92% of macroblocks are now answered this way. Of the other 650 per frame, 17 were written and go straight to OpenH264, and the rest are tested for skipping again, mostly because rate control moved to a finer quantizer. Page turns change much more of the screen, and 54% are answered.

## Replay

The replay draws text at 1080p and redraws recorded QEMU rectangles, timing damage marking through the finished packet. It also lowers and raises the bitrate and forces a keyframe. Values are medians of 12 pairs with the order reversed each time.

| Activity | Efficiency core, ms/update | Change | Performance core, ms/update | Change | Pairs using less CPU |
| --- | ---: | ---: | ---: | ---: | ---: |
| Typing | 3.79 → 1.91 | -49% | 2.30 → 1.29 | -44% | 24/24 |
| Terminal scroll | 6.70 → 5.48 | -18% | 4.55 → 3.74 | -18% | 23/24 |
| Window drag | 4.99 → 3.41 | -32% | 3.10 → 2.25 | -27% | 24/24 |
| Video region | 4.80 → 3.12 | -35% | 2.93 → 2.03 | -31% | 24/24 |
| Page turns | 8.13 → 7.04 | -13% | 5.34 → 4.74 | -11% | 23/24 |

Both builds produced the same hash over all 1,200 packets.

## Through both Distribox relays

A diskless QEMU guest streamed through Gliss and Distribox's two forwarding functions into Chromium, five pairs per activity.

| Activity | Gliss CPU, ms/painted frame | Change | All processes, ms/painted frame | Input to Canvas, p50 ms |
| --- | ---: | ---: | ---: | ---: |
| Typing | 3.40 → 2.54 | -25% | 24.7 → 25.1 | 20.9 → 19.6 |
| Terminal scroll | 2.87 → 2.21 | -23% | 17.6 → 16.6 | 32.7 → 36.4 |
| Window drag | 2.68 → 1.80 | -33% | 18.0 → 16.8 | 35.8 → 35.7 |
| Video region | 3.36 → 2.43 | -28% | 16.2 → 15.1 | — |
| Page turns | 8.02 → 6.87 | -14% | 37.6 → 32.7 | 41.6 → 41.1 |

Moving content stayed at 30 distinct frames per second and every key and drag position was accounted for. A typing session paints eight frames in nine seconds, so its total across all processes, counted in 10 ms steps, says little.

Keys pressed while scrolling looked slower, in four of the five pairs. Each session has only 15 of them, so we repeated that activity for 15 rounds and added a second copy of master as a control:

| Scrolling, 15 rounds | Master | Changed | Master again |
| --- | ---: | ---: | ---: |
| Key to Canvas, mean ms | 35.2 | 30.8 | 30.6 |
| Key to Canvas, p50 ms | 30.1 | 28.4 | 28.4 |
| Key to Canvas, p95 ms | 51.4 | 45.3 | 48.3 |
| Gliss CPU, ms/painted frame | 2.91 | 2.28 | 2.87 |

The two copies of master differ from each other as much as from the change. We found no latency cost and claim no latency gain. Gliss used less CPU in all 15 rounds.

## What is left

OpenH264 copies the whole 3 MB source picture every frame and offers no way to pass a part of it. In a 2,708-sample profile of typing, 16% of samples were outside the executable, mostly in that copy. The rest is bookkeeping for each macroblock and coding the pixels that did change. Treating damaged macroblocks with equal pixels as unchanged gained 0.6%, under the 3% needed to keep an experiment, and was dropped.

The hooks read OpenH264's internal structures, so the crate compiles them against the headers of the exact version it pins. A new version needs the tests in `gliss-video` to pass again. They compare 2,250 random frames at five sizes with plain OpenH264; a longer run of 60,000 also matched.

## Measurement details

The host was a shared Intel Core i5-13600KF running Linux. Another job kept several cores busy during the replay, which used thread CPU time on a core that job was not using. The first live comparison ran while its load faded. Efficiency and performance core times are not comparable with earlier reports, whose replay drew gradients instead of text.

[Raw comparisons, replay drivers and reproduction instructions](../benchmarks/distribox-static-macroblocks-2026-12-24.tar.gz)
