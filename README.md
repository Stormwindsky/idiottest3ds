# The Idiot Test - unofficial 3DS port tool (by Stormwindsky)

Game by **Ryan Curtis**, all rights reserved. Not a horror game; contains some mildly rude words
such as "idiot". See `NOTICE.md`.

## Requirements
Rust, and devkitPro with `3ds-dev` (the same installation as for any 3DS homebrew).
`makerom` and `bannertool` are downloaded automatically into `tools/`.

## Use
    cargo run --release
Drag and drop the `.swf` on the window (or `cargo run --release -- "game.swf"`).
Results: `build_3ds/idiottest.cia` and `build_3ds/idiottest.3ds`.

## On the console
- Two notice pages at every start (tap to continue).
- White top screen. The game is on the bottom screen, played with the stylus.
- Hold L or R to magnify the top-left corner (small instructions). START quits.
- The SWF has no sound, so the game is silent. The only sound is on the HOME menu banner.
- The HOME menu icon is made from banner.png.
