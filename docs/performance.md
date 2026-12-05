# Performance toolkit

`sapi-perf` is the part of SAPI a performance mod can lean on today. It is plain arithmetic: no game calls, no
allocation, no locks. **It is not wired to the game yet**, and nothing here has been measured on a phone.

## What a lower resolution can and cannot do

A frame costs about `max(cpu, gpu)` when the two overlap. The resolution scale changes only the GPU part, in proportion
to the pixel count (the square of the scale). So:

- GPU-bound game: a lower scale raises FPS, roughly `fps ∝ 1 / scale²`.
- CPU-bound game: a lower scale changes nothing. The ceiling is `1000 / cpu_ms`, whatever the resolution.

Drawing at 100% and getting the frame rate of 1% is therefore not possible: at 1% the game would be CPU-bound, and at
100% the GPU still has to shade every pixel. What can be done is to cut the cost of those pixels and of the CPU work, and
to spend resolution only where the GPU is the limit. Starling's own minimum scale is 25% in code.

## What is in the crate

| Item | Purpose |
| --- | --- |
| `FrameWindow<N>` | The last `N` frames in a fixed array: mean, p95/p99, FPS |
| `classify` | Reads CPU and GPU time and says `Gpu`, `Cpu`, `Waiting` or `Unknown` |
| `projected_frame_ms`, `fps_ceiling` | What a scale change can and cannot buy |
| `Governor` | Picks a scale to hold a target FPS, with floor, ceiling, step limits, settle wait and headroom. It does not lower the scale when the game is CPU-bound |

Twelve deterministic tests simulate a game whose GPU time follows the pixel count and check that the governor settles,
does not hunt, keeps full resolution when CPU-bound, respects the floor and recovers when the load drops.

## Where it would connect in Starling v0.9.0 (verified paths, not built)

- `horizon_client::game::frame_autotune::world_scale(&Graphics, &DynamicResolution) -> u32`, an open mixin target, is the
  place to return the governor's scale.
- Hooks `render_frame_pre` and `render_frame_post` (with `elapsed`) feed the window; `framerate_limit` and
  `block_entity_view_distance` are further levers.
- Open targets under `entity_culling`, `occlusion_culling` and `upload_pace` cut CPU and GPU work. The mesher and most of
  the render crate are closed to mixins unless Starling marks them `#[replaceable]` (see [injection.md](injection.md)).

Mixins are native only and tied to one exact game build.

## Not done

- No wiring, so no FPS or memory gain exists yet.
- Starling reports no GPU time through the mod API that I have verified, so on that build the governor often has only
  CPU and frame time and will report `Unknown` instead of guessing the GPU is the limit.
- A culling, upload-pacing or memory layer is not written.
