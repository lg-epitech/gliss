# Where Distribox waited for a frame

Median mouse-to-Canvas latency fell **31.9%, from 50.4 to 34.3 ms**, in four paired window drags through both Distribox relays. The 95th percentile fell from 83.6 to 66.6 ms. The final build (`a62908a6`) was faster in every pair against master (`93a52d07`). Both delivered about 30 distinct frames per second.

![Gliss latency changes measured through both relays and in isolated replays](../benchmarks/distribox-latency.png)

The three comparisons measure different parts of the path. Their savings cannot be added. We used the Distribox checkout at `56dd937c` with its local settings, H.264 at 1920×1080, a 30 fps cap, 8 Mbit/s target, one viewer and eight frames in flight. Its Python package is still pinned to beta.3. Our baseline is newer and includes the November framebuffer improvements.

## What took time

In a 3,181-sample Linux CPU profile of Gliss during scrolling, dragging and video, OpenH264 spent 6.4% of samples in a frame-difference loop, 5.9% in a transform and 4.2% in quantization. Gliss's RGBA conversion accounted for 2.8%. The profiler sampled instruction addresses and matched them to nearby symbols. About 12% were outside the executable. The [damage replay](distribox-damage-rows.md) found a 32% reduction in preparation CPU and a 1.5% reduction when compression was included.

We tried OpenH264 background detection, screen mode, AVX2 assembly, different C++ visibility flags and Clang. Background detection and screen mode used more CPU and changed the output. The compiler trials gave inconsistent or small gains. For example, disabling semantic interposition took 4.381 → 4.351 ms per frame over 12 pairs and won eight. We kept the existing toolchain and codec settings.

## Starting the encoder

A frame whose deadline had already arrived still went through Tokio's millisecond timer. Gliss now checks the clock first. Future deadlines still wait, the frame cap still applies and Gliss rechecks the link before starting work.

We compared the first PR revision (`3dd0b113`) with the scheduler change alone (`3a5b1cfa`). With stream stats enabled, two sessions per build reported 1,740 and 1,741 encodes respectively. The means include startup, scene changes and any intentional pacing waits.

| Server timing per frame | Before | After |
| --- | ---: | ---: |
| Capture publication to encoder start | 1.071 ms | 0.018 ms |
| Of that, waiting for a worker | 0.009 ms | 0.010 ms |
| Encoding, elapsed | 2.594 ms | 2.751 ms |
| Encoding, CPU | 2.583 ms | 2.734 ms |
| WebSocket write | 0.018 ms | 0.016 ms |
| Enqueue to browser ACK | 8.969 ms | 8.993 ms |

This reduced waiting. The live encoder used 5.8% more CPU per frame in these sessions. The guest supplied different frames each time, and some sessions overlapped other tests. A separate 96×64 mock RFB source sent updates 41 ms apart. Across four release pairs the median run's mean wait fell from 1.105 to 0.043 ms. Median key-send to packet-return time fell from 2.10 to 0.95 ms. Each run checked 42 responses and the initial frame.

## Delivering pointer motion

Distribox imports Gliss's browser client. On supporting browsers the client listens for raw pointer updates, which can arrive before the browser batches ordinary movement for the next paint. Other browsers use `pointermove`. The client sends the first position immediately and retains only the latest pending position per animation frame. A button or wheel event supersedes pending motion. Blur and disconnect clear it.

We replayed the same 114 H.264 packets at 30 fps in Chromium while injecting trusted mouse events. These timings run from the injected event timestamp to a local WebSocket send recorder. They exclude transport, guest and return latency. The table shows medians across five pairs with different start phases. Only positions actually sent have a send time.

| Motion | Median delay, ms | p95 delay, ms | Messages per run |
| --- | ---: | ---: | ---: |
| Isolated | 2.1 → 0.6 | 18.5 → 2.9 | 18 → 18 |
| 60 Hz | 11.1 → 0.5 | 14.0 → 0.6 | 72 → 72 |
| 120 Hz | 7.6 → 3.4 | 12.1 → 4.3 | 72 → 74 |
| Eight short bursts | 1.4 → 1.1 | 13.5 → 12.3 | 21 → 30 |

The first sample of a burst can add a message. The timing also depends on when input arrives relative to paint. In an earlier fixed-delay run at 120 Hz, median delay rose from 2.2 to 3.2 ms while p95 fell from 6.5 to 4.1 ms. The two sets of runs checked ordering, final coordinates and decoder errors.

## Measuring a complete drag

The original drag driver called the client's send method directly. The new comparison injected 480 mouse moves at 60 Hz through Chromium for each drag. The browser displayed the guest at native resolution. Each guest marker identifies a position by its unique x coordinate. The timer stops at the first Canvas submission showing that position or a later one, so coalesced moves count as answered when the window passes them.

| Metric | Master | Final |
| --- | ---: | ---: |
| Mouse event to client send, median | 16.16 ms | 0.68 ms |
| Mouse event to Canvas, median | 50.4 ms | 34.3 ms |
| Mouse event to Canvas, p95 | 83.6 ms | 66.6 ms |
| Gliss CPU per painted frame | 2.582 ms | 2.618 ms |
| All processes, CPU per painted frame | 15.20 ms | 14.73 ms |
| Media traffic | 1.41 Mbit/s | 1.24 Mbit/s |

Values are medians of four runs per build. All 3,840 injected positions were accounted for. Master sent 1,918 motion messages and the final build sent 1,920. Total CPU across Gliss, Chromium, QEMU and both relays fell 3.1% per painted frame. Gliss alone used 1.4% more. These results apply to the tested input cadence and browser. The browser's alignment of mouse events with paint explains much of the gain, so different browsers, refresh rates and input devices can change its size.

Both Uvicorn processes ran the local Distribox forwarding functions. The diskless QEMU/KVM guest used virtio graphics and Chromium used software decoding. The fixture used loopback with substituted login and launch routes. It excludes the React shell, TLS, nginx, WAN delays and physical scanout. Measurements used an Intel i5-13600KF, Linux 7.3.6, Rust 1.100.0 and Chromium 159. The two builds alternated order each round.

[Raw data, profiling code, browser replays and reproduction instructions](../benchmarks/distribox-latency-2026-12-14.tar.gz)
