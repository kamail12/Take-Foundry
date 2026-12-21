# Local audio

Add WAV files here to use your own recording, score or sound effects. Use a lowercase name of 1–49 characters, beginning with a letter or digit. The remaining characters can be ASCII letters, digits, hyphens or underscores. Use the lowercase extension `.wav`. The catalog skips subdirectories and symbolic links. Git ignores recordings in this folder.

For example, save `harbor.wav` and call `get_audio({})`. Use the returned ID `local-harbor` as the source in `update_audio`. The agent passes the ID only.

- Start music and effects beds at film time zero.
- Supply a single line for each speaking role. The mixer schedules the start.
- Set the narration start in seconds.

The mixer pads short recordings with silence and trims long ones at the end of the cut. Use a new filename when changing a recording so that earlier settings can still be reproduced.
