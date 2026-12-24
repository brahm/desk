# B-124: the movies and the sounds

Part 7 of [phase C2](../phases/C2.md). The rows of B-124 in the three
surveys say what iWork 16.0 does, and the mockups `*-format-movie`,
`*-format-sound` and `dialog-record-audio` of
[docs/mockups](../mockups/README.md) draw it. Each pull request of the part
adds its criteria here.

## Goal

A movie or a sound is set up in its own tab of the Inspector, with the same
rows in the three apps. What a tab shows follows the kind of the object,
never the app.

## Acceptance criteria

The Movie tab and the Sound tab (mockups 206 and 208, D-137):

- AC-1. A selected movie has the tabs Style, Movie and Arrange. A selected
  sound has the tabs Sound and Arrange, and no Style.
- AC-2. The first group has the name of the kind. It has the name of the
  file with Replace…, the controls, and Volume, a slider from 0 to 100
  percent whose field reads as `80 %`.
- AC-3. Edit Movie, or Edit Sound, opens and closes, and is closed at first.
  It has Trim, a bar with a handle at each end of the part that plays, and
  the fields Start and Stop. A movie also has Poster Frame, a slider with its
  time.
- AC-4. A time reads as `00:01:05.250`: hours, minutes, seconds and
  thousandths of a second. What is typed may be seconds alone, or minutes and
  seconds. The start stays before the stop, and a stop at the end is no stop.
- AC-5. When the document does not say how long the file lasts, the player
  finds it. Edit Movie is off for a file that the player cannot read.
- AC-6. The poster frame on the page changes once its slider rests. The
  values that a slider goes through are one step to undo.
- AC-7. Repeat has None, Loop and Loop Back and Forth. Description says what
  the movie shows, and File Size has Reduce Media and Optimize for Phones and
  Tablets.
- AC-8. Original Size in the Arrange tab gives a movie the size of its file,
  at 72 pixels to the inch, from the corner where it is.

## Out of this item

- Start Movie on Click and Play Movie Across Slides come with the slideshow,
  which is what follows them (B-291, S4).
