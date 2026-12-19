// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// The carousel of an app page: the arrows and the left and right keys move
// one screenshot, and the dot of the screenshot in view is marked. Without
// this script the screenshots still scroll, and the dots still jump.
for (const box of document.querySelectorAll(".carousel")) {
  const list = box.querySelector("ul");
  const dots = [...box.nextElementSibling.querySelectorAll("a")];
  const step = (n) => list.scrollBy({ left: n * list.clientWidth, behavior: "auto" });
  box.querySelector(".prev").addEventListener("click", () => step(-1));
  box.querySelector(".next").addEventListener("click", () => step(1));
  list.addEventListener("keydown", (e) => {
    if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
      e.preventDefault();
      step(e.key === "ArrowLeft" ? -1 : 1);
    }
  });
  const mark = () => {
    const n = Math.round(list.scrollLeft / Math.max(1, list.clientWidth));
    dots.forEach((d, i) => (i === n ? d.setAttribute("aria-current", "true") : d.removeAttribute("aria-current")));
  };
  list.addEventListener("scroll", mark, { passive: true });
  dots.forEach((d, i) =>
    d.addEventListener("click", (e) => {
      e.preventDefault();
      list.scrollTo({ left: i * list.clientWidth });
    }),
  );
  mark();
}
