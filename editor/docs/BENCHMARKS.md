# Benchmarks

Numbers from one computer, with the commands to repeat them. Read them as "this is how it behaved there".

**Computer:** Apple M1 Max, 32 GB, macOS 27.0.1, on mains power. **Editor:** release build 0.1.0. **Date:** 24 December 2026.
**Calm** means that nothing was started for the test. Other programs kept running, with a load average between 5 and 8 on ten cores.
**Busy** means that `--load` kept all ten cores and the graphics processor at work with something else for the whole test.

**Not measured:** other computers, Windows and Linux, memory of the graphics processor, tokens and working time of a language model.

## Export

The film is 2 minutes 24 seconds long: 1080p60 footage with a keyframe every four seconds, a picture in picture from a recording with a variable frame rate, ducked music,
narration, titles and captions.

```sh
node bench/fixture.mjs /tmp/footage
node bench/run.mjs target/release/takefoundry /tmp/footage /tmp/run            # add --load for a busy computer
```

| Calm | Length | Time | Frames per second | Memory | File |
| --- | --- | --- | --- | --- | --- |
| 1080p, 60 fps, H.264 | 144 s | 25.1 s | 344 | 284 MB | 183 MB |
| 9:16, 60 fps, H.264 | 40 s | 6.9 s | 348 | 334 MB | 38 MB |
| 1080p, 120 fps, H.264 | 20 s | 7.1 s | 340 | 351 MB | 30 MB |
| 4K, 60 fps, HEVC | 20 s | 12.0 s | 100 | 550 MB | 41 MB |
| 4K, 120 fps, HEVC | 10 s | 11.9 s | 100 | 583 MB | 22 MB |
| 1080p, 60 fps, ProRes 422 | 20 s | 2.4 s | 501 | 440 MB | 706 MB |

| Busy | Length | Time | Frames per second | Memory |
| --- | --- | --- | --- | --- |
| 1080p, 60 fps, H.264 | 144 s | 56.9 s | 152 | 397 MB |
| 9:16, 60 fps, H.264 | 40 s | 15.7 s | 153 | 385 MB |

Free space on the disk fell by the size of the finished film and nothing else. The hardware encoder sets the pace on a calm computer. When another program was encoding video at the same time,
the first film took 38 s.

### Into a size limit

`film_compress` on finished films, 25 December 2026, with other work on the computer. Both fitted at the first try. The encoder goes over the film twice.

| Film | Limit | Result | Time | Memory |
| --- | --- | --- | --- | --- |
| 1080p, 24 fps, 320 s, 8162 MB with heavy grain | 512 MB | 504.1 MB | 119 s | 264 MB |
| 720p, 24 fps, 45 s, 89.4 MB | 15 MB | 14.6 MB | 6.7 s | not measured |

## Waiting for an answer

What an assistant waits for when it calls a tool over MCP. Fifty edits, twelve looks at random places, median and worst.

| | Calm | Busy |
| --- | --- | --- |
| Read 20 seconds of the timeline | 0.1 and 0.4 ms | 0.3 and 2.4 ms |
| One edit | 0.2 and 4.4 ms | 0.8 and 6.4 ms |
| Fifty changes in one step | 4 and 5 ms | 6 and 11 ms |
| See one frame anywhere in the film | 90 and 161 ms | 704 and 1387 ms |
| See twelve frames on one sheet | 2.3 s | 4.6 s, from an earlier run |

A look at a random place is the slowest call. The recording has a keyframe every four seconds, so on average the decoder reads 120 frames before it reaches the wanted one.
Stepping and playing do not have this delay.

The tool descriptions cost an assistant 26 KB once per session.

**A whole film by calls.** `node examples/show/make.mjs` makes the [29-second example](example/show-16x9.mp4) with three scenes drawn by code, six transitions, camera moves, titles and a
[9:16 copy](example/show-9x16.mp4) for which every scene is drawn again. It took 16 calls and 22.8 to 24.4 s in the last two runs, all but the last 0.1 to 0.6 s for drawing the six scene films. The two exports took about 10 s more.

## Playback

`bench/playback.mjs` opens the interface in WebKit without a window and counts frames of a 60 fps film for 15 seconds.

| Film | Frames per second | Skipped | First picture | Start of playback | Memory of the engine |
| --- | --- | --- | --- | --- | --- |
| 2.4 minutes, calm | 59.7 | 0 of 937 | 258 ms | 188 ms | 152 MB |
| 22 minutes with 900 clips, from 11:06, calm | 59.7 | 0 of 936 | 415 ms | 224 ms | 134 MB |
| 2.4 minutes, busy | 59.4 | 5 of 989 | 337 ms | 311 ms | 143 MB |

Earlier busy runs, with more programs at work, drew 57 to 58.5 frames per second, skipped 12 and 26 of about 650 frames and needed up to 2.4 s to start. A skipped frame is not shown late, so picture and sound stay together.

## A film of 22 minutes with 448 cuts

A 24-minute capture (1.8 GB) is cut every three seconds, every fifteenth piece is removed.

```sh
node bench/fixture.mjs /tmp/long 24
node bench/stress.mjs target/release/takefoundry /tmp/long /tmp/stress
```

| | |
| --- | --- |
| 480 cuts in one step | 45 ms |
| One edit, median and 95th percentile | 3.8 and 7.6 ms |
| Open the project | 22 ms |
| **Show a random frame at 1080p, median and 95th percentile** | 84 and 141 ms |
| Memory after thirty random frames | 74 MB |
| Export of 80 640 frames | 236 s |
| Memory during that export | 350 MB |
| Size of the film | 1.69 GB |
| Sound kept in the cache | none |

The project file has 388 KB. Memory is what Activity Monitor shows, for all processes of the editor.

## Films from code

Three.js scene with 400 lit boxes and shadows, drawn and encoded, including the start of the second process (0.4 to 0.5 s).

| | Time | Frames per second |
| --- | --- | --- |
| 1080p60, 10 s | 3.4 s | 176 |
| 4K60, 5 s | 4.6 s | 65 |

An HTML page at 1080p reached 168 frames per second. A scene that plays a film of the project on its surfaces reached about 40, because each source frame
passes through the page. The second process used about 140 MB, the web view of macOS another 225 MB.

The first film of a scene with new materials takes longer, because macOS translates its shaders for the graphics processor once. A small scene needed 5.0 to 5.4 s the first time
and 1.7 to 1.9 s after that. The slowest first run was 15 s.

A ray marcher written in C++ sent 120 frames at 720p through `takefoundry frames`. The finished film was on the timeline after 0.98 s.

## Start and size

| | |
| --- | --- |
| App | 23.0 MB |
| Disk image for downloading | 8.6 MB |

Four starts one after the other, with a load average of 15 to 20: the engine answered after 0.20 to 0.32 s, the window was on the screen after 0.71 to 0.94 s.
With the 29-second example open, the app used 47 MB and the web view of macOS another 160 MB.
