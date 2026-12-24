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

On the page (mockups 206 and 208, D-138):

- AC-9. A movie selected alone shows its first frame, the one at its start,
  and a round button with a triangle in its middle, as large at every zoom.
  A movie that is not selected shows its poster frame and no button. After a
  change of the poster frame it shows the new one, until it plays.
- AC-10. A press on the button plays the movie in its place, turned, flipped
  and as opaque as it is, under the objects that are over it. A click on a
  movie that plays pauses it where it is. A double click plays it.
- AC-11. Controls has Rewind, Play and Fast Forward. Play is Pause while it
  plays. Rewind and Fast Forward go five seconds, and stop at the start and
  at the stop. They are off for a file that the player cannot read.
- AC-12. At its stop, or at the end of the file, it goes back to its start,
  and plays again when it repeats. It stops when another object is selected.
  To play it changes neither the document nor the steps to undo.
- AC-13. A sound is a round dark button with a speaker. Selected, it has a
  blue ring and no handles, and it does not change its size. A click on the
  selected sound plays it and shows two bars, and the next one pauses it and
  shows a triangle, which shows at its end too. A drag moves it and does not
  play it.
- AC-14. A movie that moves with the text has three handles: at the right, at
  the bottom and at the corner between them. A movie that stays on the page
  has eight.

Record Audio and Edit Recording (mockups 271 and 208, D-139):

- AC-15. Record Audio, in Insert, opens a window with Cancel at the start and
  Insert at the end. It has the time, `00:00.0`, an empty waveform, and Play,
  Start Recording, Trim and Delete, of which only Start Recording is on.
- AC-16. While it records, the time goes on, the waveform grows and then goes
  by with a red line at its end, and Stop Recording takes the place of Start
  Recording. It stops by itself when the recording is one hour long.
- AC-17. After it, the waveform is whole, with a handle at each end, their
  times under it, and a red line where it plays. The time is that of the line.
  A press on the waveform moves the line. Play plays from the line, or from
  the start when the line is at the end, and is Pause while it plays.
- AC-18. The handles choose a part. Trim keeps the part, and Delete takes it
  out, or all of the recording when they are at its ends. Record Again puts
  what it records in the place of the part. With the handles at the ends, it
  records in the place of what follows the line. A microphone that fails says
  so, and leaves the recording as it was.
- AC-19. Insert puts the recording on the page, the sheet or the slide, as a
  sound with the name Audio Recording. Cancel leaves the document alone. It
  stays a file that Desk can edit, also when the preference makes the movies
  and the sounds smaller.
- AC-20. The Sound tab of a recording has Edit Recording. It opens the same
  window with Done in the place of Insert, and the change is one step to undo.
  The sound keeps its name, its volume, its repeat and its description, and
  plays from its start to its end. Other sounds do not have the row.
- AC-21. The Tab key goes to the start, the line and the stop. The arrows move
  each by a tenth of a second, Page Up and Page Down by a second, Home and End
  to an end. A screen reader says where they are.

The context menu of a movie and of a sound (D-140):

- AC-22. The menu of a sound has the editing items, the order, Align and
  Distribute, and Lock. It has no Add Link and no Replace. The menu of a movie
  has Replace Movie… too, and Add Link on a slide only. One that moves with
  the text has the same menu, without Lock (PS-3279 to PS-3281, NS-1723,
  NS-1725, KS-0795, KS-1413).
- AC-23. Duplicate copies an object that moves with the text too. The copy
  stands after it, in the same line or in the same cell, and is selected. An
  arrow with Alt leaves no copy of it, as an arrow does not move it.

Reduce File Size and the Media Browser:

- AC-24. The window of Reduce File Size opens with what was chosen the last
  time that a file, or a copy, was reduced. Cancel keeps nothing of what was
  changed (PS-3283, B-268). HEVC chosen on a computer that has its encoder is
  H.264 on one that does not.
- AC-25. The Media Browser reads a photo away from the window, one at a time,
  and at the size of its tile. A photo with more than 100 million pixels shows
  the icon of its kind, and can be inserted all the same (B-188).

## Out of this item

- Start Movie on Click and Play Movie Across Slides come with the slideshow,
  which is what follows them (B-291, S4).
- What iWork 16.0 does where its guides do not say, read on the Mac: how far
  Rewind and Fast Forward go, whether a movie goes on when something else is
  selected, and what a paused sound shows (B-292, C2).
- What Record Audio of iWork 16.0 does where its guide does not say, read on
  the Mac: how long a part recorded again may be, where the line goes after a
  recording, and how the waveform goes by (B-293, C2).
- What the menu of a movie that moves with the text turns off in Pages 16.0,
  and where Duplicate puts its copy, read on the Mac (B-294, C2).
- Reapply Slide Layout to Object, in the menus of Desk Slides, comes with the
  layouts of slides (S1).
