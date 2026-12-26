# Tone Telegraph for VioletOS

**Learn, send and decode Morse code.**

Tap the **ⓘ** button at the top right of the main screen for a short guide with examples. Scroll to read more. Tap Back or swipe right from the left edge to return.

<img src="preview.png" width="245" alt="Tone Telegraph in Violet Agent Preview"> <img src="guide.png" width="245" alt="First steps in the Tone Telegraph guide">

[Download v0.2.0](https://github.com/padresb/morse/releases/tag/v0.2.0) · [VioletOS mission #194](https://github.com/Immortal-Protocols/VioletOS/issues/194)

The two screens above are from the AArch64 build in Violet Agent Preview. All 16 host tests passed. The guide works offline and requires no additional permissions.

## Get started

Start with a five-signal listening challenge. Tap **Hear K** and **Hear M** to learn the first pair, then **Start challenge**. The app stays silent until you choose to play or key a tone.

<details><summary>Earlier examples from v0.1.0</summary>

<img src="practice.png" width="245" alt="Listening challenge with K and M samples"> <img src="feedback.png" width="245" alt="Feedback after mistaking K for M">

</details>

## Practice by ear

Pick what you heard, or tap **Hear again** as often as you like. Each signal earns one score. After a miss, the correct pattern appears and that character comes up more often. Correct answers gradually reduce the extra repetitions.

The Koch drill starts with two characters. Getting at least nine right in a block of ten adds another character to the pool, up to 26 letters and ten digits. **My scores** shows correct answers, attempts and accuracy for each unlocked character. Tap any row to hear its pattern.

Scores, recent misses and lesson progress are saved under `/data/morse/`. Typed messages and keyed transcripts stay in memory. The app requests only audio output and works offline.

## Send and listen

<details><summary>Earlier examples from v0.1.0</summary>

<img src="paddles.png" width="245" alt="Iambic paddles with a center squeeze control in dark mode"> <img src="type.png" width="245" alt="Native Violet keyboard, a typed message and the final character’s Morse pattern">

</details>

- **Key** opens a straight key. Tap for a dit, hold for a dah. At the default 15 WPM a dit lasts 80 ms and a dah lasts 240 ms. The decoder treats a press of 160 ms or longer as a dah. A pause of three dits completes a character. Seven dits separate words.
- **Iambic paddles** repeat the side you hold. Squeeze the two outer paddles to alternate dits and dahs. **Both** does the same with one finger on a single-touch screen. Releasing a squeeze finishes the current mark.
- **Type** accepts up to 80 characters through Violet’s keyboard. Tap **Play message** or the keyboard’s **Play** key to listen. **Stop** interrupts playback. Letters, digits and 18 punctuation marks are supported.
- Change the speed from 5 to 30 WPM with **−** and **+**. The 600 Hz sidetone uses 5 ms raised-cosine attack and release ramps. A worker writes 48 kHz stereo PCM to Violet’s audio output. Leaving the app stops the tone.

## Build and test

Place this repository at `apps/morse` in a Violet Agent Rust workspace. From the workspace root run

```sh
cargo test --offline -p morse
./build morse
```

Use the packaged output so it includes the `audio-out` manifest. The host tests cover 54 Morse symbol round trips, timing boundaries at every supported speed, PCM envelopes and spacing, simulated single and multi-touch input, keyboard entry, adaptive practice and local score persistence. Set `MORSE_RENDER` to an existing directory to capture the SDK test screens as BMPs.

The earlier examples are host renders. The AArch64 build passed Violet’s checks. Actual audio output, latency and simultaneous touches on a phone remain unverified.

Built by [@padresb](https://github.com/padresb) for [Immortal-Protocols/VioletOS#194](https://github.com/Immortal-Protocols/VioletOS/issues/194).
