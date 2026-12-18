const paths = {
  curve:
    "M4 17C4 10 20 14 20 7M2 17h4v4H2zM18 3h4v4h-4zM4 17V7m16 0v10M2 5a2 2 0 1 0 4 0 2 2 0 1 0-4 0M18 19a2 2 0 1 0 4 0 2 2 0 1 0-4 0",
  smooth: "M2 18Q12 0 22 18M3 9h7m4 0h7M10 7h4v4h-4z",
  loop: "M5 6h11q5 0 5 6t-5 6H5V6M3 4h4v4H3zM3 16h4v4H3z",
  moon: "M20.7 14A9 9 0 0 1 10 3.3 9 9 0 1 0 20.7 14Z",
  sun: "M12 7a5 5 0 1 0 .01 0M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5",
  mask: "M3 4h18v16H3zM17 12a5 5 0 1 1-10 0 5 5 0 1 1 10 0Z",
  smudge:
    "M3 16q3 0 5-4l5-9a2 2 0 0 1 3.5 2l-3 6 4.5.3c2.5.3 3.5 2 2.7 4l-2 4Q18 21 15 21H7M2 20h2m0-8h1",

  quick:
    "M12 2a10 10 0 1 0 .01 0M12 8a4 4 0 1 0 .01 0M12 2v6M12 16v6M2 12h6m8 0h6",
  fill: "M3 11l8-8 9 9-8 8q-1 1-2 0l-7-7q-1-1 0-2ZM3 12h17M5 2l7 7M20 16q-4 6 0 6t0-6Z",
  lasso:
    "M8 17C-2 14 1 4 12 4c12 0 13 12 1 13M13 17a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0M10 20q1 3 5 2",
  down: "M6 9l6 6 6-6",
  undo: "M9 5l-6 6 6 6M3 11h11q7 0 7 8",
  redo: "M15 5l6 6-6 6M21 11H10q-7 0-7 8",
  grid: "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z",
  expand: "M8 3H3v5M16 3h5v5M3 16v5h5m13-5v5h-5",
  panels: "M3 4h18v16H3zM14 4v16",
  share: "M12 15V3m-5 5l5-5 5 5M4 12v8h16v-8",
  select: "M4 3l16 9-7 1.5L10 21z",
  ink: "M3 21l4-13 9-4 5 5-4 9-14 3zM3 21l8-8M13 11a1.6 1.6 0 1 0 0 .1M13 6l6 6",
  pencil: "M3 21l1-6L16 3q1-1 2 0l3 3q1 1 0 2L9 20zM4 15l5 5M14 5l5 5",
  paint:
    "M11 15l-2-2c2-4 10-12 12-10s-5 11-10 12zM9 13c-6-1-3 6-7 7 7 2 11-1 9-5",
  erase: "M10 20H7l-5-5L14 3q1-1 2 0l5 5q1 1 0 2L11 20h10M7 10l9 9",
  line: "M4 20L20 4",
  rect: "M4 5h16v14H4z",
  ellipse: "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0",
  hand: "M6 13V6a1.6 1.6 0 0 1 3.2 0v5-7.5a1.6 1.6 0 0 1 3.2 0V11 4.5a1.6 1.6 0 0 1 3.2 0V11 7a1.6 1.6 0 0 1 3.2 0v8c0 8-9 8-12 4l-4-6c-1-2 1-3 3.2 0Z",
  image: "M3 4h18v16H3zM3 17l6-6 5 5 3-3 4 4M16 8a1 1 0 1 0 0 .1",
  picker: "M13 6l5-4 4 4-4 5M11 5l8 8m-6-6L4 16l-1 5 5-1 9-9",
  tune: "M3 7h4m4 0h10M3 17h10m4 0h4M11 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0M17 17a2 2 0 1 1-4 0 2 2 0 1 1 4 0",
  plus: "M12 5v14M5 12h14",
  minus: "M5 12h14",
  fit: "M8 4H3v5m13-5h5v5M3 15v5h5m13-5v5h-5M8 9h8v6H8z",
  eye: "M2 12Q12-3 22 12 12 27 2 12ZM15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
  hidden: "M2 12Q12-3 22 12 12 27 2 12ZM3 3l18 18",
  copy: "M8 8h12v12H8zM4 15V4h11",
  trash: "M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7",
  more: "M5 12h.3m6.7 0h.3m6.7 0h.3",
  close: "M6 6l12 12M6 18L18 6",
  check: "M4 12l5 5L20 6",
  help: "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M9 9a3 3 0 1 1 5 2q-2 1-2 3m0 3h.1",
  lock: "M5 10h14v10H5zM8 10V7a4 4 0 1 1 8 0v3",
  save: "M4 3h12l4 4v14H4zM8 3v6h8V3M8 20v-6h8v6",
  open: "M3 19V5h7l3 3h8v4M3 19l3-8h16l-3 8z",
  download: "M12 3v12m-5-5 5 5 5-5M4 16v5h16v-5",
  layers: "M2 8l10-5 10 5-10 5ZM2 12l10 5 10-5M2 16l10 5 10-5",
};
function icon(name) {
  return (
    '<svg width="21" height="21" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="' +
    (name === "more" ? 3.5 : 1.8) +
    '" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="' +
    paths[name] +
    '"/></svg>'
  );
}
document
  .querySelectorAll("[data-i]")
  .forEach((e) => (e.innerHTML = icon(e.dataset.i)));
