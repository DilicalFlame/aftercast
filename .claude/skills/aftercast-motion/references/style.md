# Style, and why

Each rule here came from a designer's notes on real rounds. Apply them to every shot, not
only the one a note was about.

## Story
- A short piece is one journey in 5 to 10 beats (an app: open, content, browse, choose, use,
  brand). One beat a line of voice.
- Hook in the first second: the brand colour filling the frame, the logo flying in, a
  character mid-action. Nothing static at frame 0.
- Each piece in a series gets its own camera grammar and look.
- Slower than you think. Give holds room; a fast flip anyone squints at gets 50 % slower.

## Camera
- One continuous camera. Fast first, then slow for a long time (`ease.outExpo` on the opening
  pull back), then gentle pushes. No speed spike mid-move.
- Direction never reverses: turns of 90 degrees at most, no push in then pull out on one
  subject. Something that must end flat to camera arrives there with a slow drift.
- Long moves change angle as they go (high left swinging to high right) so a scroll is not flat.
- Two moves people like: the camera locked on a card while the world loads around it, then
  backing through a gap in a grid; an orbit that swaps the object while it is edge-on.

## Transitions
- Every change of shot is a shape: the outgoing shot's key object (a logo disc, a card, a
  lens, a badge) grows to fill the frame and is the next shot. Circles, squares, rounded
  squares turn into each other.
- Flood the growing shape with the next ground first, then let the next shot ease in from 93 %
  (`M.morph` does both).
- A squash of about 8 % one pose before it grows reads as intent.
- Pieces travelling together keep one speed and even spacing; curves keep their bend (never
  flip through straight); things that should arrive together do.

## Framing
- Dead centre for the subject, an invisible crosshair. End cards perfectly centred, no drift.
- Room at the top for headlines, and for any safe zones (9:16 platforms put buttons at the
  bottom right and captions at the bottom).

## Type
- The brand's font, tight tracking (about -3 %), sentence case, short, ending in a full stop.
- Word by word: each fades up from blurred to sharp with a small rise, 0.06 to 0.09 s apart,
  and leaves the same way. No hard wipe edge, no bounce, no scale pop.
- A gradient adds polish only on dark grounds (`M.inkFade`); on colour fields it vanishes.
- Keep text off what moves and off grounds it disappears against.
- End card: the name large; tagline or URL a third to half its size, low and centred. A search
  box typing the URL with a caret is an honest call to action.
- Voice: words land on their spoken time (`wordTimes`), and leave after the line ends.

## UI and pictures
- Real UI beats invented UI: the owner's screenshots, cleaned (grey placeholder over faces,
  no badges, the right state).
- Anything the camera gets close to is redrawn as vector so it stays sharp at 4K.
- Phones: build them (black glass, thin bezel, a frame with depth, the island); no side
  buttons unless they can be placed exactly.
- Illustrations: cut people out and puppet them; redraw objects as shapes instead of cutting
  them into pieces.

## Feel
- Posterised time (8 to 12 poses a second, at 24 fps) makes flat 2D feel hand made. Add line
  boil (1 to 2 px a pose) and flat sticker shadows.
- Small celebrations on payoff beats: an ink pop, a tick stamping on, confetti in brand
  colours, a glow when the logo lands, a light sweep across the wordmark.
- Avoid: 2010 drop shadows, lens flares, light-leak packs, ghosted motion blur, wobbly text,
  glow on everything.
- Film looks for archive or diary pieces: grain, vignette, scanlines, a warm or duotone grade.
  One accent colour a scene.
