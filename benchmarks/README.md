# Measurements

[Encoding only what changed](../docs/distribox-static-macroblocks.md) compares
H.264 encoding CPU with and without reusing results for unchanged macroblocks,
in a replay and through both Distribox relays. The
[December 24 archive](distribox-static-macroblocks-2026-12-24.tar.gz) includes
the replay, raw samples and chart generator.

[Where Distribox waited for a frame](../docs/distribox-latency.md) measures
mouse input through Chromium, both relays and QEMU to Canvas. The
[latency archive](distribox-latency-2026-12-14.tar.gz) includes the raw samples,
profiling code, replay drivers and chart generator.

[Shorter damage rows for Distribox](../docs/distribox-damage-rows.md) compares
rectangle marking, I420 preparation, H.264 compression and live streaming.
The [December 14 archive](distribox-damage-rows-2026-12-14.tar.gz) includes
the rectangle traces, runners, raw samples and chart generator.

The November 27 archive contains six paired native replays, the QEMU rectangle
fixtures, and before/after runs through both Distribox relays at 8 and 2 Mbit/s.
It includes the replay drivers and chart generator.
[Archive](distribox-frame-processing-2026-11-27.tar.gz) · [Report](../docs/distribox-frame-processing.md)

[distribox-round2-2026-11-21.json.gz](distribox-round2-2026-11-21.json.gz)
contains the four-round 8 Mbit/s and three-round 2 Mbit/s two-relay ABBA
comparisons, the three-round 1 Mbit/s emulated WAN ABBA comparison, the
hill-climb history and scorer, and the relay driver used to reproduce them.
See [Round-2 Distribox CPU and latency optimizations](../docs/distribox-performance-round2.md).

[distribox-rfb-reads-2026-11-21.json.gz](distribox-rfb-reads-2026-11-21.json.gz)
contains the four-round comparison through Distribox’s Python relays, the socket
read counts, the hill-climb samples and the fixtures used to reproduce them.
See [Buffering QEMU framebuffer reads](../docs/distribox-rfb-reads.md).

[distribox-path-2026-11-11.json.gz](distribox-path-2026-11-11.json.gz) holds the real-QEMU comparison described in [the Distribox path notes](../docs/distribox-path.md): every raw sample of the final three-build run, the per-step ablation summaries, the hill-climb session record and its evaluator. Inspect it with `gzip -dc benchmarks/distribox-path-2026-11-11.json.gz | python3 -m json.tool | less`.

[wan-path-2026-11-12.json.gz](wan-path-2026-11-12.json.gz) holds the comparison behind an emulated WAN described in [the WAN notes](../docs/wan-path.md): every metric of the eight-link run, the hill-climb session record and its evaluator.

[`scripts/bench-distribox-path.mjs`](../scripts/bench-distribox-path.mjs) runs both benchmarks; the [development guide](../docs/development.md#distribox-path-benchmark) lists what it needs. Results for earlier, retired code paths remain at tag `v0.1.0-alpha.9`, as [the benchmark page](../docs/benchmarks.md) says.
