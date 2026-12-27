# B-124: the images

Part 6 of [phase C2](../phases/C2.md). The rows of B-124 in the three
surveys say what iWork 16.0 does, and the mockups `*-format-image`,
`*-object-mask` and `*-object-instant-alpha` of
[docs/mockups](../mockups/README.md) draw it. Each pull request of the part
adds its criteria here.

## Goal

The part of an image that shows is chosen on the page, by hand, in the same
way in the three apps. What an image offers follows its kind, never the app.

## Acceptance criteria

The mask on the page (D-132):

- AC-1. Edit Mask shows the mask of the selected image on the page: the
  whole image is faint outside the mask, and the mask has a dashed outline
  and eight black handles. Edit Mask is in the Arrange menu, in the context
  menu and in the Image tab, with the key Shift+Ctrl+M. A double click on an
  image does the same.
- AC-2. A bar below the image has Move the Mask, Move the Image, a slider
  for the size of the image, Reset and Done.
- AC-3. With Move the Mask, a handle changes the size of the mask, while the
  image stays where it is on the page. Shift keeps the proportions of the
  mask. A width or a height typed in the Arrange tab changes the mask alone,
  and Constrain Proportions is off and cannot change (D-162).
- AC-4. With Move the Image, the handles are those of the image. A handle
  changes its size, and the mask stays. The image keeps its proportions.
  With either button a drag inside moves the image under the mask, from the
  faint part too (D-162).
- AC-5. The slider goes from the size that shows the whole image in the mask
  to three times that size, by equal steps. The middle of the image stays
  where it is (D-162).
- AC-6. The arrow keys move the mask or the image by a point, or by ten with
  Shift. Tab goes to the bar.
- AC-7. Done, Return, Escape, a second double click and Shift+Ctrl+M end the
  mode and keep the change. So does a click outside the image, which also
  selects what is there. The image stays selected, but not after Escape
  (D-162).
- AC-8. Each drag, each run of the slider and each key is one step to undo,
  with the name Edit Mask. An image whose mask was not changed has no mask.
- AC-9. Reset Mask, in the menus and in the bar, takes the mask off, and the
  image shows whole where it was. It is off without a mask.
- AC-10. A rotated or a flipped image is masked as it shows.

The shape of the mask:

- AC-11. Mask with Shape gives the image the shape and shows the mask on the
  page. The green points of the shape show there, and also after Done, and
  change the shape of the mask.
- AC-12. With one image and one shape selected, Edit Mask is Mask with
  Selection. The shape becomes the mask of the image, where the shape is and
  turned as it is, and is no longer an object. The mask shows on the page.
  One Undo brings both back.

Instant Alpha:

- AC-13. Instant Alpha has a bar below the image with what to do, Reset and
  Done. Reset puts the colors back, and so does Restore Colors of the
  context menu, which is off when no color was taken out.

The Image tab and the menu:

- AC-14. The Image tab has the groups of the mockup: Image, Mask and
  Transparency, Adjustments, Description and File Size.
- AC-15. The context menu of an object in the text has no order, no
  alignment, no Duplicate, no Lock and no Add Link (PS-3282).

The adjustments (D-133):

- AC-16. Adjust Image… opens a window with the Levels and a slider for each
  of Exposure, Brightness, Contrast, Saturation, Highlights, Shadows,
  Sharpness, De-noise, Temperature and Tint, then Enhance and Reset Image.
  It follows the selected image, with Undo too. The Image tab has Exposure
  and Saturation. Highlights, Shadows, Sharpness and De-noise start at the
  left, at 0. An image of a file whose sharpness is below zero shows that
  number, and its slider goes down to -100.
- AC-17. The Levels show the histogram of the red, the green and the blue of
  the image over three markers: the black, the middle and the white. A drag
  or the arrow keys move them. The middle stays where it is when one of the
  two others moves, and the black may pass over it (D-162). Auto Levels sets
  the black and the white from the image.
- AC-18. A slider and the field beside it say the same number. A typed
  number is held within the ends of the slider. The wheel over a slider
  scrolls the tab and leaves the value.
