# Spike S7: pipeline editor prototype (Vue Flow)

Graph (Vue Flow) and list views over one library-free editor model, with shared keyboard
handling, cycle-safe connect, undo/redo and dagre auto-layout. Benchmarked at 8/50/200 stages
in headless system Chrome, with and without 4x CPU throttling.

```sh
npx pnpm@12 install && npx pnpm@12 build
node bench/bench.mjs /tmp/s7-shots
```
