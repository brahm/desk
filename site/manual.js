// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// The clips of the manuals play while they are on the screen and stop
// when they leave it, so that a long page does not play them all at
// once. People who ask their system for reduced motion get the poster
// and the controls, and start a clip themselves. Without this script the
// clips still have their controls.
(function () {
  "use strict";
  var clips = document.querySelectorAll(".clip video");
  var still = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (still || !("IntersectionObserver" in window)) {
    return;
  }
  var watch = new IntersectionObserver(function (entries) {
    entries.forEach(function (entry) {
      var video = entry.target;
      if (entry.isIntersecting && !video.held) {
        video.preload = "auto";
        var playing = video.play();
        if (playing && playing.catch) {
          playing.catch(function () {});
        }
      } else if (!entry.isIntersecting && !video.paused) {
        video.leaving = true;
        video.pause();
      }
    });
  }, { threshold: 0.5 });
  clips.forEach(function (video) {
    // A clip the reader paused stays paused until they play it again.
    video.addEventListener("pause", function () {
      video.held = !video.leaving;
      video.leaving = false;
    });
    video.addEventListener("play", function () {
      video.held = false;
    });
    watch.observe(video);
  });
})();