- AC-19. The moves of one slider in a row are one step to undo, named Adjust
  Image. Reset Image takes the adjustments off and is off when there are
  none.
- AC-32. Enhance goes on and off. While it is on, its row has a check mark,
  and the image is brighter or darker and more colorful by its own colors.
  The values of the sliders stay as they are (D-162).
- AC-20. The middle, Enhance, Highlights, Shadows and De-noise are saved in the file
  and read back within their ends. The page, the PDF and the print show them.

The file (D-134):

- AC-21. The File row of an image, a movie, a sound and a 3D object says the
  name of the file it came from, with Replace… beside it. The name goes into
  the document, and stays after Reduce File Size, Reduce Media and Optimize.
  One that came from no file, or from a document that does not say, shows the
  kind of its file, as PNG.
- AC-61. A file of Word keeps the name of the file of an image, and Desk reads the one
  that Word gives, with no folder (B-288).
- AC-63. The images, the movies and the sounds of a file of iWork keep the names of
  their files (B-288).

The Gallery tab (D-164):

- AC-22. A selected gallery has the tabs Gallery and Arrange. Gallery starts
  with Title, off in a new gallery, Caption, on, and Caption Text, which is
  One for Each Image or Same for All Images.
- AC-23. The list has a row for each image: its picture and the name of its
  file, or its number when it has none. The row of the image on the page
  says Shown. A click chooses a row and shows its image, and so do the
  arrow keys. Ctrl and a click adds a row to those chosen, or takes it from
  them. Shift and a click or an arrow key chooses all up to a row. The page
  stays as it is in these two. The plus button adds images after the last
  one: all of them are chosen, and the page shows the first. The minus
  button takes out all the chosen images. A drag moves a row, and so do
  Alt+Up and Alt+Down.
- AC-24. With a caption for each image, a new image starts with a caption
  that says Caption. The first image takes the caption that the empty
  gallery had.
- AC-25. Image Description is of the image shown. What was typed for one
  image never goes to another, as when the arrows change the image first.

The gallery on the page (mockups 242 and 243):

- AC-27. An empty gallery shows a drawing of an image, Drag images here and
  a round button with a plus sign at the bottom right corner, on a page, a
  sheet and a slide, also when it is not selected. The button chooses images
  for it. What is printed, exported or shown in a slideshow has none of the
  three.
- AC-28. A gallery selected alone has a round arrow only on a side that has
  another image: none before the first and none after the last. Below its
  caption there is a dot for each image, and the dot of the one shown is
  darker. A click on an arrow or a dot shows its image. The dots are there
  when the gallery has 12 points of width for each, and 30 more. When it is
  narrower, none is there and the arrows stay.
- AC-29. A double click on the image, or Return with the gallery selected,
  shows a bar below it with a slider and Done. The slider goes from the image
  whole in the frame to three times the size that covers the frame. A drag
  on the image or the arrow keys move it, by a point, or by ten with Shift.
  The image never leaves a part of the frame empty that it could fill.
- AC-30. Escape, Return, Done, another double click and a press off the
  gallery end it. The arrows still change the image while the bar is there,
  and the handles still change the size of the frame.
- AC-34. The first image added covers the frame and is cut where it is longer.
  One added later is as large in the frame as the image shown, and never
  smaller than whole (D-171).
- AC-31. The size and the place are of each image. They follow the size of
  the frame, are kept in the file, and one move of the slider is one step to
  undo.
- AC-33. A new gallery is 396 by 264 points on a page and on a sheet. On a
  slide of 1024 by 768 points it is 874 by 533, and it takes as much of a
  slide of another size. No handle and no number typed in the Arrange tab
  makes a gallery narrower than 220 points or lower than 100. A gallery that
  is smaller already keeps its size.

Files to insert (B-203):

- AC-26. A file that is chosen or dropped is read once, and what it holds,
  not its name, says whether it is a 3D object, a movie, a sound or an image.

## Out of this item

- Auto-Crop asks for a subscription, so it is out of scope (D-004).
